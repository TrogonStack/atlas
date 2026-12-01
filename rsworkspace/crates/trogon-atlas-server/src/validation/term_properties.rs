use std::collections::{BTreeMap, HashMap, HashSet};

use tonic::Status;
use trogon_atlas_core::{
    schema,
    term_properties::{self, Resolution},
    transcode::{self, TranscodePool},
};
use trogon_atlas_proto as pb;
use trogon_atlas_store::{
    refs::{entity_id, entity_kind},
    StoredEntity,
};

use super::outbound_pass_walks;
use crate::{
    ownership::Lens,
    type_libraries::{CompilerOutage, TypeLibraryGate},
};

pub(crate) fn member_terms(model: &pb::EventModel) -> impl Iterator<Item = &pb::Id> {
    model
        .members
        .iter()
        .filter(|member| member.kind == pb::EntityKind::Term as i32)
        .filter_map(|member| member.id.as_ref())
        .filter(|id| outbound_pass_walks(model, id))
}

#[derive(Default)]
pub(crate) struct BindingIssues {
    by_term: BTreeMap<(String, String, u64), Vec<pb::ValidationIssue>>,
    compiler_outages: HashMap<pb::Id, HashMap<String, Status>>,
    pub(super) snapshot_truncated: bool,
}

struct Inputs<'a> {
    terms: Vec<(&'a pb::Id, &'a pb::Term)>,
    owners: HashMap<pb::EntityKey, &'a pb::Entity>,
}

impl<'a> Inputs<'a> {
    fn new(all: &'a [StoredEntity], include: impl Fn(&pb::Id) -> bool) -> Self {
        let terms: Vec<_> = all
            .iter()
            .filter_map(|row| {
                let pb::entity::Kind::Term(term) = row.entity.kind.as_ref()? else {
                    return None;
                };
                let id = term.id.as_ref()?;
                (!term.properties.is_empty() && include(id)).then_some((id, term))
            })
            .collect();
        let owners = terms
            .iter()
            .flat_map(|(term_id, term)| {
                term.properties.iter().filter_map(|binding| {
                    let (kind, owner) = term_properties::owner(binding)?;
                    let owner_id = owner.filter(|id| id.namespace == term_id.namespace)?;
                    Some(pb::EntityKey::new(kind, owner_id))
                })
            })
            .collect::<HashSet<_>>();
        let owners = if owners.is_empty() {
            HashMap::new()
        } else {
            all.iter()
                .filter_map(|row| {
                    let key =
                        pb::EntityKey::new(entity_kind(&row.entity)?, entity_id(&row.entity)?);
                    owners.contains(&key).then_some((key, &row.entity))
                })
                .collect()
        };
        Self { terms, owners }
    }

    fn resolve(
        self,
        pools: &HashMap<String, TranscodePool>,
        outages: &HashMap<String, Status>,
        truncated: bool,
    ) -> BindingIssues {
        let mut result = BindingIssues {
            snapshot_truncated: truncated,
            ..Default::default()
        };
        for (id, term) in self.terms {
            let issues = check(
                id,
                term,
                &self.owners,
                pools.get(&id.namespace),
                truncated,
                |owner, field| {
                    if let Some(status) = outages
                        .get(&id.namespace)
                        .filter(|_| needs_tenant_descriptors(owner))
                    {
                        result
                            .compiler_outages
                            .entry(id.clone())
                            .or_default()
                            .insert(field.to_owned(), status.clone());
                    }
                },
            );
            if !issues.is_empty() {
                result
                    .by_term
                    .insert((id.namespace.clone(), id.slug.clone(), id.version), issues);
            }
        }
        result
    }
}

fn needs_tenant_descriptors(owner: &pb::Entity) -> bool {
    schema::entity_schema(owner).is_some_and(|any| {
        !schema::is_schema(any) && transcode::message_descriptor(schema::type_name(any)).is_err()
    })
}

impl BindingIssues {
    pub(super) fn builtin(model: &pb::EventModel, all: &[StoredEntity]) -> Self {
        let ids: HashSet<_> = member_terms(model).map(pb::IdKey::new).collect();
        Inputs::new(all, |id| ids.contains(&pb::IdKey::new(id))).resolve(
            &HashMap::new(),
            &HashMap::new(),
            false,
        )
    }

    pub(crate) async fn for_snapshot(
        gate: &TypeLibraryGate,
        all: &[StoredEntity],
        select: impl Fn(&pb::Id) -> Option<CompilerOutage>,
        branch: Option<&str>,
        truncated: bool,
    ) -> Result<Self, Status> {
        let inputs = Inputs::new(all, |id| select(id).is_some());
        let mut pools = HashMap::new();
        let mut compiler_outages = HashMap::new();
        if !truncated && !inputs.owners.is_empty() {
            let mut needed = HashSet::new();
            for (key, owner) in &inputs.owners {
                if needs_tenant_descriptors(owner) {
                    needed.insert(key.namespace.as_str());
                }
            }
            // Project, historical and invariant snapshots can all differ from
            // the live store. Compile only the libraries in the world under review.
            let mut libraries = BTreeMap::<&str, Vec<&pb::TypeLibrary>>::new();
            if needed.is_empty() {
                return Ok(inputs.resolve(&pools, &compiler_outages, truncated));
            }
            for row in all {
                if let Some(pb::entity::Kind::TypeLibrary(lib)) = row.entity.kind.as_ref() {
                    if let Some(id) = lib
                        .id
                        .as_ref()
                        .filter(|id| needed.contains(id.namespace.as_str()))
                    {
                        libraries.entry(&id.namespace).or_default().push(lib);
                    }
                }
            }
            for (ns, libs) in libraries {
                if let Some(pool) = gate
                    .snapshot_transcode_pool(ns, libs, branch, |error| {
                        compiler_outages.insert(ns.to_owned(), error);
                    })
                    .await?
                {
                    pools.insert(ns.to_owned(), pool);
                }
            }
        }
        let result = inputs.resolve(&pools, &compiler_outages, truncated);
        for (id, fields) in &result.compiler_outages {
            if select(id) == Some(CompilerOutage::Refuse) {
                if let Some(error) = fields.values().next() {
                    return Err(error.clone());
                }
            }
        }
        Ok(result)
    }

    pub(crate) fn compiler_outage(&self, issue: &pb::ValidationIssue) -> Option<&Status> {
        let id = issue.subject.as_ref()?.id.as_ref()?;
        if issue.code != "TERM_PROPERTY_UNEVALUABLE" {
            return None;
        }
        self.compiler_outages.get(id)?.get(&issue.subject_field)
    }

    pub(super) fn model(&self, model: &pb::EventModel, lens: &Lens) -> Vec<pb::ValidationIssue> {
        let mut seen = HashSet::new();
        member_terms(model)
            .filter(|id| lens.admits(&id.namespace) && seen.insert(*id))
            .filter_map(|id| {
                self.by_term
                    .get(&(id.namespace.clone(), id.slug.clone(), id.version))
            })
            .flatten()
            .cloned()
            .collect()
    }

    pub(crate) fn uncurated(self, members: &HashSet<pb::IdKey>) -> Vec<pb::ValidationIssue> {
        self.by_term
            .into_iter()
            .filter_map(|((namespace, slug, version), issues)| {
                (!members.contains(&pb::IdKey {
                    namespace,
                    slug,
                    version,
                }))
                .then_some(issues)
            })
            .flatten()
            .collect()
    }
}

fn check(
    id: &pb::Id,
    term: &pb::Term,
    owners: &HashMap<pb::EntityKey, &pb::Entity>,
    pool: Option<&TranscodePool>,
    truncated: bool,
    mut unchecked: impl FnMut(&pb::Entity, &str),
) -> Vec<pb::ValidationIssue> {
    let mut issues = Vec::new();
    let label = format!("term {}/{}@{}", id.namespace, id.slug, id.version);
    for (i, binding) in term.properties.iter().enumerate() {
        let issue = |severity: pb::validation_issue::Severity, code: &str, detail: String| {
            pb::ValidationIssue {
                severity: severity as i32,
                code: code.into(),
                message: format!("{label} properties[{i}] {detail}"),
                subject: Some(pb::EntityRef {
                    kind: pb::EntityKind::Term as i32,
                    id: Some(id.clone()),
                }),
                subject_field: format!("properties[{i}]"),
                ..Default::default()
            }
        };
        let invalid = |detail: String| {
            issue(
                pb::validation_issue::Severity::Error,
                "TERM_PROPERTY_INVALID",
                detail,
            )
        };
        let Some((kind, owner_id)) = term_properties::owner(binding) else {
            issues.push(invalid("has no owner".into()));
            continue;
        };
        let Some(owner_id) = owner_id else {
            issues.push(invalid("names an owner with no id".into()));
            continue;
        };
        let owner_label = format!(
            "{}:{}/{}@{}",
            trogon_atlas_proto::canonical::kind_short(kind),
            owner_id.namespace,
            owner_id.slug,
            owner_id.version,
        );
        if owner_id.namespace != id.namespace {
            issues.push(invalid(format!("binds {owner_label} from another context")));
            continue;
        }
        let Some(owner) = owners.get(&pb::EntityKey::new(kind, owner_id)) else {
            if truncated {
                issues.push(issue(
                    pb::validation_issue::Severity::Info,
                    "TERM_PROPERTY_UNEVALUABLE",
                    format!("cannot locate {owner_label} in the incomplete snapshot"),
                ));
            } else {
                issues.push(invalid(format!("binds missing {owner_label}")));
            }
            continue;
        };
        match term_properties::resolve(binding, owner, pool) {
            Err(error) => issues.push(invalid(format!("on {owner_label}: {error}"))),
            Ok(Resolution::Unevaluable) => {
                let finding = issue(
                    pb::validation_issue::Severity::Info,
                    "TERM_PROPERTY_UNEVALUABLE",
                    format!(
                        "on {owner_label} cannot be checked with the available field descriptors"
                    ),
                );
                unchecked(owner, &finding.subject_field);
                issues.push(finding);
            }
            Ok(Resolution::Resolved {
                stale: Some(current),
                ..
            }) => issues.push(issue(
                pb::validation_issue::Severity::Warning,
                "TERM_PROPERTY_STALE",
                format!(
                    "on {owner_label} changed shape to {}. Review the Term and re-pin field_shape",
                    current.sha256
                ),
            )),
            Ok(Resolution::Resolved { stale: None, .. }) => {}
        }
    }
    issues
}
