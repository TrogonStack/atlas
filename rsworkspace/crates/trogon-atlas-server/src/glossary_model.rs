use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, VecDeque},
};

use prost::Message as _;
use sha2::{Digest as _, Sha256};
use trogon_atlas_core::schema;
use trogon_atlas_proto as pb;

use super::{
    bounded_output, core, exact, hex, invalid, term, uid, AuthoredDate, Budget,
    EventModelServiceImpl, Status, StoredEntity, Visibility,
};
use crate::graph::{checked_refs, SLICE_KINDS};

const MAX_REFERENCES: usize = 25_000;

struct ModelRead<'a> {
    service: &'a EventModelServiceImpl,
    branch: Option<&'a str>,
    visibility: &'a Visibility,
    rows: HashMap<pb::EntityKey, Option<StoredEntity>>,
    bytes: usize,
    references: usize,
    incomplete: bool,
}

impl ModelRead<'_> {
    async fn load(&mut self, key: &pb::EntityKey) -> Result<bool, Status> {
        if let Some(row) = self.rows.get(key) {
            return Ok(row.is_some());
        }
        if self.rows.len() >= super::MAX_ROWS {
            return Err(Status::resource_exhausted(
                "glossary model entity budget exceeded",
            ));
        }
        let row = match self
            .service
            .glossary_row(key.kind, &key.id(), self.branch, self.visibility)
            .await
        {
            Ok(row) => {
                self.bytes = self.bytes.saturating_add(row.entity.encoded_len());
                if self.bytes > super::MAX_CATALOG_BYTES {
                    return Err(Status::resource_exhausted(
                        "glossary model entity byte budget exceeded",
                    ));
                }
                Some(row)
            }
            Err(error) if error.code() == tonic::Code::NotFound => None,
            Err(error) => return Err(error),
        };
        let found = row.is_some();
        self.rows.insert(key.clone(), row);
        Ok(found)
    }

    async fn resolve(
        &mut self,
        kind: Option<pb::EntityKind>,
        id: &pb::Id,
    ) -> Result<Option<pb::EntityKey>, Status> {
        let kinds = kind
            .as_ref()
            .map_or(SLICE_KINDS.as_slice(), std::slice::from_ref);
        for &kind in kinds {
            let key = pb::EntityKey::new(kind, id);
            if self.load(&key).await? {
                return Ok(Some(key));
            }
        }
        self.incomplete = true;
        Ok(None)
    }

    async fn walk(
        &mut self,
        root: &pb::EntityKey,
        mut seen: HashSet<pb::EntityKey>,
        skip_root_slices: bool,
    ) -> Result<Vec<pb::EntityKey>, Status> {
        let mut keys = Vec::new();
        let mut pending = VecDeque::from([root.clone()]);
        while let Some(key) = pending.pop_front() {
            if !seen.insert(key.clone()) {
                continue;
            }
            let row = self.row(&key)?;
            let mut references = checked_refs(&row.entity)?;
            if let Some(id) = schema::declared_schema_id(&row.entity) {
                references.push(core_ref(pb::EntityKind::Schema, id));
            }
            self.references = self.references.saturating_add(1 + references.len());
            if self.references > MAX_REFERENCES {
                return Err(Status::resource_exhausted(
                    "glossary model reference budget exceeded",
                ));
            }
            for reference in references {
                if reference.from_field == "supersedes"
                    || (skip_root_slices
                        && &key == root
                        && reference.from_field.starts_with("slices["))
                {
                    continue;
                }
                if let Some(target) = self.resolve(reference.to_kind, &reference.to_id).await? {
                    pending.push_back(target);
                }
            }
            keys.push(key);
        }
        Ok(keys)
    }

    fn row(&self, key: &pb::EntityKey) -> Result<&StoredEntity, Status> {
        self.rows
            .get(key)
            .and_then(Option::as_ref)
            .ok_or_else(|| Status::not_found("glossary scope entity not found"))
    }

    async fn occurrences(
        &mut self,
        root: &pb::EntityKey,
    ) -> Result<Vec<(pb::EntityKey, Option<u32>)>, Status> {
        if !self.load(root).await? {
            return Err(Status::not_found("glossary scope entity not found"));
        }
        let Some(pb::entity::Kind::Storyboard(storyboard)) = &self.row(root)?.entity.kind else {
            let mut keys = self.walk(root, HashSet::new(), false).await?;
            sort_keys(&mut keys);
            return Ok(keys.into_iter().map(|key| (key, None)).collect());
        };
        if storyboard.slices.len() > MAX_REFERENCES {
            return Err(Status::resource_exhausted(
                "glossary storyboard slice budget exceeded",
            ));
        }
        let slices = storyboard.slices.clone();
        let mut occurrences = vec![(root.clone(), None)];
        let mut covered = HashSet::new();
        for (index, slice) in slices.iter().enumerate() {
            let Some(id) = &slice.id else {
                self.incomplete = true;
                continue;
            };
            let Some(key) = self.resolve(None, id).await? else {
                continue;
            };
            let mut keys = self
                .walk(&key, HashSet::from([root.clone()]), false)
                .await?;
            sort_keys(&mut keys);
            let index = Some(u32::try_from(index).map_err(invalid)?);
            covered.extend(keys.iter().cloned());
            occurrences.push((key.clone(), index));
            occurrences.extend(
                keys.into_iter()
                    .filter(|target| target != &key)
                    .map(|target| (target, index)),
            );
        }
        let mut remainder = self.walk(root, covered, true).await?;
        sort_keys(&mut remainder);
        occurrences.extend(
            remainder
                .into_iter()
                .filter(|key| key != root)
                .map(|key| (key, None)),
        );
        Ok(occurrences)
    }
}

fn core_ref(kind: pb::EntityKind, id: pb::Id) -> trogon_atlas_core::OutboundRef {
    trogon_atlas_core::OutboundRef {
        to_kind: Some(kind),
        to_id: id,
        from_field: "schema".into(),
    }
}

fn sort_keys(keys: &mut [pb::EntityKey]) {
    keys.sort_by(|a, b| {
        (a.kind as i32, &a.namespace, &a.slug, a.version).cmp(&(
            b.kind as i32,
            &b.namespace,
            &b.slug,
            b.version,
        ))
    });
}

fn scope_root(scope: &pb::AnalysisScope) -> Result<pb::EntityKey, Status> {
    use pb::analysis_scope::Scope;
    let scope = scope
        .scope
        .as_ref()
        .ok_or_else(|| Status::invalid_argument("scope target is required"))?;
    let (reference, kinds): (_, &[pb::EntityKind]) = match scope {
        Scope::Slice(reference) => (reference, &SLICE_KINDS),
        Scope::Storyboard(reference) => (reference, &[pb::EntityKind::Storyboard]),
        Scope::EventModel(reference) => (reference, &[pb::EntityKind::EventModel]),
    };
    let kind = pb::EntityKind::try_from(reference.kind)
        .ok()
        .filter(|kind| kinds.contains(kind))
        .ok_or_else(|| {
            Status::invalid_argument("scope target kind must match the selected scope")
        })?;
    Ok(pb::EntityKey::new(kind, exact(reference.id.as_ref())?))
}

fn entity_title(kind: &pb::entity::Kind) -> &str {
    use pb::entity::Kind as K;
    match kind {
        K::Event(value) => &value.title,
        K::Command(value) => &value.title,
        K::ReadModel(value) => &value.title,
        K::Processor(value) => &value.title,
        K::Ui(value) => &value.title,
        K::Persona(value) => &value.title,
        K::Swimlane(value) => &value.title,
        K::CommandSlice(value) => &value.title,
        K::ReadModelSlice(value) => &value.title,
        K::AutomationSlice(value) => &value.title,
        K::UiSlice(value) => &value.title,
        K::Storyboard(value) => &value.title,
        K::EventModel(value) => &value.title,
        K::Component(value) => &value.title,
        K::ExternalSystem(value) => &value.title,
        K::Tracker(value) => &value.title,
        K::BoundedContext(value) => &value.title,
        K::Domain(value) => &value.title,
        K::Subdomain(value) => &value.title,
        K::Schema(value) => &value.title,
        K::Project(value) => &value.title,
        K::Screen(value) => &value.title,
        K::Term(value) => &value.title,
        K::Ambiguity(_) => "",
        K::ServiceLevelIndicator(value) => &value.title,
        K::ServiceLevelObjective(value) => &value.title,
        K::AlertPolicy(value) => &value.title,
        K::AlertNotificationTarget(value) => &value.title,
        K::TypeLibrary(value) => &value.title,
        K::Channel(value) => &value.title,
        K::DataStore(value) => &value.title,
        K::Specification(value) => &value.title,
        K::DataProduct(value) => &value.title,
        K::Team(value) => value
            .title
            .as_ref()
            .map_or("", |title| title.value.as_str()),
        K::Person(value) => value
            .title
            .as_ref()
            .map_or("", |title| title.value.as_str()),
        K::Decision(value) => value
            .title
            .as_ref()
            .map_or("", |title| title.value.as_str()),
        K::Document(value) => value
            .title
            .as_ref()
            .map_or("", |title| title.value.as_str()),
        K::DesignGraph(value) => value
            .title
            .as_ref()
            .map_or("", |title| title.value.as_str()),
        K::SystemGroup(value) => &value.title,
        K::Enumeration(value) => &value.title,
    }
}

impl EventModelServiceImpl {
    async fn glossary_model_fields<'a>(
        &self,
        kind: &'a pb::entity::Kind,
        namespace: &str,
        branch: Option<&str>,
        budget: &mut Budget,
    ) -> Result<Option<Cow<'a, [pb::FieldSpec]>>, Status> {
        let fields = match kind {
            pb::entity::Kind::Schema(value) => value.fields.as_slice(),
            pb::entity::Kind::Swimlane(value) => value.state.as_slice(),
            _ => {
                let Some(payload) = schema::kind_schema(kind) else {
                    return Ok(Some(Cow::Borrowed(&[])));
                };
                if schema::is_schema(payload) {
                    return Ok(pb::Schema::decode(payload.value.as_slice())
                        .ok()
                        .map(|value| Cow::Owned(value.fields)));
                }
                let pool = self
                    .glossary_pool(namespace, &Default::default(), branch, budget)
                    .await?;
                let Ok(descriptor) = pool.message_descriptor(schema::type_name(payload)) else {
                    return Ok(None);
                };
                return schema::descriptor_fields_bounded(&descriptor, core::MAX_MODEL_FIELDS)
                    .map(|fields| Some(Cow::Owned(fields)))
                    .map_err(|error| Status::resource_exhausted(error.to_string()));
            }
        };
        Ok(Some(Cow::Borrowed(fields)))
    }

    pub(super) async fn glossary_check_model(
        &self,
        request: pb::CheckGlossaryUsageRequest,
        branch: Option<&str>,
        visibility: &Visibility,
    ) -> Result<pb::CheckGlossaryUsageResponse, Status> {
        if !request.text.is_empty()
            || !request.text_revision.is_empty()
            || !request.exclusions.is_empty()
            || request.skip_quoted
        {
            return Err(Status::invalid_argument(
                "scope and text input options are mutually exclusive",
            ));
        }
        let on = request
            .on
            .ok_or_else(|| Status::invalid_argument("on is required for a scope check"))?;
        let at: AuthoredDate = on.value.parse().map_err(invalid)?;
        let scope = request
            .scope
            .ok_or_else(|| Status::invalid_argument("scope is required"))?;
        let root = scope_root(&scope)?;
        let mut read = ModelRead {
            service: self,
            branch,
            visibility,
            rows: HashMap::new(),
            bytes: 0,
            references: 0,
            incomplete: false,
        };
        let occurrences = read.occurrences(&root).await?;
        let mut budget = Budget::default();
        let (audience, catalog) = self
            .glossary_usage_catalog(request.selection, branch, visibility, &mut budget)
            .await?;
        let usable = catalog.usable_for_usage();
        let terms: Vec<_> = catalog
            .entries
            .iter()
            .filter_map(|entry| term(&entry.stored.entity))
            .collect();
        let mut scan = core::ModelUsageScan::new(&terms, &audience, &at).map_err(invalid)?;
        let mut hash = Sha256::new();
        hash.update(b"glossary-model-usage-v1");
        hash.update(catalog.usage_revision);
        hash.update(Sha256::digest(scope.encode_to_vec()));
        hash.update(Sha256::digest(on.encode_to_vec()));
        let mut response = pb::CheckGlossaryUsageResponse {
            incomplete: read.incomplete || !usable,
            ..Default::default()
        };
        let mut findings_bytes = 0usize;
        for (key, storyboard_slice_index) in occurrences {
            let row = read.row(&key)?;
            let id = key.id();
            let reference = pb::EntityRef {
                kind: key.kind as i32,
                id: Some(id.clone()),
            };
            hash.update(Sha256::digest(reference.encode_to_vec()));
            hash.update(Sha256::digest(row.etag.as_bytes()));
            hash.update(Sha256::digest(uid(&row.entity)));
            hash.update(storyboard_slice_index.unwrap_or(u32::MAX).to_be_bytes());
            if !usable || !scan.applies_to(&key.namespace) {
                continue;
            }
            let kind = row
                .entity
                .kind
                .as_ref()
                .ok_or_else(|| Status::data_loss("scope entity has no kind"))?;
            let fields = self
                .glossary_model_fields(kind, &key.namespace, branch, &mut budget)
                .await?;
            response.incomplete |= fields.is_none();
            let fields = fields.as_deref().unwrap_or_default();
            if schema::kind_schema(kind).is_some_and(|schema| !schema::is_schema(schema)) {
                let mut payload_shape = Sha256::new();
                for field in fields {
                    payload_shape.update(Sha256::digest(field.encode_to_vec()));
                }
                hash.update(payload_shape.finalize());
            }
            for matched in scan
                .check(&id, entity_title(kind), fields)
                .map_err(invalid)?
            {
                let mut finding = self
                    .glossary_usage_finding(
                        matched.usage,
                        branch,
                        visibility,
                        &mut budget,
                        &mut response.incomplete,
                    )
                    .await?;
                finding.model_location = Some(pb::GlossaryModelLocation {
                    entity: Some(reference.clone()),
                    storyboard_slice_index,
                    surface: Some(matched.surface),
                });
                findings_bytes = findings_bytes.saturating_add(finding.encoded_len());
                if findings_bytes > 3 * 1024 * 1024 {
                    return Err(Status::resource_exhausted(
                        "glossary response exceeds 3 MiB",
                    ));
                }
                response.findings.push(finding);
            }
        }
        hash.update(Sha256::digest(response.encode_to_vec()));
        response.snapshot_revision = hex(&hash.finalize());
        if !request.if_snapshot_revision.is_empty()
            && request.if_snapshot_revision != response.snapshot_revision
        {
            return Err(Status::failed_precondition(
                "glossary model snapshot revision changed",
            ));
        }
        bounded_output("CheckGlossaryUsageResponse", response)
    }
}
