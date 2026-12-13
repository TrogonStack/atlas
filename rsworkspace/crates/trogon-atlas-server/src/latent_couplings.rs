//! Deterministic detection of undeclared shared enum shapes and domain tags.
//!
//! Findings are analysis, not validation. They never enter ValidateProject
//! error counts.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use prost::Message;
use trogon_atlas_core::{
    refs::entity_id,
    schema::{declared_schema_id, entity_schema, is_schema, schema_fields},
};
use trogon_atlas_proto as pb;
use trogon_atlas_store::StoredEntity;

use crate::conv::entity_kind;

/// Inline enums with fewer unique values than this are treated as low-signal
/// (yes/no, enabled/disabled) and skipped for value-set matching.
pub const MIN_ENUM_CARDINALITY: usize = 3;

/// Default Jaccard floor for a partial value-set match when the request
/// leaves `min_partial_similarity` at 0.
pub const DEFAULT_MIN_PARTIAL_SIMILARITY: f32 = 0.8;

#[derive(Clone, Copy)]
pub enum CouplingScope<'a> {
    Project(&'a pb::Id),
    Domain(&'a pb::Id),
    Namespace(&'a str),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct EntityKey {
    kind: i32,
    namespace: String,
    slug: String,
    version: u64,
}

impl EntityKey {
    fn from_ref(entity_ref: &pb::EntityRef) -> Option<Self> {
        let id = entity_ref.id.as_ref()?;
        Some(Self {
            kind: entity_ref.kind,
            namespace: id.namespace.clone(),
            slug: id.slug.clone(),
            version: id.version,
        })
    }
}

#[derive(Clone, Debug)]
struct FieldSite {
    entity: pb::EntityRef,
    path: String,
    values: Option<BTreeSet<String>>,
    tags: Vec<String>,
}

/// Detect latent couplings among the latest field-bearing entities in `scope`.
#[must_use]
pub fn detect(
    all: &[StoredEntity],
    scope: CouplingScope<'_>,
    min_partial_similarity: f32,
) -> Vec<pb::LatentTypeCoupling> {
    let sites = collect_sites(all, scope);
    let mut couplings = Vec::new();
    couplings.extend(exact_matches(&sites));
    couplings.extend(partial_matches(&sites, min_partial_similarity));
    couplings.extend(domain_tag_matches(&sites));
    couplings.sort_by_key(|a| (a.kind, coupling_sort_key(a)));
    couplings
}

fn coupling_sort_key(c: &pb::LatentTypeCoupling) -> String {
    let mut parts: Vec<String> = c
        .members
        .iter()
        .zip(c.member_field_paths.iter())
        .map(|(m, path)| {
            let id = m.id.as_ref();
            format!(
                "{}:{}/{}/{}:{path}",
                m.kind,
                id.map_or("", |i| i.namespace.as_str()),
                id.map_or("", |i| i.slug.as_str()),
                id.map_or(0, |i| i.version)
            )
        })
        .collect();
    parts.sort();
    parts.join("|")
}

fn collect_sites(all: &[StoredEntity], scope: CouplingScope<'_>) -> Vec<FieldSite> {
    let namespaces = namespaces_in_scope(all, scope);
    let latest = latest_versions(all);
    let mut sites = Vec::new();
    for se in all {
        let entity = &se.entity;
        let Ok(kind) = entity_kind(entity) else {
            continue;
        };
        let Some(id) = entity_id(entity) else {
            continue;
        };
        if latest.get(&(kind as i32, id.namespace.clone(), id.slug.clone())) != Some(&id.version) {
            continue;
        }
        if !namespaces.contains(&id.namespace) {
            continue;
        }
        let Some(fields) = fields_to_walk(entity) else {
            continue;
        };
        let entity_ref = pb::EntityRef {
            kind: kind as i32,
            id: Some(id.clone()),
        };
        walk_fields(&fields, "", &entity_ref, &mut sites);
    }
    sites
}

fn latest_versions(all: &[StoredEntity]) -> HashMap<(i32, String, String), u64> {
    let mut latest = HashMap::new();
    for se in all {
        let Ok(kind) = entity_kind(&se.entity) else {
            continue;
        };
        let Some(id) = entity_id(&se.entity) else {
            continue;
        };
        latest
            .entry((kind as i32, id.namespace.clone(), id.slug.clone()))
            .and_modify(|v: &mut u64| *v = (*v).max(id.version))
            .or_insert(id.version);
    }
    latest
}

fn namespaces_in_scope(all: &[StoredEntity], scope: CouplingScope<'_>) -> BTreeSet<String> {
    match scope {
        CouplingScope::Namespace(ns) => BTreeSet::from([ns.to_string()]),
        CouplingScope::Domain(domain) => {
            domain_namespaces(all, &[(domain.namespace.clone(), domain.slug.clone())])
        }
        CouplingScope::Project(project) => {
            let domains: Vec<(String, String)> = all
                .iter()
                .filter_map(|se| match se.entity.kind.as_ref()? {
                    pb::entity::Kind::Domain(d) => {
                        let did = d.id.as_ref()?;
                        let proj = d.project.as_ref()?.id.as_ref()?;
                        (proj.namespace == project.namespace && proj.slug == project.slug)
                            .then(|| (did.namespace.clone(), did.slug.clone()))
                    }
                    _ => None,
                })
                .collect();
            domain_namespaces(all, &domains)
        }
    }
}

fn domain_namespaces(all: &[StoredEntity], domains: &[(String, String)]) -> BTreeSet<String> {
    let domain_set: HashSet<(String, String)> = domains.iter().cloned().collect();
    let mut namespaces: BTreeSet<String> = domains.iter().map(|(ns, _)| ns.clone()).collect();
    let subdomains: HashSet<(String, String)> = all
        .iter()
        .filter_map(|se| match se.entity.kind.as_ref()? {
            pb::entity::Kind::Subdomain(sd) => {
                let did = sd.domain.as_ref()?.id.as_ref()?;
                let id = sd.id.as_ref()?;
                domain_set
                    .contains(&(did.namespace.clone(), did.slug.clone()))
                    .then(|| (id.namespace.clone(), id.slug.clone()))
            }
            _ => None,
        })
        .collect();
    for se in all {
        let Some(pb::entity::Kind::BoundedContext(bc)) = se.entity.kind.as_ref() else {
            continue;
        };
        let Some(id) = bc.id.as_ref() else { continue };
        if bc
            .realizes
            .iter()
            .filter_map(|r| r.id.as_ref())
            .any(|rid| subdomains.contains(&(rid.namespace.clone(), rid.slug.clone())))
        {
            namespaces.insert(id.namespace.clone());
        }
    }
    namespaces
}

/// Fields whose inline shape is independently authored. Named Schema reuse,
/// a TypeLibrary message, and a future Enumeration.ref are declared reuse
/// and are walked on the named definition instead of on every consumer.
fn fields_to_walk(entity: &pb::Entity) -> Option<Vec<pb::FieldSpec>> {
    use pb::entity::Kind as K;
    match entity.kind.as_ref()? {
        K::Event(_) | K::Command(_) | K::ReadModel(_) => {
            if declared_schema_id(entity).is_some() {
                return None;
            }
            let schema = entity_schema(entity)?;
            if !is_schema(schema) {
                return None;
            }
            Some(schema_fields(Some(schema)))
        }
        K::Schema(schema) => Some(schema.fields.clone()),
        K::Swimlane(lane) => Some(lane.state.clone()),
        _ => None,
    }
}

fn walk_fields(
    fields: &[pb::FieldSpec],
    prefix: &str,
    entity: &pb::EntityRef,
    out: &mut Vec<FieldSite>,
) {
    for field in fields {
        let mut path = if prefix.is_empty() {
            field.name.clone()
        } else {
            format!("{prefix}.{}", field.name)
        };
        if field.repeated {
            path.push_str("[]");
        }
        if named_type_reuse(field) {
            continue;
        }
        let values = inline_enum_values(field);
        let tags = domain_tags(field);
        if values.is_some() || !tags.is_empty() {
            out.push(FieldSite {
                entity: entity.clone(),
                path: path.clone(),
                values,
                tags,
            });
        }
        if let Some(pb::field_type::Kind::Object(obj)) =
            field.r#type.as_ref().and_then(|t| t.kind.as_ref())
        {
            walk_fields(&obj.fields, &path, entity, out);
        }
    }
}

/// True when the field already names a shared type. SchemaRef and
/// EnumType.ref are declared reuse, so they are not latent couplings.
fn named_type_reuse(field: &pb::FieldSpec) -> bool {
    match field.r#type.as_ref().and_then(|t| t.kind.as_ref()) {
        Some(pb::field_type::Kind::Ref(r)) => matches!(
            r.r#ref.as_ref().and_then(|t| t.r#ref.as_ref()),
            Some(pb::type_ref::Ref::Schema(_))
        ),
        Some(pb::field_type::Kind::Enumeration(_)) => named_enumeration_reuse(field),
        Some(
            pb::field_type::Kind::String(_)
            | pb::field_type::Kind::Bool(_)
            | pb::field_type::Kind::Int(_)
            | pb::field_type::Kind::Float(_)
            | pb::field_type::Kind::Timestamp(_)
            | pb::field_type::Kind::Uuid(_)
            | pb::field_type::Kind::Bytes(_)
            | pb::field_type::Kind::Object(_),
        )
        | None => false,
    }
}

fn named_enumeration_reuse(field: &pb::FieldSpec) -> bool {
    matches!(
        field.r#type.as_ref().and_then(|t| t.kind.as_ref()),
        Some(pb::field_type::Kind::Enumeration(enumeration))
            if enumeration
                .r#ref
                .as_ref()
                .and_then(|reference| reference.id.as_ref())
                .is_some()
    )
}

fn inline_enum_values(field: &pb::FieldSpec) -> Option<BTreeSet<String>> {
    if named_type_reuse(field) {
        return None;
    }
    let Some(pb::field_type::Kind::Enumeration(en)) =
        field.r#type.as_ref().and_then(|t| t.kind.as_ref())
    else {
        return None;
    };
    let values: BTreeSet<String> = en
        .values
        .iter()
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if values.len() < MIN_ENUM_CARDINALITY {
        return None;
    }
    Some(values)
}

fn domain_tags(field: &pb::FieldSpec) -> Vec<String> {
    let mut tags = Vec::new();
    for any in &field.metadata {
        if !crate::annotation_type::BuiltinAnnotation::DOMAIN_TAG.matches(any) {
            continue;
        }
        let Ok(annotation) = pb::DomainTagAnnotation::decode(any.value.as_slice()) else {
            continue;
        };
        let tag = annotation.tag.trim();
        if !tag.is_empty() {
            tags.push(tag.to_string());
        }
    }
    tags.sort();
    tags.dedup();
    tags
}

fn exact_matches(sites: &[FieldSite]) -> Vec<pb::LatentTypeCoupling> {
    let mut groups: BTreeMap<Vec<String>, Vec<&FieldSite>> = BTreeMap::new();
    for site in sites {
        let Some(values) = site.values.as_ref() else {
            continue;
        };
        groups
            .entry(values.iter().cloned().collect())
            .or_default()
            .push(site);
    }
    groups
        .into_iter()
        .filter(|(_, members)| spans_multiple_entities(members))
        .map(|(values, members)| {
            coupling(
                pb::latent_type_coupling::Kind::ExactValueSetMatch,
                &members,
                1.0,
                0.95,
                format!(
                    "Inline enum value sets are identical ({} values) across unlinked fields.",
                    values.len()
                ),
            )
        })
        .collect()
}

fn partial_matches(sites: &[FieldSite], threshold: f32) -> Vec<pb::LatentTypeCoupling> {
    let mut groups: BTreeMap<Vec<String>, Vec<&FieldSite>> = BTreeMap::new();
    for site in sites {
        let Some(values) = site.values.as_ref() else {
            continue;
        };
        groups
            .entry(values.iter().cloned().collect())
            .or_default()
            .push(site);
    }
    let signatures: Vec<Vec<String>> = groups.keys().cloned().collect();
    let mut clusters: Vec<Vec<usize>> = (0..signatures.len()).map(|i| vec![i]).collect();
    loop {
        let mut best: Option<(usize, usize, f32)> = None;
        for i in 0..clusters.len() {
            for j in (i + 1)..clusters.len() {
                let score = complete_linkage(&clusters[i], &clusters[j], &signatures);
                if score + f32::EPSILON < threshold {
                    continue;
                }
                let take = match best {
                    None => true,
                    Some((bi, bj, best_score)) => {
                        score > best_score + f32::EPSILON
                            || ((score - best_score).abs() <= f32::EPSILON && (i, j) < (bi, bj))
                    }
                };
                if take {
                    best = Some((i, j, score));
                }
            }
        }
        let Some((i, j, _)) = best else {
            break;
        };
        let mut merged = clusters[i].clone();
        merged.extend(clusters[j].iter().copied());
        merged.sort_unstable();
        clusters.remove(j);
        clusters.remove(i);
        clusters.push(merged);
        clusters.sort_by_key(|c| c[0]);
    }

    let mut out = Vec::new();
    for cluster in clusters {
        if cluster.len() < 2 {
            continue;
        }
        let mut members: Vec<&FieldSite> = Vec::new();
        for idx in &cluster {
            members.extend(groups[&signatures[*idx]].iter().copied());
        }
        if !spans_multiple_entities(&members) {
            continue;
        }
        let similarity = cluster_min_jaccard(&cluster, &signatures);
        out.push(coupling(
            pb::latent_type_coupling::Kind::PartialValueSetMatch,
            &members,
            similarity,
            (similarity * 0.85).clamp(0.0, 1.0),
            format!(
                "Inline enum value sets are similar (Jaccard {similarity:.3}) but not identical; likely drift."
            ),
        ));
    }
    out
}

fn complete_linkage(a: &[usize], b: &[usize], signatures: &[Vec<String>]) -> f32 {
    let mut min = 1.0_f32;
    for i in a {
        for j in b {
            min = min.min(jaccard(&signatures[*i], &signatures[*j]));
        }
    }
    min
}

fn cluster_min_jaccard(cluster: &[usize], signatures: &[Vec<String>]) -> f32 {
    let mut min = 1.0_f32;
    for i in 0..cluster.len() {
        for j in (i + 1)..cluster.len() {
            min = min.min(jaccard(&signatures[cluster[i]], &signatures[cluster[j]]));
        }
    }
    min
}

fn count_f32(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

fn jaccard(a: &[String], b: &[String]) -> f32 {
    let sa: BTreeSet<&String> = a.iter().collect();
    let sb: BTreeSet<&String> = b.iter().collect();
    if sa.is_empty() && sb.is_empty() {
        return 1.0;
    }
    let inter = count_f32(sa.intersection(&sb).count());
    let union = count_f32(sa.union(&sb).count());
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn domain_tag_matches(sites: &[FieldSite]) -> Vec<pb::LatentTypeCoupling> {
    let mut groups: BTreeMap<String, Vec<&FieldSite>> = BTreeMap::new();
    for site in sites {
        for tag in &site.tags {
            groups.entry(tag.clone()).or_default().push(site);
        }
    }
    groups
        .into_iter()
        .filter(|(_, members)| spans_multiple_entities(members))
        .map(|(tag, members)| {
            coupling(
                pb::latent_type_coupling::Kind::DomainTagMatch,
                &members,
                1.0,
                0.9,
                format!(
                    "Fields share DomainTagAnnotation tag {tag:?}. Informational: the author already recorded the shared concept."
                ),
            )
        })
        .collect()
}

fn spans_multiple_entities(members: &[&FieldSite]) -> bool {
    let mut seen = HashSet::new();
    for member in members {
        if let Some(key) = EntityKey::from_ref(&member.entity) {
            seen.insert(key);
        }
    }
    seen.len() > 1
}

fn coupling(
    kind: pb::latent_type_coupling::Kind,
    members: &[&FieldSite],
    similarity: f32,
    confidence: f32,
    explanation: String,
) -> pb::LatentTypeCoupling {
    let mut paired: Vec<(&FieldSite, String)> = members
        .iter()
        .map(|site| {
            let id = site.entity.id.as_ref();
            let key = format!(
                "{:04}:{}:{}:{:020}:{}",
                site.entity.kind,
                id.map_or("", |i| i.namespace.as_str()),
                id.map_or("", |i| i.slug.as_str()),
                id.map_or(0, |i| i.version),
                site.path
            );
            (*site, key)
        })
        .collect();
    paired.sort_by_key(|(_, key)| key.clone());
    pb::LatentTypeCoupling {
        kind: kind as i32,
        members: paired.iter().map(|(site, _)| site.entity.clone()).collect(),
        member_field_paths: paired.iter().map(|(site, _)| site.path.clone()).collect(),
        similarity,
        explanation,
        confidence,
        provenance: pb::AnalysisProvenance::Deterministic as i32,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use prost::Message;

    use super::*;

    fn id(slug: &str) -> pb::Id {
        pb::Id {
            namespace: "shop".into(),
            slug: slug.into(),
            version: 1,
        }
    }

    fn stored(entity: pb::Entity) -> StoredEntity {
        StoredEntity {
            entity,
            etag: "1".into(),
        }
    }

    fn enum_field(name: &str, values: &[&str]) -> pb::FieldSpec {
        pb::FieldSpec {
            name: name.into(),
            r#type: Some(pb::FieldType {
                kind: Some(pb::field_type::Kind::Enumeration(
                    pb::field_type::EnumType {
                        values: values.iter().map(|v| (*v).to_string()).collect(),
                        r#ref: None,
                    },
                )),
            }),
            ..Default::default()
        }
    }

    fn tagged_enum(name: &str, values: &[&str], tag: &str) -> pb::FieldSpec {
        let mut field = enum_field(name, values);
        field.metadata.push(prost_types::Any {
            type_url: "type.googleapis.com/trogonatlas.eventmodel.v1alpha1.DomainTagAnnotation"
                .into(),
            value: pb::DomainTagAnnotation { tag: tag.into() }.encode_to_vec(),
        });
        field
    }

    fn event(slug: &str, fields: Vec<pb::FieldSpec>) -> pb::Entity {
        pb::Entity {
            kind: Some(pb::entity::Kind::Event(pb::Event {
                id: Some(id(slug)),
                schema: Some(trogon_atlas_core::schema::pack_fields(fields)),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    fn command(slug: &str, fields: Vec<pb::FieldSpec>) -> pb::Entity {
        pb::Entity {
            kind: Some(pb::entity::Kind::Command(pb::Command {
                id: Some(id(slug)),
                schema: Some(trogon_atlas_core::schema::pack_fields(fields)),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    fn detect_ns(all: &[StoredEntity]) -> Vec<pb::LatentTypeCoupling> {
        detect(
            all,
            CouplingScope::Namespace("shop"),
            DEFAULT_MIN_PARTIAL_SIMILARITY,
        )
    }

    fn kinds(couplings: &[pb::LatentTypeCoupling]) -> Vec<i32> {
        couplings.iter().map(|c| c.kind).collect()
    }

    #[test]
    fn exact_inline_value_sets_across_entities_are_reported() {
        let values = ["pending", "paid", "shipped"];
        let all = vec![
            stored(event("order-placed", vec![enum_field("status", &values)])),
            stored(command("mark-paid", vec![enum_field("status", &values)])),
        ];
        let couplings = detect_ns(&all);
        assert_eq!(
            kinds(&couplings),
            vec![pb::latent_type_coupling::Kind::ExactValueSetMatch as i32]
        );
        assert_eq!(couplings[0].member_field_paths, vec!["status", "status"]);
        assert!((couplings[0].similarity - 1.0).abs() < f32::EPSILON);
        assert_eq!(
            couplings[0].provenance,
            pb::AnalysisProvenance::Deterministic as i32
        );
    }

    #[test]
    fn two_value_yes_no_enums_are_filtered_by_cardinality() {
        let all = vec![
            stored(event(
                "order-placed",
                vec![enum_field("gift", &["yes", "no"])],
            )),
            stored(command(
                "place-order",
                vec![enum_field("gift", &["yes", "no"])],
            )),
        ];
        assert!(
            detect_ns(&all).is_empty(),
            "2-value enums sit below MIN_ENUM_CARDINALITY={MIN_ENUM_CARDINALITY}"
        );
    }

    #[test]
    fn partial_value_sets_above_the_threshold_are_reported() {
        let all = vec![
            stored(event(
                "order-placed",
                vec![enum_field(
                    "status",
                    &["pending", "paid", "shipped", "cancelled"],
                )],
            )),
            stored(command(
                "mark-paid",
                vec![enum_field("status", &["pending", "paid", "shipped"])],
            )),
        ];
        let below_default = detect_ns(&all);
        assert!(
            below_default.is_empty(),
            "Jaccard 0.75 is below the default {DEFAULT_MIN_PARTIAL_SIMILARITY}: {below_default:?}"
        );
        let couplings = detect(&all, CouplingScope::Namespace("shop"), 0.7);
        assert_eq!(
            kinds(&couplings),
            vec![pb::latent_type_coupling::Kind::PartialValueSetMatch as i32]
        );
        assert!((couplings[0].similarity - 0.75).abs() < 0.001);
    }

    #[test]
    fn shared_domain_tags_are_informational() {
        let all = vec![
            stored(event(
                "invoice-issued",
                vec![tagged_enum(
                    "source",
                    &["web", "pos", "api"],
                    "invoice-source",
                )],
            )),
            stored(command(
                "issue-invoice",
                vec![tagged_enum("channel", &["web", "pos"], "invoice-source")],
            )),
        ];
        let couplings = detect_ns(&all);
        assert!(couplings.iter().any(|c| {
            c.kind == pb::latent_type_coupling::Kind::DomainTagMatch as i32
                && c.explanation.contains("invoice-source")
        }));
    }

    #[test]
    fn named_schema_reuse_is_not_reported_as_a_latent_coupling() {
        let values = ["pending", "paid", "shipped"];
        let schema_id = id("order-status");
        let named = pb::Schema {
            id: Some(schema_id.clone()),
            fields: vec![enum_field("status", &values)],
            ..Default::default()
        };
        let packed = trogon_atlas_core::schema::pack_schema(&named);
        let event = pb::Entity {
            kind: Some(pb::entity::Kind::Event(pb::Event {
                id: Some(id("order-placed")),
                schema: Some(packed.clone()),
                ..Default::default()
            })),
            ..Default::default()
        };
        let command = pb::Entity {
            kind: Some(pb::entity::Kind::Command(pb::Command {
                id: Some(id("mark-paid")),
                schema: Some(packed),
                ..Default::default()
            })),
            ..Default::default()
        };
        let schema_entity = pb::Entity {
            kind: Some(pb::entity::Kind::Schema(named)),
            ..Default::default()
        };
        let couplings = detect_ns(&[stored(event), stored(command), stored(schema_entity)]);
        assert!(
            couplings.is_empty(),
            "named Schema reuse is declared, not latent: {couplings:?}"
        );
    }

    #[test]
    fn schema_ref_fields_are_excluded() {
        let values = ["pending", "paid", "shipped"];
        let ref_field = pb::FieldSpec {
            name: "status".into(),
            r#type: Some(pb::FieldType {
                kind: Some(pb::field_type::Kind::Ref(pb::field_type::RefType {
                    r#ref: Some(pb::TypeRef {
                        r#ref: Some(pb::type_ref::Ref::Schema(pb::SchemaRef {
                            id: Some(id("order-status")),
                        })),
                    }),
                })),
            }),
            ..Default::default()
        };
        let all = vec![
            stored(event("order-placed", vec![ref_field.clone()])),
            stored(command("mark-paid", vec![enum_field("status", &values)])),
        ];
        assert_eq!(detect_ns(&all), [] as [pb::LatentTypeCoupling; 0]);
    }

    #[test]
    fn named_enumeration_reuse_is_not_reported_as_a_latent_coupling() {
        let named = pb::FieldSpec {
            name: "status".into(),
            r#type: Some(pb::FieldType {
                kind: Some(pb::field_type::Kind::Enumeration(
                    pb::field_type::EnumType {
                        values: Vec::new(),
                        r#ref: Some(pb::EnumerationRef {
                            id: Some(id("order-status")),
                        }),
                    },
                )),
            }),
            ..Default::default()
        };
        let all = vec![
            stored(event("order-placed", vec![named.clone()])),
            stored(command("mark-paid", vec![named])),
        ];
        assert!(
            detect_ns(&all).is_empty(),
            "named Enumeration reuse is declared, not latent"
        );
    }

    #[test]
    fn nested_object_enum_fields_are_walked() {
        let values = ["card", "cash", "transfer"];
        let nested = pb::FieldSpec {
            name: "payment".into(),
            r#type: Some(pb::FieldType {
                kind: Some(pb::field_type::Kind::Object(pb::field_type::ObjectType {
                    fields: vec![enum_field("method", &values)],
                })),
            }),
            ..Default::default()
        };
        let all = vec![
            stored(event("order-placed", vec![nested.clone()])),
            stored(command("place-order", vec![enum_field("method", &values)])),
        ];
        let couplings = detect_ns(&all);
        assert_eq!(
            kinds(&couplings),
            vec![pb::latent_type_coupling::Kind::ExactValueSetMatch as i32]
        );
        assert!(couplings[0]
            .member_field_paths
            .iter()
            .any(|p| p == "payment.method"));
    }

    #[test]
    fn namespace_scope_ignores_other_namespaces() {
        let values = ["pending", "paid", "shipped"];
        let mut other = event("other-placed", vec![enum_field("status", &values)]);
        if let Some(pb::entity::Kind::Event(e)) = other.kind.as_mut() {
            e.id.as_mut().unwrap().namespace = "other".into();
        }
        let all = vec![
            stored(event("order-placed", vec![enum_field("status", &values)])),
            stored(other),
        ];
        assert_eq!(detect_ns(&all), [] as [pb::LatentTypeCoupling; 0]);
    }

    #[test]
    fn older_versions_are_not_compared_with_the_latest() {
        let values = ["pending", "paid", "shipped"];
        let v1 = event("order-placed", vec![enum_field("status", &values)]);
        let mut v2 = event(
            "order-placed",
            vec![enum_field(
                "status",
                &["pending", "paid", "shipped", "refunded"],
            )],
        );
        if let Some(pb::entity::Kind::Event(e)) = v2.kind.as_mut() {
            e.id.as_mut().unwrap().version = 2;
        }
        let all = vec![
            stored(v1),
            stored(v2),
            stored(command("mark-paid", vec![enum_field("status", &values)])),
        ];
        let default_threshold = detect_ns(&all);
        assert!(
            default_threshold
                .iter()
                .all(|c| c.kind != pb::latent_type_coupling::Kind::ExactValueSetMatch as i32),
            "latest v2 must not exact-match the stale v1 value set: {default_threshold:?}"
        );
        let couplings = detect(&all, CouplingScope::Namespace("shop"), 0.7);
        assert_eq!(
            kinds(&couplings),
            vec![pb::latent_type_coupling::Kind::PartialValueSetMatch as i32],
            "{couplings:?}"
        );
    }

    #[test]
    fn same_entity_duplicate_enums_are_not_a_cross_entity_coupling() {
        let values = ["pending", "paid", "shipped"];
        let all = vec![stored(event(
            "order-placed",
            vec![
                enum_field("status", &values),
                enum_field("prior_status", &values),
            ],
        ))];
        assert_eq!(detect_ns(&all), [] as [pb::LatentTypeCoupling; 0]);
    }

    #[test]
    fn value_order_does_not_change_an_exact_match() {
        let all = vec![
            stored(event(
                "order-placed",
                vec![enum_field("status", &["shipped", "pending", "paid"])],
            )),
            stored(command(
                "mark-paid",
                vec![enum_field("status", &["pending", "paid", "shipped"])],
            )),
        ];
        assert_eq!(
            kinds(&detect_ns(&all)),
            vec![pb::latent_type_coupling::Kind::ExactValueSetMatch as i32]
        );
    }

    #[test]
    fn domain_scope_uses_the_bounded_context_chain() {
        let values = ["pending", "paid", "shipped"];
        let all = vec![
            stored(pb::Entity {
                kind: Some(pb::entity::Kind::Domain(pb::Domain {
                    id: Some(id("commerce")),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            stored(pb::Entity {
                kind: Some(pb::entity::Kind::Subdomain(pb::Subdomain {
                    id: Some(id("orders")),
                    domain: Some(pb::DomainRef {
                        id: Some(id("commerce")),
                    }),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            stored(pb::Entity {
                kind: Some(pb::entity::Kind::BoundedContext(pb::BoundedContext {
                    id: Some(pb::Id {
                        namespace: "shop".into(),
                        slug: "shop".into(),
                        version: 1,
                    }),
                    realizes: vec![pb::SubdomainRef {
                        id: Some(id("orders")),
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            }),
            stored(event("order-placed", vec![enum_field("status", &values)])),
            stored(command("mark-paid", vec![enum_field("status", &values)])),
        ];
        let couplings = detect(
            &all,
            CouplingScope::Domain(&id("commerce")),
            DEFAULT_MIN_PARTIAL_SIMILARITY,
        );
        assert_eq!(
            kinds(&couplings),
            vec![pb::latent_type_coupling::Kind::ExactValueSetMatch as i32],
            "{couplings:?}"
        );
    }
}
