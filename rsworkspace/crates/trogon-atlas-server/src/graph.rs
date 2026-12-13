use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::Arc,
};

use prost::Message as _;
use prost_reflect::{DynamicMessage, ReflectMessage as _, Value};
use tonic::Status;
use trogon_atlas_core::transcode::TranscodePool;
use trogon_atlas_proto as pb;
use trogon_atlas_store::{
    refs::{
        entity_id as ref_entity_id, entity_kind as ref_entity_kind, outbound_refs, OutboundRef,
    },
    store::ListFilter,
    Store, StoredEntity,
};

use crate::{conv::store_err, metrics::ServerMetrics};

pub(crate) fn malformed_metadata() -> Status {
    Status::data_loss("stored entity metadata is malformed")
}

pub(crate) fn checked_refs(entity: &pb::Entity) -> Result<Vec<OutboundRef>, Status> {
    outbound_refs(entity).map_err(|_| malformed_metadata())
}

#[derive(Debug, Clone)]
pub struct ReverseIndex {
    pub by_target: HashMap<pb::EntityKey, Vec<pb::Reference>>,
    /// Decisions whose record profile pins each Document as its source, read
    /// from the profile itself so no caller infers the role from a field path.
    record_sources: HashMap<pb::EntityKey, Vec<pb::EntityKey>>,
    responsibility_occurrences: usize,
    inventory_error: Option<Status>,
}

impl ReverseIndex {
    pub fn build(all: &[StoredEntity]) -> Result<Self, Status> {
        Self::build_counted(all, responsibility_occurrence_count(all)?, &[])
    }

    pub(crate) fn build_discovery(all: &[StoredEntity]) -> Result<Self, Status> {
        let occurrences = responsibility_occurrence_count(all)?;
        check_responsibility_occurrence_count(occurrences)?;
        Self::build_counted(all, occurrences, &[])
    }

    pub(crate) fn check_discovery_budget(&self) -> Result<(), Status> {
        if let Some(error) = &self.inventory_error {
            return Err(error.clone());
        }
        check_responsibility_occurrence_count(self.responsibility_occurrences)
    }

    fn build_counted(
        all: &[StoredEntity],
        responsibility_occurrences: usize,
        extra_known: &[pb::EntityKey],
    ) -> Result<Self, Status> {
        // Known keys let untyped Storyboard slice refs resolve the same way
        // `closure()` does: probe CommandSlice / ReadModelSlice / AutomationSlice.
        // `extra_known` keeps a target resolvable after this world has deleted it.
        let mut known: HashSet<pb::EntityKey> = all
            .iter()
            .filter_map(|se| {
                let k = ref_entity_kind(&se.entity)?;
                let i = ref_entity_id(&se.entity)?;
                Some(pb::EntityKey::new(k, i))
            })
            .collect();
        known.extend(extra_known.iter().cloned());
        let mut by_target: HashMap<pb::EntityKey, Vec<pb::Reference>> = HashMap::new();
        let mut record_sources: HashMap<pb::EntityKey, Vec<pb::EntityKey>> = HashMap::new();
        for se in all {
            let (Some(from_kind), Some(from_id)) =
                (ref_entity_kind(&se.entity), ref_entity_id(&se.entity))
            else {
                continue;
            };
            if let Some(document) =
                trogon_atlas_core::agent_metadata::record_source_document(&se.entity)
                    .map_err(|_| malformed_metadata())?
            {
                record_sources
                    .entry(pb::EntityKey::new(pb::EntityKind::Document, &document))
                    .or_default()
                    .push(pb::EntityKey::new(from_kind, from_id));
            }
            let from_ref = pb::EntityRef {
                kind: from_kind as i32,
                id: Some(from_id.clone()),
            };
            let refs = checked_refs(&se.entity)?;
            let group_ids = group_connection_ids(&se.entity, &refs)?;
            for o in refs {
                for to_kind in resolve_to_kinds(o.to_kind, &o.to_id, &known) {
                    let key = pb::EntityKey::new(to_kind, &o.to_id);
                    let (responsibility, membership) =
                        responsibility_provenance(&se.entity, &o.from_field);
                    let (catalog_subject, document_selection, connection_id, step_id) =
                        catalog_provenance(&se.entity, &o.from_field, &group_ids);
                    by_target.entry(key).or_default().push(pb::Reference {
                        from: Some(from_ref.clone()),
                        from_field: o.from_field.clone(),
                        to: Some(pb::EntityRef {
                            kind: to_kind as i32,
                            id: Some(o.to_id.clone()),
                        }),
                        responsibility,
                        membership,
                        from_uid: entity_uid(&se.entity),
                        catalog_subject,
                        document_selection,
                        connection_id,
                        step_id,
                        target_step_id: None,
                        business_property_status: None,
                    });
                }
            }
        }
        for se in all {
            for r in transition_references(&se.entity) {
                if let Some(to) = r.to.as_ref() {
                    if let (Ok(kind), Some(id)) =
                        (pb::EntityKind::try_from(to.kind), to.id.as_ref())
                    {
                        by_target
                            .entry(pb::EntityKey::new(kind, id))
                            .or_default()
                            .push(r);
                    }
                }
            }
        }
        let owners = TypeOwners::build(all);
        for r in all.iter().filter_map(|se| owners.schema_ref(&se.entity)) {
            if let Some(to) = r.to.as_ref().and_then(|to| to.id.as_ref()) {
                by_target
                    .entry(pb::EntityKey::new(pb::EntityKind::TypeLibrary, to))
                    .or_default()
                    .push(r);
            }
        }
        Ok(Self {
            by_target,
            record_sources,
            responsibility_occurrences,
            inventory_error: None,
        })
    }

    #[must_use]
    pub fn incoming(&self, kind: pb::EntityKind, id: &pb::Id) -> &[pb::Reference] {
        let key = pb::EntityKey::new(kind, id);
        self.by_target
            .get(&key)
            .map_or(&[], std::vec::Vec::as_slice)
    }

    /// Decisions whose record profile pins `document` as its source.
    #[must_use]
    pub fn record_source_decisions(&self, document: &pb::Id) -> &[pb::EntityKey] {
        let key = pb::EntityKey::new(pb::EntityKind::Document, document);
        self.record_sources
            .get(&key)
            .map_or(&[], std::vec::Vec::as_slice)
    }
}

fn responsibility_occurrence_count(all: &[StoredEntity]) -> Result<usize, Status> {
    let mut seen = HashSet::new();
    all.iter()
        .filter_map(|stored| {
            let entity = &stored.entity;
            let key = pb::EntityKey::new(ref_entity_kind(entity)?, ref_entity_id(entity)?);
            seen.insert(key)
                .then(|| crate::decision_document_resources::checked_occurrence_count(entity))
        })
        .try_fold(0_usize, |total, count| Ok(total.saturating_add(count?)))
}

fn check_responsibility_occurrence_count(count: usize) -> Result<(), Status> {
    if count > crate::responsibility_resources::MAX_RESPONSIBILITY_OCCURRENCES {
        return Err(Status::resource_exhausted(
            "responsibility occurrence budget exceeded",
        ));
    }
    Ok(())
}

pub(crate) fn validate_responsibility_discovery_budget(all: &[StoredEntity]) -> Result<(), Status> {
    check_responsibility_occurrence_count(responsibility_occurrence_count(all)?)
}

/// The live type library that owns each tenant message, so an Event,
/// Command or ReadModel whose `schema` names a tenant type refers to the
/// library declaring it.
#[derive(Debug, Default)]
pub struct TypeOwners {
    live: HashMap<String, BTreeMap<String, pb::Id>>,
}

impl TypeOwners {
    #[must_use]
    pub fn build(all: &[StoredEntity]) -> Self {
        Self::of(all.iter().map(|se| &se.entity))
    }

    fn of<'a>(entities: impl IntoIterator<Item = &'a pb::Entity>) -> Self {
        let mut live: HashMap<String, BTreeMap<String, pb::Id>> = HashMap::new();
        for entity in entities {
            if ref_entity_kind(entity) != Some(pb::EntityKind::TypeLibrary) {
                continue;
            }
            let Some(id) = ref_entity_id(entity) else {
                continue;
            };
            let slugs = live.entry(id.namespace.clone()).or_default();
            match slugs.get(&id.slug) {
                Some(current) if current.version >= id.version => {}
                _ => {
                    slugs.insert(id.slug.clone(), id.clone());
                }
            }
        }
        Self { live }
    }

    fn owner(&self, namespace: &str, full_name: &str) -> Option<&pb::Id> {
        self.live
            .get(namespace)?
            .iter()
            .find(|(slug, _)| {
                full_name
                    .strip_prefix(slug.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
            .map(|(_, id)| id)
    }

    /// The reference from `entity`'s `schema` to the library owning its
    /// type, when that type is a tenant one.
    #[must_use]
    pub fn schema_ref(&self, entity: &pb::Entity) -> Option<pb::Reference> {
        let schema = trogon_atlas_core::schema::entity_schema(entity)?;
        if trogon_atlas_core::schema::is_schema(schema) {
            return None;
        }
        let (from_kind, from_id) = (ref_entity_kind(entity)?, ref_entity_id(entity)?);
        let owner = self.owner(
            &from_id.namespace,
            trogon_atlas_core::schema::type_name(schema),
        )?;
        Some(pb::Reference {
            from: Some(pb::EntityRef {
                kind: from_kind as i32,
                id: Some(from_id.clone()),
            }),
            from_field: SCHEMA_FIELD.to_owned(),
            to: Some(pb::EntityRef {
                kind: pb::EntityKind::TypeLibrary as i32,
                id: Some(owner.clone()),
            }),
            from_uid: entity_uid(entity),
            ..Default::default()
        })
    }
}

/// The `schema` references that would point at one of `libraries` once
/// `puts` are written over `before` and every key in `removed` is gone.
#[must_use]
pub fn schema_users<S: std::hash::BuildHasher>(
    before: &[StoredEntity],
    puts: &[&pb::Entity],
    removed: &HashSet<pb::EntityKey, S>,
    libraries: &HashSet<pb::EntityKey, S>,
) -> Vec<pb::Reference> {
    let key_of = |entity: &pb::Entity| {
        Some(pb::EntityKey::new(
            ref_entity_kind(entity)?,
            ref_entity_id(entity)?,
        ))
    };
    let overwritten: HashSet<pb::EntityKey> = puts.iter().filter_map(|e| key_of(e)).collect();
    let world: Vec<&pb::Entity> = before
        .iter()
        .map(|se| &se.entity)
        .filter(|e| key_of(e).is_none_or(|k| !overwritten.contains(&k)))
        .chain(puts.iter().copied())
        .collect();
    let owners = TypeOwners::of(world.iter().copied());
    world
        .into_iter()
        .filter(|e| key_of(e).is_none_or(|k| !removed.contains(&k)))
        .filter_map(|e| owners.schema_ref(e))
        .filter(|r| {
            r.to.as_ref()
                .and_then(|to| to.id.as_ref())
                .is_some_and(|id| {
                    libraries.contains(&pb::EntityKey::new(pb::EntityKind::TypeLibrary, id))
                })
        })
        .collect()
}

/// The `from_field` of a reference from an entity's `schema` to the type
/// library declaring its type.
pub const SCHEMA_FIELD: &str = "schema";

pub struct LoadAllResult {
    pub entities: Vec<StoredEntity>,
    /// True when the store held more entities than the cap, so `entities`
    /// is a prefix of the view. Callers that need the complete set (e.g.
    /// `delete_by_query`) must treat a truncated load as an error.
    pub truncated: bool,
}

/// What one snapshot load covered: the cap it ran under, whether the view
/// held more entities than that, and which view it read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadCoverage {
    pub cap: usize,
    pub truncated: bool,
    pub branch: Option<String>,
}

/// Entities from one load, kept with that same load's coverage so a reader
/// can never pair one load's entities with another load's flag.
#[derive(Clone)]
pub struct LoadedSnapshot {
    pub entities: Arc<Vec<StoredEntity>>,
    pub coverage: LoadCoverage,
}

impl LoadedSnapshot {
    pub async fn load(
        store: &Arc<dyn Store>,
        cap: usize,
        branch: Option<&str>,
    ) -> Result<Self, Status> {
        let result = load_all_with_cap(store, cap, branch).await?;
        Ok(Self {
            entities: Arc::new(result.entities),
            coverage: LoadCoverage {
                cap,
                truncated: result.truncated,
                branch: branch.map(str::to_owned),
            },
        })
    }
}

pub async fn load_all(
    store: &Arc<dyn Store>,
    branch: Option<&str>,
) -> Result<LoadAllResult, Status> {
    load_all_with_cap(store, crate::service::MAX_PROJECTION_ENTITIES, branch).await
}

/// Loads at most `cap` entities, probing one past the cap so a view of
/// exactly `cap` entities is not mistaken for a truncated one.
///
/// When the probe exceeds the store's own list ceiling the store cannot
/// return it, so a load that fills the cap is reported as truncated.
pub async fn load_all_with_cap(
    store: &Arc<dyn Store>,
    cap: usize,
    branch: Option<&str>,
) -> Result<LoadAllResult, Status> {
    let probe = cap.saturating_add(1);
    let mut entities = store
        .list(ListFilter::default(), Some(probe), branch)
        .await
        .map_err(store_err)?;
    let truncated = if probe > trogon_atlas_store::store::LIST_HARD_CAP {
        entities.len() >= cap
    } else {
        entities.len() > cap
    };
    entities.truncate(cap);
    if truncated {
        tracing::warn!(
            cap,
            "snapshot hit the entity cap; store has more entities than are \
             visible to read paths"
        );
    }
    Ok(LoadAllResult {
        entities,
        truncated,
    })
}

/// The concrete kinds an untyped slice ref may name, in probe order.
pub(crate) const SLICE_KINDS: [pb::EntityKind; 4] = [
    pb::EntityKind::CommandSlice,
    pb::EntityKind::ReadModelSlice,
    pb::EntityKind::AutomationSlice,
    pb::EntityKind::UiSlice,
];

/// Resolve an outbound target kind. Typed refs pass through; untyped slice
/// refs (Storyboard `slices[]` / trace steps) probe the four concrete slice
/// kinds against `known`, matching `closure()`.
fn resolve_to_kinds<S: std::hash::BuildHasher>(
    to_kind: Option<pb::EntityKind>,
    to_id: &pb::Id,
    known: &HashSet<pb::EntityKey, S>,
) -> Vec<pb::EntityKind> {
    if let Some(k) = to_kind {
        vec![k]
    } else {
        for probe in SLICE_KINDS {
            if known.contains(&pb::EntityKey::new(probe, to_id)) {
                return vec![probe];
            }
        }
        Vec::new()
    }
}

pub fn outgoing_of(entity: &pb::Entity) -> Result<Vec<pb::Reference>, Status> {
    outgoing_of_resolved(entity, &HashSet::new())
}

/// Like [`outgoing_of`], but resolves intentionally-untyped slice refs against
/// `known` (same probe order as [`closure`]).
pub fn outgoing_of_resolved<S: std::hash::BuildHasher>(
    entity: &pb::Entity,
    known: &HashSet<pb::EntityKey, S>,
) -> Result<Vec<pb::Reference>, Status> {
    let (Some(from_kind), Some(from_id)) = (ref_entity_kind(entity), ref_entity_id(entity)) else {
        return Ok(Vec::new());
    };
    let from_ref = pb::EntityRef {
        kind: from_kind as i32,
        id: Some(from_id.clone()),
    };
    let mut out = Vec::new();
    let refs = checked_refs(entity)?;
    let group_ids = group_connection_ids(entity, &refs)?;
    for o in refs {
        for to_kind in resolve_to_kinds(o.to_kind, &o.to_id, known) {
            let (responsibility, membership) = responsibility_provenance(entity, &o.from_field);
            let (catalog_subject, document_selection, connection_id, step_id) =
                catalog_provenance(entity, &o.from_field, &group_ids);
            out.push(pb::Reference {
                from: Some(from_ref.clone()),
                from_field: o.from_field.clone(),
                to: Some(pb::EntityRef {
                    kind: to_kind as i32,
                    id: Some(o.to_id.clone()),
                }),
                responsibility,
                membership,
                from_uid: entity_uid(entity),
                catalog_subject,
                document_selection,
                connection_id,
                step_id,
                target_step_id: None,
                business_property_status: None,
            });
        }
    }
    out.extend(transition_references(entity));
    Ok(out)
}

/// Same-owner transition structure is surfaced as self-references carrying
/// the internal step descriptors instead of fabricating cross-entity refs.
fn transition_references(entity: &pb::Entity) -> Vec<pb::Reference> {
    let (Some(graph), Some(kind), Some(id)) = (
        trogon_atlas_core::design_topology::graph(entity),
        ref_entity_kind(entity),
        ref_entity_id(entity),
    ) else {
        return Vec::new();
    };
    let owner = pb::EntityRef {
        kind: kind as i32,
        id: Some(id.clone()),
    };
    let uid = entity_uid(entity);
    trogon_atlas_core::design_topology::transitions(graph)
        .into_iter()
        .map(|edge| pb::Reference {
            from: Some(owner.clone()),
            from_field: format!(
                "steps[{}].transitions[{}]",
                edge.step_index, edge.transition_index
            ),
            to: Some(owner.clone()),
            from_uid: uid.clone(),
            connection_id: edge.connection_id,
            step_id: edge.source_step_id,
            target_step_id: edge.target_step_id,
            ..Default::default()
        })
        .collect()
}

/// Which end of a `pb::Reference` is the "other entity" relative to the
/// caller. For incoming refs (queried entity is `to`), the other end is
/// `from`: the referrer. For outgoing refs (queried entity is `from`),
/// the other end is `to`: the target. The earlier implementation always
/// preferred `from` with a `to` fallback, which silently filtered the
/// wrong side for outgoing references.
#[derive(Clone, Copy, Debug)]
pub enum RefSide {
    From,
    To,
}

#[must_use]
pub fn filter_refs_by_kinds(
    refs: Vec<pb::Reference>,
    kinds: &[pb::EntityKind],
    other_side: RefSide,
) -> Vec<pb::Reference> {
    if kinds.is_empty() {
        return refs;
    }
    let set: HashSet<i32> = kinds.iter().map(|k| *k as i32).collect();
    refs.into_iter()
        .filter(|r| {
            let endpoint = match other_side {
                RefSide::From => r.from.as_ref(),
                RefSide::To => r.to.as_ref(),
            };
            let other_kind = endpoint.map_or(0, |e| e.kind);
            set.contains(&other_kind)
        })
        .collect()
}

/// Supersession ancestors: walk `supersedes` links backward from (kind, id),
/// returning the chain in order of descending recency (the requested entity
/// first, then its predecessor, etc.).
#[must_use]
pub fn supersession_history(
    all: &[StoredEntity],
    kind: pb::EntityKind,
    id: &pb::Id,
) -> Vec<pb::EntityRef> {
    let by_key: HashMap<pb::EntityKey, &StoredEntity> = all
        .iter()
        .filter_map(|se| {
            let k = ref_entity_kind(&se.entity)?;
            let i = ref_entity_id(&se.entity)?;
            Some((pb::EntityKey::new(k, i), se))
        })
        .collect();

    let mut chain: Vec<pb::EntityRef> = Vec::new();
    let mut seen: HashSet<pb::EntityKey> = HashSet::new();
    let mut cursor: Option<(pb::EntityKind, pb::Id)> = Some((kind, id.clone()));
    while let Some((k, cur_id)) = cursor.take() {
        let key = pb::EntityKey::new(k, &cur_id);
        if !seen.insert(key.clone()) {
            break;
        }
        chain.push(pb::EntityRef {
            kind: k as i32,
            id: Some(cur_id.clone()),
        });
        if let Some(se) = by_key.get(&key) {
            if let Some(s) = supersedes_of(&se.entity) {
                cursor = Some((k, s.clone()));
            }
        }
    }
    chain
}

/// Supersession descendants: walk forward to find entities whose `supersedes`
/// equals our target, recursively.
///
/// Same-kind-only by design. The `parents` index is keyed by
/// `(child_kind, parent_id)`, so a supersession that crosses kinds
/// (e.g. an event superseding a command) does NOT propagate. Cross-kind
/// supersession isn't a meaningful operation in the schema (every kind's
/// `supersedes` field references its own kind), but document it here so a
/// future widening (e.g. "deprecate this command in favor of an event") is
/// a deliberate choice rather than a silent gap in the walk.
pub fn supersession_descendants(
    all: &[StoredEntity],
    kind: pb::EntityKind,
    id: &pb::Id,
) -> Vec<pb::EntityRef> {
    let mut parents: HashMap<pb::EntityKey, Vec<pb::EntityRef>> = HashMap::new();
    for se in all {
        let (Some(child_kind), Some(child_id)) =
            (ref_entity_kind(&se.entity), ref_entity_id(&se.entity))
        else {
            continue;
        };
        if let Some(parent) = supersedes_of(&se.entity) {
            let key = pb::EntityKey::new(child_kind, parent);
            parents.entry(key).or_default().push(pb::EntityRef {
                kind: child_kind as i32,
                id: Some(child_id.clone()),
            });
        }
    }
    let mut out: Vec<pb::EntityRef> = Vec::new();
    let mut stack: Vec<(pb::EntityKind, pb::Id)> = vec![(kind, id.clone())];
    let mut seen: HashSet<pb::EntityKey> = HashSet::new();
    while let Some((k, cur_id)) = stack.pop() {
        let key = pb::EntityKey::new(k, &cur_id);
        if let Some(children) = parents.get(&key) {
            for c in children {
                let Some(cid) = c.id.as_ref() else { continue };
                let ck = match pb::EntityKind::try_from(c.kind) {
                    Ok(k) if k != pb::EntityKind::Unspecified => k,
                    _ => {
                        tracing::warn!(
                            kind_raw = c.kind,
                            "supersession_descendants: skipping node with unknown proto kind"
                        );
                        continue;
                    }
                };
                let ckey = pb::EntityKey::new(ck, cid);
                if seen.insert(ckey) {
                    out.push(c.clone());
                    stack.push((ck, cid.clone()));
                }
            }
        }
    }
    out
}

/// Referrer entries one unbridged-removal report may carry before it stops
/// and marks itself incomplete.
pub const UNBRIDGED_REFERRER_BUDGET: usize = 4_096;

pub struct UnbridgedReport {
    pub removals: Vec<pb::UnbridgedRemoval>,
    pub incomplete: bool,
}

/// Retired versions that no entity in `world` supersedes while the latest
/// version of some other entity still references them. `world` is the store
/// as it will be once the change lands.
pub fn unbridged_removals(
    world: &[StoredEntity],
    retired: &[pb::EntityRef],
) -> Result<UnbridgedReport, Status> {
    let mut bridged: HashSet<pb::EntityKey> = HashSet::new();
    let mut latest: HashMap<(pb::EntityKind, &str, &str), u64> = HashMap::new();
    for se in world {
        let (Some(kind), Some(id)) = (ref_entity_kind(&se.entity), ref_entity_id(&se.entity))
        else {
            continue;
        };
        if let Some(parent) = supersedes_of(&se.entity) {
            bridged.insert(pb::EntityKey::new(kind, parent));
        }
        let version = latest
            .entry((kind, id.namespace.as_str(), id.slug.as_str()))
            .or_default();
        *version = (*version).max(id.version);
    }
    let is_live = |r: &pb::EntityRef| {
        let (Ok(kind), Some(id)) = (pb::EntityKind::try_from(r.kind), r.id.as_ref()) else {
            return false;
        };
        latest.get(&(kind, id.namespace.as_str(), id.slug.as_str())) == Some(&id.version)
    };
    let retired_keys: Vec<pb::EntityKey> = retired
        .iter()
        .filter_map(|entity| {
            let kind = pb::EntityKind::try_from(entity.kind).ok()?;
            let id = entity.id.as_ref()?;
            Some(pb::EntityKey::new(kind, id))
        })
        .collect();
    let index = ReverseIndex::build_counted(
        world,
        responsibility_occurrence_count(world)?,
        &retired_keys,
    )?;
    let mut report = UnbridgedReport {
        removals: Vec::new(),
        incomplete: false,
    };
    let mut seen: HashSet<pb::EntityKey> = HashSet::new();
    let mut emitted = 0;
    for entity in retired {
        let (Ok(kind), Some(id)) = (pb::EntityKind::try_from(entity.kind), entity.id.as_ref())
        else {
            continue;
        };
        let key = pb::EntityKey::new(kind, id);
        if bridged.contains(&key) || !seen.insert(key) {
            continue;
        }
        let room = UNBRIDGED_REFERRER_BUDGET - emitted;
        let referrers: Vec<pb::Reference> = index
            .incoming(kind, id)
            .iter()
            .filter(|r| r.from_field != "supersedes")
            .filter(|r| {
                r.from
                    .as_ref()
                    .is_some_and(|from| from != entity && is_live(from))
            })
            .take(room + 1)
            .cloned()
            .collect();
        if referrers.is_empty() {
            continue;
        }
        if referrers.len() > room {
            report.incomplete = true;
            break;
        }
        emitted += referrers.len();
        report.removals.push(pb::UnbridgedRemoval {
            entity: Some(entity.clone()),
            remaining_referrers: referrers,
        });
    }
    Ok(report)
}

#[must_use]
pub fn entity_lookup(all: &[StoredEntity]) -> HashMap<pb::EntityKey, pb::Entity> {
    all.iter()
        .filter_map(|se| {
            let k = ref_entity_kind(&se.entity)?;
            let i = ref_entity_id(&se.entity)?;
            Some((pb::EntityKey::new(k, i), se.entity.clone()))
        })
        .collect()
}

pub struct Closure {
    pub entities: HashMap<String, pb::Entity>,
    pub truncated: bool,
    /// Keys the walk reached that `all` does not hold. Against a capped
    /// snapshot they may still exist in the store; the walk skips them
    /// without setting `truncated`.
    pub missing: Vec<(pb::EntityKind, pb::Id)>,
}

pub fn closure(
    all: &[StoredEntity],
    roots: &[pb::EntityRef],
    max_entities: usize,
    metrics: &ServerMetrics,
) -> Result<Closure, Status> {
    let by_key = entity_lookup(all);
    let mut out: HashMap<String, pb::Entity> = HashMap::new();
    let mut truncated = false;
    let mut responsibility_occurrences = 0usize;
    let mut missing: Vec<(pb::EntityKind, pb::Id)> = Vec::new();
    let mut missing_seen: HashSet<pb::EntityKey> = HashSet::new();
    let mut queue: VecDeque<(pb::EntityKind, pb::Id)> = VecDeque::new();
    for r in roots {
        let Some(id) = r.id.as_ref() else { continue };
        let Ok(k) = pb::EntityKind::try_from(r.kind) else {
            continue;
        };
        queue.push_back((k, id.clone()));
    }
    while let Some((k, id)) = queue.pop_front() {
        let canon = trogon_atlas_proto::canonical::id_string(k, &id);
        if out.contains_key(&canon) {
            continue;
        }
        if out.len() >= max_entities {
            truncated = true;
            break;
        }
        let key = pb::EntityKey::new(k, &id);
        let Some(entity) = by_key.get(&key) else {
            if missing_seen.insert(key) {
                missing.push((k, id));
            }
            continue;
        };
        let Ok(count) = crate::decision_document_resources::checked_occurrence_count(entity) else {
            truncated = true;
            break;
        };
        responsibility_occurrences = responsibility_occurrences.saturating_add(count);
        if check_responsibility_occurrence_count(responsibility_occurrences).is_err() {
            truncated = true;
            break;
        }
        out.insert(canon, entity.clone());
        for o in checked_refs(entity)? {
            match o.to_kind {
                None => {
                    // Intentionally-untyped slice ref: probe each concrete slice kind.
                    let probes = [
                        pb::EntityKind::CommandSlice,
                        pb::EntityKind::ReadModelSlice,
                        pb::EntityKind::AutomationSlice,
                        pb::EntityKind::UiSlice,
                    ];
                    let mut found = false;
                    for probe in probes {
                        let pk = pb::EntityKey::new(probe, &o.to_id);
                        if by_key.contains_key(&pk) {
                            queue.push_back((probe, o.to_id.clone()));
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        for probe in probes {
                            if missing_seen.insert(pb::EntityKey::new(probe, &o.to_id)) {
                                missing.push((probe, o.to_id.clone()));
                            }
                        }
                    }
                }
                Some(to_kind) => {
                    queue.push_back((to_kind, o.to_id.clone()));
                }
            }
        }
    }
    if truncated {
        tracing::warn!(cap = max_entities, "graph closure truncated");
        metrics.record_graph_closure_truncation();
    }
    Ok(Closure {
        entities: out,
        truncated,
        missing,
    })
}

/// What a shared board carries: the root and everything it reaches in its
/// own namespace, plus the entities in other namespaces those reference.
#[derive(Default)]
pub struct BoardClosure {
    pub own: Vec<pb::Entity>,
    pub external: Vec<pb::Entity>,
    pub truncated: bool,
    /// Keys the board references that `all` does not hold, each once.
    pub missing: Vec<pb::EntityKey>,
}

/// Walks from `root` through its own namespace only. A reference into
/// another namespace lands in `external` and is not followed, so a shared
/// board never carries another context's internals.
pub fn board_closure(
    all: &[StoredEntity],
    root: &pb::Entity,
    max_entities: usize,
    metrics: &ServerMetrics,
    types: &TranscodePool,
) -> Result<BoardClosure, Status> {
    // Borrowed, so a request copies only the entities the board returns.
    let by_key: HashMap<pb::EntityKey, &pb::Entity> = all
        .iter()
        .filter_map(|se| {
            let key = pb::EntityKey::new(ref_entity_kind(&se.entity)?, ref_entity_id(&se.entity)?);
            Some((key, &se.entity))
        })
        .collect();
    let known: HashSet<pb::EntityKey> = by_key.keys().cloned().collect();
    let owners = TypeOwners::build(all);
    let (Some(root_kind), Some(root_id)) = (ref_entity_kind(root), ref_entity_id(root)) else {
        return Ok(BoardClosure::default());
    };
    let mut board = BoardClosure {
        own: vec![root.clone()],
        ..BoardClosure::default()
    };
    let mut seen: HashSet<pb::EntityKey> = HashSet::from([pb::EntityKey::new(root_kind, root_id)]);
    let mut queue: VecDeque<pb::EntityKey> = board_targets(root, &known, &owners, types)?.into();
    while let Some(key) = queue.pop_front() {
        if !seen.insert(key.clone()) {
            continue;
        }
        let Some(&entity) = by_key.get(&key) else {
            board.missing.push(key);
            continue;
        };
        if key.namespace != root_id.namespace {
            board.external.push(entity.clone());
            continue;
        }
        if board.own.len() >= max_entities {
            board.truncated = true;
            continue;
        }
        board.own.push(entity.clone());
        queue.extend(board_targets(entity, &known, &owners, types)?);
    }
    if board.truncated {
        tracing::warn!(cap = max_entities, "board closure truncated");
        metrics.record_graph_closure_truncation();
    }
    Ok(board)
}

/// Every entity `entity` needs to load elsewhere: its references, the type
/// libraries that own its tenant payloads, and the `Schema` it declares.
fn board_targets(
    entity: &pb::Entity,
    known: &HashSet<pb::EntityKey>,
    owners: &TypeOwners,
    types: &TranscodePool,
) -> Result<Vec<pb::EntityKey>, Status> {
    let mut refs = outgoing_of_resolved(entity, known)?;
    refs.extend(owners.schema_ref(entity));
    let mut out: Vec<pb::EntityKey> = refs
        .into_iter()
        .filter_map(|r| {
            let to = r.to?;
            Some(pb::EntityKey::new(
                pb::EntityKind::try_from(to.kind).ok()?,
                to.id.as_ref()?,
            ))
        })
        .collect();
    out.extend(
        trogon_atlas_core::schema::declared_schema_id(entity)
            .map(|id| pb::EntityKey::new(pb::EntityKind::Schema, &id)),
    );
    // An untyped slice ref that names no slice in the snapshot cannot be
    // pinned to one kind, so every kind it could name is a target the walk
    // reports missing, as `closure()` does.
    for o in checked_refs(entity)? {
        if o.to_kind.is_none() && resolve_to_kinds(None, &o.to_id, known).is_empty() {
            out.extend(
                SLICE_KINDS
                    .iter()
                    .map(|&kind| pb::EntityKey::new(kind, &o.to_id)),
            );
        }
    }
    out.extend(board_type_libraries(entity, owners, types));
    Ok(out)
}

fn board_type_libraries(
    entity: &pb::Entity,
    owners: &TypeOwners,
    types: &TranscodePool,
) -> Vec<pb::EntityKey> {
    let Some(id) = ref_entity_id(entity) else {
        return Vec::new();
    };
    let Ok(desc) = types.entity_descriptor() else {
        return Vec::new();
    };
    let Ok(message) = DynamicMessage::decode(desc, entity.encode_to_vec().as_slice()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut pending = vec![Value::Message(message)];
    while let Some(value) = pending.pop() {
        match value {
            Value::Message(mut message) => {
                let desc = message.descriptor();
                if desc.full_name() == "google.protobuf.Any" {
                    let Some(Value::String(raw_url)) = message.take_field_by_name("type_url")
                    else {
                        continue;
                    };
                    let Ok(type_url) = trogon_atlas_types::TypeUrl::parse(&raw_url) else {
                        continue;
                    };
                    if let Some(owner) = owners.owner(&id.namespace, type_url.full_name()) {
                        out.push(pb::EntityKey::new(pb::EntityKind::TypeLibrary, owner));
                    }
                    if let (Some(payload_desc), Some(Value::Bytes(bytes))) = (
                        desc.parent_pool().get_message_by_name(type_url.full_name()),
                        message.take_field_by_name("value"),
                    ) {
                        if let Ok(payload) = DynamicMessage::decode(payload_desc, bytes) {
                            pending.push(Value::Message(payload));
                        }
                    }
                }
                pending.extend(message.take_fields().map(|(_, value)| value));
            }
            Value::List(values) => pending.extend(values),
            Value::Map(values) => pending.extend(values.into_values()),
            _ => {}
        }
    }
    out.sort_by(|a, b| (&a.namespace, &a.slug, a.version).cmp(&(&b.namespace, &b.slug, b.version)));
    out.dedup();
    out
}

#[must_use]
pub fn resolve_entities(all: &[StoredEntity], refs: &[pb::EntityRef]) -> Vec<pb::Entity> {
    let by_key: HashMap<pb::EntityKey, pb::Entity> = all
        .iter()
        .filter_map(|se| {
            let k = ref_entity_kind(&se.entity)?;
            let i = ref_entity_id(&se.entity)?;
            Some((pb::EntityKey::new(k, i), se.entity.clone()))
        })
        .collect();
    refs.iter()
        .filter_map(|r| {
            let id = r.id.as_ref()?;
            let k = pb::EntityKind::try_from(r.kind).ok()?;
            by_key.get(&pb::EntityKey::new(k, id)).cloned()
        })
        .collect()
}

fn supersedes_of(entity: &pb::Entity) -> Option<&pb::Id> {
    use pb::entity::Kind as K;
    match entity.kind.as_ref()? {
        K::Event(x) => x.supersedes.as_ref(),
        K::Command(x) => x.supersedes.as_ref(),
        K::ReadModel(x) => x.supersedes.as_ref(),
        K::Processor(x) => x.supersedes.as_ref(),
        K::Ui(x) => x.supersedes.as_ref(),
        K::Persona(x) => x.supersedes.as_ref(),
        K::Swimlane(x) => x.supersedes.as_ref(),
        K::CommandSlice(x) => x.supersedes.as_ref(),
        K::ReadModelSlice(x) => x.supersedes.as_ref(),
        K::AutomationSlice(x) => x.supersedes.as_ref(),
        K::Storyboard(x) => x.supersedes.as_ref(),
        K::EventModel(x) => x.supersedes.as_ref(),
        K::Component(x) => x.supersedes.as_ref(),
        K::ExternalSystem(x) => x.supersedes.as_ref(),
        K::Tracker(x) => x.supersedes.as_ref(),
        K::BoundedContext(x) => x.supersedes.as_ref(),
        K::Domain(x) => x.supersedes.as_ref(),
        K::Subdomain(x) => x.supersedes.as_ref(),
        K::Schema(x) => x.supersedes.as_ref(),
        K::Project(x) => x.supersedes.as_ref(),
        K::Screen(x) => x.supersedes.as_ref(),
        K::Term(x) => x.supersedes.as_ref(),
        K::Ambiguity(x) => x.supersedes.as_ref(),
        K::UiSlice(x) => x.supersedes.as_ref(),
        K::ServiceLevelIndicator(x) => x.supersedes.as_ref(),
        K::ServiceLevelObjective(x) => x.supersedes.as_ref(),
        K::AlertPolicy(x) => x.supersedes.as_ref(),
        K::AlertNotificationTarget(x) => x.supersedes.as_ref(),
        K::TypeLibrary(x) => x.supersedes.as_ref(),
        K::Channel(x) => x.supersedes.as_ref(),
        K::DataStore(x) => x.supersedes.as_ref(),
        K::Specification(x) => x.supersedes.as_ref(),
        K::DataProduct(x) => x.supersedes.as_ref(),
        K::Team(x) => x.supersedes.as_ref(),
        K::Person(x) => x.supersedes.as_ref(),
        K::Decision(x) => x.supersedes.as_ref(),
        K::Document(x) => x.supersedes.as_ref(),
        K::DesignGraph(x) => x.supersedes.as_ref(),
        K::SystemGroup(x) => x.supersedes.as_ref(),
        K::Enumeration(x) => x.supersedes.as_ref(),
    }
}

/// True for the outbound ref a container uses to list one of its members.
fn is_container_member_ref(source: pb::EntityKind, from_field: &str) -> bool {
    match source {
        pb::EntityKind::EventModel | pb::EntityKind::Component => {
            from_field.starts_with("members[")
        }
        pb::EntityKind::Storyboard => {
            from_field.starts_with("slices[") || from_field.starts_with("traces[")
        }
        _ => false,
    }
}

/// Breadth-first impact analysis from a root `EntityRef`. Each visited node
/// records hop count and the path of references taken to reach it. Unless
/// `include_containers` is set, a non-root container (event model, storyboard,
/// component) is emitted but its members are not walked.
pub struct Impact {
    pub nodes: Vec<pb::ImpactNode>,
    pub depth_limited: bool,
}

pub fn impact(
    all: &[StoredEntity],
    root_kind: pb::EntityKind,
    root_id: &pb::Id,
    max_depth: u32,
    follow_incoming: bool,
    include_containers: bool,
) -> Result<Impact, Status> {
    let known: HashSet<pb::EntityKey> = all
        .iter()
        .filter_map(|se| {
            let k = ref_entity_kind(&se.entity)?;
            let i = ref_entity_id(&se.entity)?;
            Some(pb::EntityKey::new(k, i))
        })
        .collect();
    let owners = TypeOwners::build(all);
    let mut outbound: HashMap<pb::EntityKey, Vec<pb::Reference>> = HashMap::new();
    for se in all {
        let (Some(k), Some(i)) = (ref_entity_kind(&se.entity), ref_entity_id(&se.entity)) else {
            continue;
        };
        let mut refs = outgoing_of_resolved(&se.entity, &known)?;
        refs.extend(owners.schema_ref(&se.entity));
        outbound.insert(pb::EntityKey::new(k, i), refs);
    }
    let reverse = ReverseIndex::build(all)?;

    let root_ref = pb::EntityRef {
        kind: root_kind as i32,
        id: Some(root_id.clone()),
    };
    let mut out: Vec<pb::ImpactNode> = vec![pb::ImpactNode {
        entity: Some(root_ref.clone()),
        depth: 0,
        path: Vec::new(),
    }];

    // Emission and expansion are separate. A business edge names its target
    // and stops, but that target can still be expanded by a parallel type walk.
    let mut emitted: HashSet<pb::EntityKey> = HashSet::new();
    let mut expanded: HashSet<pb::EntityKey> = HashSet::new();
    let root_key = pb::EntityKey::new(root_kind, root_id);
    emitted.insert(root_key.clone());
    expanded.insert(root_key);

    let mut queue: VecDeque<(pb::EntityKind, pb::Id, u32, Vec<pb::Reference>)> = VecDeque::new();
    queue.push_back((root_kind, root_id.clone(), 0, Vec::new()));

    let mut depth_limited = false;
    while let Some((k, id, depth, path)) = queue.pop_front() {
        let key = pb::EntityKey::new(k, &id);
        // Tag each ref with the side we should walk to. For an outbound
        // ref (`from = self`), the neighbor is `r.to`. For an incoming
        // ref pulled from the reverse index (`to = self`), the neighbor
        // is `r.from`. Folding both into one list with a single rule
        // (the prior code: "prefer r.from when follow_incoming") sent
        // outbound traversals back to the current node and silently
        // dropped every outbound neighbor.
        let mut next_refs: Vec<(pb::Reference, bool)> = Vec::new();
        if let Some(rs) = outbound.get(&key) {
            next_refs.extend(rs.iter().cloned().map(|r| (r, false)));
        }
        if follow_incoming {
            next_refs.extend(reverse.incoming(k, &id).iter().cloned().map(|r| (r, true)));
        }
        for (r, is_incoming) in next_refs {
            let other = if is_incoming {
                r.from.clone()
            } else {
                r.to.clone()
            };
            let Some(other) = other else { continue };
            let Some(oid) = other.id.as_ref() else {
                continue;
            };
            let ok = match pb::EntityKind::try_from(other.kind) {
                Ok(k) if k != pb::EntityKind::Unspecified => k,
                _ => {
                    tracing::warn!(
                        kind_raw = other.kind,
                        "impact: skipping node with unknown proto kind in BFS traversal"
                    );
                    continue;
                }
            };
            // A container lists every member, so walking down through one
            // reaches siblings that never depend on the root. The root itself
            // is exempt so impact of a container still lists its members.
            if !is_incoming
                && !include_containers
                && depth > 0
                && is_container_member_ref(k, &r.from_field)
            {
                continue;
            }
            let okey = pb::EntityKey::new(ok, oid);
            let business_edge = !is_incoming && r.from_field.contains("property_relationships[");
            if depth >= max_depth {
                depth_limited |= if business_edge {
                    !emitted.contains(&okey)
                } else {
                    !expanded.contains(&okey)
                };
                continue;
            }
            if expanded.contains(&okey) {
                continue;
            }
            let mut new_path = path.clone();
            new_path.push(r);
            if business_edge {
                if emitted.insert(okey) {
                    out.push(pb::ImpactNode {
                        entity: Some(pb::EntityRef {
                            kind: ok as i32,
                            id: Some(oid.clone()),
                        }),
                        depth: depth + 1,
                        path: new_path,
                    });
                }
                continue;
            }
            if emitted.insert(okey.clone()) {
                out.push(pb::ImpactNode {
                    entity: Some(pb::EntityRef {
                        kind: ok as i32,
                        id: Some(oid.clone()),
                    }),
                    depth: depth + 1,
                    path: new_path.clone(),
                });
            }
            if expanded.insert(okey) {
                queue.push_back((ok, oid.clone(), depth + 1, new_path));
            }
        }
    }
    Ok(Impact {
        nodes: out,
        depth_limited,
    })
}

fn entity_uid(entity: &pb::Entity) -> String {
    entity
        .system
        .as_ref()
        .map_or_else(String::new, |system| system.uid.clone())
}

fn responsibility_provenance(
    entity: &pb::Entity,
    field: &str,
) -> (Option<pb::Responsibility>, Option<pb::TeamMember>) {
    fn index(field: &str, collection: &str) -> Option<usize> {
        field
            .strip_prefix(collection)?
            .strip_prefix('[')?
            .split_once(']')?
            .0
            .parse()
            .ok()
    }
    let assignment = index(field, "responsibilities")
        .and_then(|index| crate::responsibility_resources::assignments(entity).get(index))
        .cloned();
    let membership = match &entity.kind {
        Some(pb::entity::Kind::Team(team)) => index(field, "members")
            .and_then(|index| team.members.get(index))
            .cloned(),
        _ => None,
    };
    (assignment, membership)
}

fn group_connection_ids(
    entity: &pb::Entity,
    refs: &[OutboundRef],
) -> Result<HashMap<String, pb::ConnectionId>, Status> {
    if refs
        .iter()
        .any(|reference| reference.from_field.contains(".groups["))
    {
        trogon_atlas_core::agent_metadata::group_item_connection_ids(entity)
            .map_err(|_| malformed_metadata())
    } else {
        Ok(HashMap::new())
    }
}

fn indexed_prefix(field: &str, prefix: &str) -> Option<usize> {
    field
        .strip_prefix(prefix)?
        .split_once(']')
        .and_then(|(index, _)| index.parse().ok())
}

fn schema_binding_index(field: &str) -> Option<(usize, usize)> {
    let rest = field.strip_prefix("messages[")?;
    let (message, rest) = rest.split_once("].schemas[")?;
    let (binding, suffix) = rest.split_once(']')?;
    if suffix.is_empty() || suffix.starts_with('.') {
        Some((message.parse().ok()?, binding.parse().ok()?))
    } else {
        None
    }
}

fn catalog_provenance(
    entity: &pb::Entity,
    field: &str,
    group_ids: &HashMap<String, pb::ConnectionId>,
) -> (
    Option<pb::CatalogSubject>,
    Option<pb::DocumentSelection>,
    Option<pb::ConnectionId>,
    Option<pb::LocalValueId>,
) {
    let mut reference = pb::Reference {
        from_field: field.to_owned(),
        ..Default::default()
    };
    trogon_atlas_core::decision_document::decorate_reference(entity, &mut reference);
    if let Some(index) = field
        .strip_prefix("relationships[")
        .and_then(|rest| rest.split_once(']'))
        .and_then(|(index, suffix)| suffix.starts_with(".target.").then_some(index))
        .and_then(|index| index.parse::<usize>().ok())
    {
        reference.connection_id =
            trogon_atlas_core::architectural_relationships::relationships(entity)
                .get(index)
                .and_then(|relationship| relationship.connection_id.clone());
    }
    if let Some(index) = field
        .strip_prefix("communications[")
        .and_then(|rest| rest.split_once(']'))
        .and_then(|(index, suffix)| {
            (suffix.starts_with(".peer.") || suffix == ".message.specification").then_some(index)
        })
        .and_then(|index| index.parse::<usize>().ok())
    {
        reference.connection_id = trogon_atlas_core::communication_intent::declarations(entity)
            .get(index)
            .and_then(|declaration| declaration.connection_id.clone());
    }
    if let Some(index) = field
        .strip_prefix("ui_hostings[")
        .and_then(|rest| rest.split_once(']'))
        .and_then(|(index, suffix)| (suffix == ".ui").then_some(index))
        .and_then(|index| index.parse::<usize>().ok())
    {
        if let Some(pb::entity::Kind::Component(component)) = &entity.kind {
            reference.connection_id = component
                .ui_hostings
                .get(index)
                .and_then(|hosting| hosting.connection_id.clone());
        }
    }
    if let Some(id) = group_ids.get(field) {
        reference.connection_id = Some(id.clone());
    }
    if let Some(index) = indexed_prefix(field, "resource_associations[") {
        if let Some(pb::entity::Kind::DataProduct(product)) = &entity.kind {
            reference.connection_id = product
                .resource_associations
                .get(index)
                .and_then(|association| association.connection_id.clone());
        }
    }
    if let Some(index) = indexed_prefix(field, "message_channels[") {
        if let Some(pb::entity::Kind::Specification(specification)) = &entity.kind {
            reference.connection_id = specification
                .message_channels
                .get(index)
                .and_then(|declaration| declaration.connection_id.clone());
        }
    }
    if let Some((message, binding)) = schema_binding_index(field) {
        if let Some(pb::entity::Kind::Specification(specification)) = &entity.kind {
            reference.connection_id = specification
                .messages
                .get(message)
                .and_then(|message| message.schemas.get(binding))
                .and_then(|binding| binding.connection_id.clone());
        }
    }
    if let Ok(Some(occurrence)) =
        trogon_atlas_core::message_claims::reference_occurrence(entity, field)
    {
        reference.connection_id = occurrence.id.map(Into::into);
    }
    if let Some(index) = field
        .strip_prefix("property_relationships[")
        .and_then(|rest| rest.split_once(']'))
        .and_then(|(index, suffix)| (suffix == ".target_entity").then_some(index))
        .and_then(|index| index.parse::<usize>().ok())
    {
        if let Some(pb::entity::Kind::Schema(schema)) = &entity.kind {
            reference.connection_id = schema
                .property_relationships
                .get(index)
                .and_then(|relationship| relationship.connection_id.clone());
        }
    }
    if let Some((collection, index)) = field.split_once(']').and_then(|(head, _)| {
        let (collection, index) = head.split_once('[')?;
        Some((collection, index.parse::<usize>().ok()?))
    }) {
        let connection_id = match (&entity.kind, collection) {
            (Some(pb::entity::Kind::SystemGroup(v)), "members") => {
                v.members.get(index).and_then(|v| v.connection_id.clone())
            }
            (Some(pb::entity::Kind::SystemGroup(v)), "relationships") => v
                .relationships
                .get(index)
                .and_then(|v| v.connection_id.clone()),
            (Some(pb::entity::Kind::SystemGroup(v)), "actors") => {
                v.actors.get(index).and_then(|v| v.connection_id.clone())
            }
            (Some(pb::entity::Kind::Domain(v)), "members") => {
                v.members.get(index).and_then(|v| v.connection_id.clone())
            }
            _ => None,
        };
        if connection_id.is_some() {
            reference.connection_id = connection_id;
        }
    }
    if let Some(index) = field
        .strip_prefix("links[")
        .and_then(|rest| rest.split_once(']'))
        .and_then(|(index, suffix)| (suffix == ".target").then_some(index))
        .and_then(|index| index.parse::<usize>().ok())
    {
        reference.connection_id = trogon_atlas_core::channel_links::links(entity)
            .get(index)
            .and_then(|link| link.connection_id.clone());
    }
    if let Some(index) = field
        .strip_prefix("storage_claims[")
        .and_then(|rest| rest.split_once(']'))
        .and_then(|(index, suffix)| {
            (suffix == ".store" || suffix == ".attachment.owner").then_some(index)
        })
        .and_then(|index| index.parse::<usize>().ok())
    {
        reference.connection_id = trogon_atlas_core::storage_claims::claims(entity)
            .get(index)
            .and_then(|claim| claim.connection_id.clone());
    }
    (
        reference.catalog_subject,
        reference.document_selection,
        reference.connection_id,
        reference.step_id,
    )
}

#[cfg(test)]
mod impact_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use trogon_atlas_store::store::StoredEntity;

    use super::*;

    fn id(ns: &str, slug: &str) -> pb::Id {
        pb::Id {
            namespace: ns.into(),
            slug: slug.into(),
            version: 1,
        }
    }

    fn stored_command_slice(
        ns: &str,
        slug: &str,
        emits_event: Option<(&str, &str)>,
    ) -> StoredEntity {
        let mut slice = pb::CommandSlice {
            id: Some(id(ns, slug)),
            title: slug.into(),
            ..Default::default()
        };
        if let Some((ens, eslug)) = emits_event {
            slice.emitted_events = vec![pb::EventEdge {
                event: Some(pb::EventRef {
                    id: Some(id(ens, eslug)),
                }),
                ..Default::default()
            }];
        }
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::CommandSlice(slice)),
            },
            etag: String::new(),
        }
    }

    fn stored_event(ns: &str, slug: &str) -> StoredEntity {
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Event(pb::Event {
                    id: Some(id(ns, slug)),
                    title: slug.into(),
                    ..Default::default()
                })),
            },
            etag: String::new(),
        }
    }

    fn stored_schema(ns: &str, slug: &str, targets: &[(&str, &str)]) -> StoredEntity {
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Schema(pb::Schema {
                    id: Some(id(ns, slug)),
                    property_relationships: targets
                        .iter()
                        .map(
                            |(target_ns, target_slug)| pb::BusinessPropertyRelationship {
                                target_entity: Some(pb::SchemaRef {
                                    id: Some(id(target_ns, target_slug)),
                                }),
                                ..Default::default()
                            },
                        )
                        .collect(),
                    ..Default::default()
                })),
            },
            etag: String::new(),
        }
    }

    /// Regression test for the `follow_incoming=true` ref-side bug: an
    /// outbound ref from the root must visit `r.to`, not `r.from`. Before
    /// the fix, every impact traversal with `follow_incoming=true`
    /// silently dropped outbound neighbors and reported only the root.
    #[test]
    fn impact_visits_outbound_neighbor_when_follow_incoming() {
        let all = vec![
            stored_command_slice("orders", "place-slice", Some(("orders", "placed"))),
            stored_event("orders", "placed"),
        ];
        let nodes = impact(
            &all,
            pb::EntityKind::CommandSlice,
            &id("orders", "place-slice"),
            3,
            /*follow_incoming=*/ true,
            /*include_containers=*/ false,
        )
        .unwrap()
        .nodes;
        let entity_ids: Vec<String> = nodes
            .iter()
            .filter_map(|n| {
                let e = n.entity.as_ref()?;
                let i = e.id.as_ref()?;
                Some(format!("{:?}/{}/{}", e.kind, i.namespace, i.slug))
            })
            .collect();
        assert!(
            entity_ids.iter().any(|s| s.contains("placed")),
            "impact dropped the outbound event: {entity_ids:?}"
        );
        assert!(
            entity_ids.iter().any(|s| s.contains("place")),
            "root must always be present: {entity_ids:?}"
        );
    }

    fn stored_event_model(
        ns: &str,
        slug: &str,
        members: &[(pb::EntityKind, &str)],
    ) -> StoredEntity {
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::EventModel(pb::EventModel {
                    id: Some(id(ns, slug)),
                    title: slug.into(),
                    members: members
                        .iter()
                        .map(|(k, s)| pb::EntityRef {
                            kind: *k as i32,
                            id: Some(id(ns, s)),
                        })
                        .collect(),
                    ..Default::default()
                })),
            },
            etag: String::new(),
        }
    }

    fn impact_slugs(include_containers: bool) -> Vec<String> {
        let all = vec![
            stored_event_model(
                "shop",
                "model",
                &[
                    (pb::EntityKind::CommandSlice, "cart"),
                    (pb::EntityKind::CommandSlice, "reviews"),
                ],
            ),
            stored_command_slice("shop", "cart", None),
            stored_command_slice("shop", "reviews", None),
        ];
        let nodes = impact(
            &all,
            pb::EntityKind::CommandSlice,
            &id("shop", "cart"),
            4,
            true,
            include_containers,
        )
        .unwrap()
        .nodes;
        nodes
            .iter()
            .filter_map(|n| n.entity.as_ref()?.id.as_ref().map(|i| i.slug.clone()))
            .collect()
    }

    /// Pins that a container is reported but not walked down into, so an
    /// unrelated sibling member is not part of the impact.
    #[test]
    fn impact_does_not_expand_container_members_by_default() {
        let slugs = impact_slugs(false);
        assert!(slugs.contains(&"model".to_string()), "{slugs:?}");
        assert!(!slugs.contains(&"reviews".to_string()), "{slugs:?}");
    }

    #[test]
    fn impact_expands_container_members_when_requested() {
        let slugs = impact_slugs(true);
        assert!(slugs.contains(&"model".to_string()), "{slugs:?}");
        assert!(slugs.contains(&"reviews".to_string()), "{slugs:?}");
    }

    #[test]
    fn impact_of_container_root_lists_its_members() {
        let all = vec![
            stored_event_model("shop", "model", &[(pb::EntityKind::CommandSlice, "cart")]),
            stored_command_slice("shop", "cart", None),
        ];
        let nodes = impact(
            &all,
            pb::EntityKind::EventModel,
            &id("shop", "model"),
            2,
            true,
            false,
        )
        .unwrap()
        .nodes;
        assert_eq!(nodes.len(), 2);
    }

    fn two_slices_sharing_an_event() -> Vec<StoredEntity> {
        vec![
            stored_command_slice("orders", "place", Some(("orders", "placed"))),
            stored_command_slice("orders", "replace", Some(("orders", "placed"))),
            stored_event("orders", "placed"),
        ]
    }

    #[test]
    fn impact_is_depth_limited_when_the_bound_cuts_a_reachable_entity() {
        let all = two_slices_sharing_an_event();
        let cut = impact(
            &all,
            pb::EntityKind::CommandSlice,
            &id("orders", "place"),
            1,
            true,
            false,
        )
        .unwrap();
        assert_eq!(cut.nodes.len(), 2);
        assert!(cut.depth_limited);
    }

    #[test]
    fn impact_is_not_depth_limited_when_the_bound_reaches_everything() {
        let all = two_slices_sharing_an_event();
        let whole = impact(
            &all,
            pb::EntityKind::CommandSlice,
            &id("orders", "place"),
            2,
            true,
            false,
        )
        .unwrap();
        assert_eq!(whole.nodes.len(), 3);
        assert!(!whole.depth_limited);
    }

    #[test]
    fn impact_does_not_mark_an_emitted_business_target_as_depth_limited() {
        let all = vec![
            stored_schema("shop", "root", &[("shop", "target")]),
            stored_schema("shop", "bridge", &[("shop", "root"), ("shop", "target")]),
            stored_schema("shop", "target", &[]),
        ];
        let bounded = impact(
            &all,
            pb::EntityKind::Schema,
            &id("shop", "root"),
            1,
            true,
            false,
        )
        .unwrap();
        assert_eq!(bounded.nodes.len(), 3);
        assert!(!bounded.depth_limited);
    }

    /// `filter_refs_by_kinds` must filter the *other* end of the ref,
    /// distinguished by `RefSide`. An incoming ref's referrer kind is in
    /// `from`; an outgoing ref's target kind is in `to`. The earlier
    /// implementation always preferred `from`, which silently filtered
    /// the wrong side for outgoing references.
    #[test]
    fn filter_refs_by_kinds_uses_correct_side() {
        let r = pb::Reference {
            from: Some(pb::EntityRef {
                kind: pb::EntityKind::Command as i32,
                id: Some(id("a", "b")),
            }),
            to: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("a", "c")),
            }),
            ..Default::default()
        };
        let kept_to = filter_refs_by_kinds(vec![r.clone()], &[pb::EntityKind::Event], RefSide::To);
        assert_eq!(kept_to.len(), 1, "RefSide::To should match `to.kind=Event`");
        let kept_from =
            filter_refs_by_kinds(vec![r.clone()], &[pb::EntityKind::Event], RefSide::From);
        assert_eq!(
            kept_from.len(),
            0,
            "RefSide::From should NOT match `from.kind=Command`"
        );
    }

    #[test]
    fn bug_reverse_index_includes_storyboard_slice_refs() {
        // Storyboard.slices[] emits outbound_refs with to_kind=None.
        // ReverseIndex::build currently `continue`s on None, so a CommandSlice
        // never learns which Storyboards point at it, unlike closure(), which
        // probes the four concrete slice kinds.
        let slice_id = id("orders", "place-slice");
        let board = StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Storyboard(pb::Storyboard {
                    id: Some(id("orders", "happy-path")),
                    title: "happy".into(),
                    slices: vec![pb::SliceRef {
                        id: Some(slice_id.clone()),
                    }],
                    ..Default::default()
                })),
            },
            etag: String::new(),
        };
        let slice = stored_command_slice("orders", "place-slice", None);
        let index = ReverseIndex::build(&[board, slice]).unwrap();
        let incoming = index.incoming(pb::EntityKind::CommandSlice, &slice_id);
        assert!(
            !incoming.is_empty(),
            "ReverseIndex must surface Storyboard→CommandSlice via untyped slice ref; got {incoming:?}"
        );
    }

    #[test]
    fn unbridged_report_keeps_a_deleted_slice_resolvable() {
        let slice_id = id("orders", "place-slice");
        let board = StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Storyboard(pb::Storyboard {
                    id: Some(id("orders", "happy-path")),
                    title: "happy".into(),
                    slices: vec![pb::SliceRef {
                        id: Some(slice_id.clone()),
                    }],
                    ..Default::default()
                })),
            },
            etag: String::new(),
        };
        let retired = pb::EntityRef {
            kind: pb::EntityKind::CommandSlice as i32,
            id: Some(slice_id),
        };
        let report = unbridged_removals(std::slice::from_ref(&board), &[retired]).unwrap();
        assert!(!report.incomplete);
        assert_eq!(report.removals.len(), 1);
    }

    fn stored_ui(ns: &str, slug: &str, screen: Option<(&str, &str)>) -> StoredEntity {
        let mut ui = pb::Ui {
            id: Some(id(ns, slug)),
            title: slug.into(),
            ..Default::default()
        };
        if let Some((sns, sslug)) = screen {
            ui.slot = Some(pb::ScreenSlotRef {
                screen: Some(pb::ScreenRef {
                    id: Some(id(sns, sslug)),
                }),
                slot: "main".into(),
            });
        }
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Ui(ui)),
            },
            etag: String::new(),
        }
    }

    fn stored_screen(ns: &str, slug: &str) -> StoredEntity {
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Screen(pb::Screen {
                    id: Some(id(ns, slug)),
                    title: slug.into(),
                    ..Default::default()
                })),
            },
            etag: String::new(),
        }
    }

    fn stored_term(
        ns: &str,
        slug: &str,
        embodied: Option<(pb::EntityKind, &str, &str)>,
    ) -> StoredEntity {
        let mut term = pb::Term {
            id: Some(id(ns, slug)),
            title: slug.into(),
            ..Default::default()
        };
        if let Some((k, ens, eslug)) = embodied {
            term.embodied_by = vec![pb::EntityRef {
                kind: k as i32,
                id: Some(id(ens, eslug)),
            }];
        }
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Term(term)),
            },
            etag: String::new(),
        }
    }

    fn stored_ambiguity(ns: &str, slug: &str, terms: &[(&str, &str)]) -> StoredEntity {
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Ambiguity(pb::Ambiguity {
                    id: Some(id(ns, slug)),
                    terms: terms
                        .iter()
                        .map(|(tns, tslug)| pb::TermRef {
                            id: Some(id(tns, tslug)),
                        })
                        .collect(),
                    ..Default::default()
                })),
            },
            etag: String::new(),
        }
    }

    #[test]
    fn reverse_index_includes_ui_slot_screen() {
        let screen_id = id("app", "checkout");
        let ui = stored_ui("checkout", "order-panel", Some(("app", "checkout")));
        let screen = stored_screen("app", "checkout");
        let index = ReverseIndex::build(&[ui, screen]).unwrap();
        let incoming = index.incoming(pb::EntityKind::Screen, &screen_id);
        assert!(
            !incoming.is_empty(),
            "ReverseIndex must surface Ui→Screen via slot.screen; got {incoming:?}"
        );
    }

    #[test]
    fn impact_from_screen_reaches_ui_contributor() {
        let all = vec![
            stored_ui("checkout", "order-panel", Some(("app", "checkout"))),
            stored_screen("app", "checkout"),
        ];
        let nodes = impact(
            &all,
            pb::EntityKind::Screen,
            &id("app", "checkout"),
            2,
            true,
            false,
        )
        .unwrap()
        .nodes;
        let has_ui = nodes.iter().any(|n| {
            n.entity
                .as_ref()
                .is_some_and(|e| e.kind == pb::EntityKind::Ui as i32)
        });
        assert!(
            has_ui,
            "impact from Screen must reach contributing Ui; got {nodes:?}"
        );
    }

    #[test]
    fn closure_from_ui_includes_screen() {
        let all = vec![
            stored_ui("checkout", "order-panel", Some(("app", "checkout"))),
            stored_screen("app", "checkout"),
        ];
        let root = pb::EntityRef {
            kind: pb::EntityKind::Ui as i32,
            id: Some(id("checkout", "order-panel")),
        };
        let c = closure(&all, &[root], 100, &ServerMetrics::default()).unwrap();
        let has_screen = c
            .entities
            .values()
            .any(|e| matches!(e.kind.as_ref(), Some(pb::entity::Kind::Screen(_))));
        assert!(
            has_screen,
            "closure from Ui must include slot Screen; keys={:?}",
            c.entities.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn reverse_index_includes_ambiguity_terms() {
        let term_id = id("checkout", "review");
        let amb = stored_ambiguity(
            "marketplace",
            "review-collision",
            &[("checkout", "review"), ("payments", "review")],
        );
        let t1 = stored_term("checkout", "review", None);
        let t2 = stored_term("payments", "review", None);
        let index = ReverseIndex::build(&[amb, t1, t2]).unwrap();
        let incoming = index.incoming(pb::EntityKind::Term, &term_id);
        assert!(
            !incoming.is_empty(),
            "ReverseIndex must surface Ambiguity→Term; got {incoming:?}"
        );
    }

    #[test]
    fn impact_from_term_reaches_ambiguity() {
        let all = vec![
            stored_ambiguity(
                "marketplace",
                "review-collision",
                &[("checkout", "review"), ("payments", "review")],
            ),
            stored_term("checkout", "review", None),
            stored_term("payments", "review", None),
        ];
        let nodes = impact(
            &all,
            pb::EntityKind::Term,
            &id("checkout", "review"),
            2,
            true,
            false,
        )
        .unwrap()
        .nodes;
        let has_amb = nodes.iter().any(|n| {
            n.entity
                .as_ref()
                .is_some_and(|e| e.kind == pb::EntityKind::Ambiguity as i32)
        });
        assert!(
            has_amb,
            "impact from Term must reach Ambiguity; got {nodes:?}"
        );
    }

    #[test]
    fn closure_from_ambiguity_includes_terms() {
        let all = vec![
            stored_ambiguity(
                "marketplace",
                "review-collision",
                &[("checkout", "review"), ("payments", "review")],
            ),
            stored_term("checkout", "review", None),
            stored_term("payments", "review", None),
        ];
        let root = pb::EntityRef {
            kind: pb::EntityKind::Ambiguity as i32,
            id: Some(id("marketplace", "review-collision")),
        };
        let c = closure(&all, &[root], 100, &ServerMetrics::default()).unwrap();
        assert_eq!(
            c.entities.len(),
            3,
            "Ambiguity closure must include both Terms; keys={:?}",
            c.entities.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn reverse_index_includes_term_embodied_by() {
        let event_id = id("checkout", "placed");
        let term = stored_term(
            "checkout",
            "order",
            Some((pb::EntityKind::Event, "checkout", "placed")),
        );
        let event = stored_event("checkout", "placed");
        let index = ReverseIndex::build(&[term, event]).unwrap();
        let incoming = index.incoming(pb::EntityKind::Event, &event_id);
        assert!(
            incoming.iter().any(|r| r
                .from
                .as_ref()
                .is_some_and(|f| f.kind == pb::EntityKind::Term as i32)),
            "ReverseIndex must surface Term→Event via embodied_by; got {incoming:?}"
        );
    }

    #[test]
    fn impact_reaches_shared_emitter_sibling() {
        // Two command slices emit the same event. Impact from one slice with
        // follow_incoming must reach the sibling emitter through the shared event.
        let all = vec![
            stored_command_slice("orders", "place-slice", Some(("orders", "placed"))),
            stored_command_slice("orders", "admin-place-slice", Some(("orders", "placed"))),
            stored_event("orders", "placed"),
        ];
        let nodes = impact(
            &all,
            pb::EntityKind::CommandSlice,
            &id("orders", "place-slice"),
            3,
            true,
            false,
        )
        .unwrap()
        .nodes;
        let has_sibling = nodes.iter().any(|n| {
            n.entity
                .as_ref()
                .and_then(|e| e.id.as_ref())
                .is_some_and(|i| i.slug == "admin-place-slice")
        });
        assert!(
            has_sibling,
            "impact must reach shared-emitter sibling via Event; got {:?}",
            nodes
                .iter()
                .filter_map(|n| n
                    .entity
                    .as_ref()
                    .and_then(|e| e.id.as_ref())
                    .map(|i| i.slug.as_str()))
                .collect::<Vec<_>>()
        );
    }
}

#[cfg(test)]
mod board_closure_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use trogon_atlas_store::store::StoredEntity;

    use super::*;

    fn id(ns: &str, slug: &str) -> pb::Id {
        pb::Id {
            namespace: ns.into(),
            slug: slug.into(),
            version: 1,
        }
    }

    fn stored(kind: pb::entity::Kind) -> StoredEntity {
        StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(kind),
            },
            etag: String::new(),
        }
    }

    fn event(
        ns: &str,
        slug: &str,
        swimlane: Option<pb::Id>,
        schema: Option<prost_types::Any>,
    ) -> StoredEntity {
        stored(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug)),
            title: slug.into(),
            swimlane: swimlane.map(|id| pb::SwimlaneRef { id: Some(id) }),
            schema,
            ..Default::default()
        }))
    }

    fn slice_emitting(ns: &str, slug: &str, events: &[pb::Id]) -> StoredEntity {
        stored(pb::entity::Kind::CommandSlice(pb::CommandSlice {
            id: Some(id(ns, slug)),
            title: slug.into(),
            emitted_events: events
                .iter()
                .map(|e| pb::EventEdge {
                    event: Some(pb::EventRef {
                        id: Some(e.clone()),
                    }),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))
    }

    fn slugs(entities: &[pb::Entity]) -> Vec<String> {
        let mut out: Vec<String> = entities
            .iter()
            .filter_map(|e| ref_entity_id(e).map(|i| format!("{}/{}", i.namespace, i.slug)))
            .collect();
        out.sort();
        out
    }

    fn walk(all: &[StoredEntity], root: &StoredEntity, max: usize) -> BoardClosure {
        let Ok(types) = TranscodePool::builtin() else {
            panic!("built-in descriptors must be available");
        };
        board_closure(all, &root.entity, max, &ServerMetrics::default(), &types).unwrap()
    }

    #[test]
    fn foreign_entities_are_carried_once_and_not_walked() {
        let root = slice_emitting(
            "shop",
            "place-order",
            &[id("shop", "order.placed"), id("pay", "payment.captured")],
        );
        let all = vec![
            root.clone(),
            event("shop", "order.placed", None, None),
            stored(pb::entity::Kind::Event(pb::Event {
                id: Some(id("pay", "payment.captured")),
                swimlane: Some(pb::SwimlaneRef {
                    id: Some(id("pay", "payments")),
                }),
                metadata: vec![prost_types::Any {
                    type_url: "type.googleapis.com/acme.pay.v1.Note".into(),
                    value: Vec::new(),
                }],
                ..Default::default()
            })),
            stored(pb::entity::Kind::Swimlane(pb::Swimlane {
                id: Some(id("pay", "payments")),
                ..Default::default()
            })),
            stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                id: Some(id("pay", "acme.pay")),
                ..Default::default()
            })),
        ];
        let board = walk(&all, &root, 100);
        assert_eq!(slugs(&board.own), ["shop/order.placed", "shop/place-order"]);
        assert_eq!(slugs(&board.external), ["pay/payment.captured"]);
        assert!(!board.truncated);
        assert_eq!(board.missing, Vec::<pb::EntityKey>::new());
    }

    #[test]
    fn untyped_slice_refs_the_snapshot_cannot_resolve_are_listed_under_every_slice_kind() {
        let missing_slice = id("shop", "gone");
        let root = stored(pb::entity::Kind::Storyboard(pb::Storyboard {
            id: Some(id("shop", "happy-path")),
            title: "happy".into(),
            slices: vec![pb::SliceRef {
                id: Some(missing_slice.clone()),
            }],
            ..Default::default()
        }));
        let board = walk(std::slice::from_ref(&root), &root, 100);
        let missing: HashSet<pb::EntityKey> = board.missing.iter().cloned().collect();
        assert_eq!(
            missing,
            SLICE_KINDS
                .iter()
                .map(|&kind| pb::EntityKey::new(kind, &missing_slice))
                .collect()
        );
    }

    #[test]
    fn references_the_snapshot_cannot_resolve_are_listed_once() {
        let root = slice_emitting(
            "shop",
            "place-order",
            &[
                id("shop", "order.placed"),
                id("pay", "payment.captured"),
                id("shop", "order.placed"),
            ],
        );
        let board = walk(std::slice::from_ref(&root), &root, 100);
        let missing: HashSet<pb::EntityKey> = board.missing.iter().cloned().collect();
        assert_eq!(board.missing.len(), missing.len());
        assert_eq!(
            missing,
            HashSet::from([
                pb::EntityKey::new(pb::EntityKind::Event, &id("shop", "order.placed")),
                pb::EntityKey::new(pb::EntityKind::Event, &id("pay", "payment.captured")),
            ])
        );
    }

    #[test]
    fn declared_schema_and_owning_type_library_come_along() {
        let schema = trogon_atlas_core::schema::pack_schema(&pb::Schema {
            id: Some(id("shop", "order-fields")),
            ..Default::default()
        });
        let tenant = prost_types::Any {
            type_url: "type.googleapis.com/acme.shop.v1.RefundIssued".into(),
            value: Vec::new(),
        };
        let root = slice_emitting(
            "shop",
            "place-order",
            &[id("shop", "order.placed"), id("shop", "refund.issued")],
        );
        let all = vec![
            root.clone(),
            event("shop", "order.placed", None, Some(schema)),
            event("shop", "refund.issued", None, Some(tenant)),
            stored(pb::entity::Kind::Schema(pb::Schema {
                id: Some(id("shop", "order-fields")),
                ..Default::default()
            })),
            stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                id: Some(id("shop", "acme.shop")),
                ..Default::default()
            })),
        ];
        let board = walk(&all, &root, 100);
        assert_eq!(
            slugs(&board.own),
            [
                "shop/acme.shop",
                "shop/order-fields",
                "shop/order.placed",
                "shop/place-order",
                "shop/refund.issued",
            ]
        );
    }

    #[test]
    fn metadata_bring_the_live_type_library_in_the_entity_namespace() {
        let tenant = prost_types::Any {
            type_url: "type.googleapis.com/acme.notes.v1.Note".into(),
            value: Vec::new(),
        };
        let root = stored(pb::entity::Kind::Event(pb::Event {
            id: Some(id("shop", "order.placed")),
            metadata: vec![tenant.clone(), tenant],
            ..Default::default()
        }));
        let old_library = stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
            id: Some(id("shop", "acme.notes")),
            ..Default::default()
        }));
        let mut live_id = id("shop", "acme.notes");
        live_id.version = 2;
        let live_library = stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
            id: Some(live_id.clone()),
            dependencies: vec![pb::TypeLibraryRef {
                id: Some(id("shop", "acme.shared")),
            }],
            ..Default::default()
        }));
        let foreign_library = stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
            id: Some(id("pay", "acme.notes")),
            ..Default::default()
        }));
        let mut shared_new_id = id("shop", "acme.shared");
        shared_new_id.version = 2;
        let all = vec![
            root.clone(),
            old_library,
            live_library,
            foreign_library,
            stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                id: Some(id("shop", "acme.shared")),
                ..Default::default()
            })),
            stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                id: Some(shared_new_id.clone()),
                ..Default::default()
            })),
        ];
        let board = walk(&all, &root, 100);
        assert_eq!(
            slugs(&board.own),
            ["shop/acme.notes", "shop/acme.shared", "shop/order.placed"]
        );
        assert!(board
            .own
            .iter()
            .any(|entity| ref_entity_id(entity) == Some(&live_id)));
        assert!(board
            .own
            .iter()
            .all(|entity| ref_entity_id(entity) != Some(&shared_new_id)));
        assert_eq!(board.external, Vec::<pb::Entity>::new());
        assert!(!board.truncated);
    }

    #[test]
    fn nested_scenario_and_edge_payloads_bring_their_type_libraries() {
        let tenant = |name: &str| prost_types::Any {
            type_url: format!("type.googleapis.com/{name}.v1.Note"),
            value: Vec::new(),
        };
        let root = stored(pb::entity::Kind::CommandSlice(pb::CommandSlice {
            id: Some(id("shop", "place-order")),
            metadata: vec![tenant("acme.board")],
            scenarios: vec![pb::CommandScenario {
                metadata: vec![tenant("acme.scenario")],
                when: Some(pb::CommandExample {
                    payload: Some(tenant("acme.payload")),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            emitted_events: vec![pb::EventEdge {
                metadata: vec![tenant("acme.edge")],
                ..Default::default()
            }],
            ..Default::default()
        }));
        let mut all = vec![root.clone()];
        all.extend(
            ["acme.board", "acme.scenario", "acme.payload", "acme.edge"]
                .into_iter()
                .map(|slug| {
                    stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                        id: Some(id("shop", slug)),
                        ..Default::default()
                    }))
                }),
        );
        let board = walk(&all, &root, 100);
        assert_eq!(
            slugs(&board.own),
            [
                "shop/acme.board",
                "shop/acme.edge",
                "shop/acme.payload",
                "shop/acme.scenario",
                "shop/place-order",
            ]
        );
        assert_eq!(board.external, Vec::<pb::Entity>::new());
        assert!(!board.truncated);
    }

    #[test]
    fn builtin_schema_any_bring_nested_metadata_type_libraries() {
        let schema = trogon_atlas_core::schema::pack_schema(&pb::Schema {
            fields: vec![pb::FieldSpec {
                name: "order_id".into(),
                metadata: vec![prost_types::Any {
                    type_url: "type.googleapis.com/acme.fields.v1.Note".into(),
                    value: Vec::new(),
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
        let root = event("shop", "order.placed", None, Some(schema));
        let all = vec![
            root.clone(),
            stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                id: Some(id("shop", "acme.fields")),
                ..Default::default()
            })),
        ];
        let board = walk(&all, &root, 100);
        assert_eq!(slugs(&board.own), ["shop/acme.fields", "shop/order.placed"]);
        assert_eq!(board.external, Vec::<pb::Entity>::new());
    }

    #[test]
    fn metadata_library_selection_at_the_cap_is_stable() {
        for order in [
            ["acme.a", "acme.z", "acme.a"],
            ["acme.z", "acme.a", "acme.z"],
        ] {
            let root = stored(pb::entity::Kind::Event(pb::Event {
                id: Some(id("shop", "order.placed")),
                metadata: order
                    .into_iter()
                    .map(|prefix| prost_types::Any {
                        type_url: format!("type.googleapis.com/{prefix}.Note"),
                        value: Vec::new(),
                    })
                    .collect(),
                ..Default::default()
            }));
            let all = vec![
                root.clone(),
                stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                    id: Some(id("shop", "acme.a")),
                    ..Default::default()
                })),
                stored(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                    id: Some(id("shop", "acme.z")),
                    ..Default::default()
                })),
            ];
            let board = walk(&all, &root, 2);
            assert_eq!(slugs(&board.own), ["shop/acme.a", "shop/order.placed"]);
            assert!(board.truncated);
        }
    }

    #[test]
    fn stops_at_the_cap_and_says_so() {
        let root = slice_emitting("shop", "place-order", &[id("shop", "a"), id("shop", "b")]);
        let all = vec![
            root.clone(),
            event("shop", "a", None, None),
            event("shop", "b", None, None),
        ];
        let board = walk(&all, &root, 2);
        assert_eq!(board.own.len(), 2);
        assert!(board.truncated);
    }

    #[test]
    fn capped_walk_keeps_externals_from_retained_entities_only() {
        let root = slice_emitting(
            "shop",
            "place-order",
            &[
                id("shop", "a"),
                id("shop", "b"),
                id("pay", "payment.captured"),
                id("pay", "payment.captured"),
            ],
        );
        let all = vec![
            root.clone(),
            event("shop", "a", Some(id("pay", "payments")), None),
            event("shop", "b", Some(id("pay", "omitted")), None),
            event("pay", "payment.captured", Some(id("pay", "internal")), None),
            stored(pb::entity::Kind::Swimlane(pb::Swimlane {
                id: Some(id("pay", "payments")),
                ..Default::default()
            })),
            stored(pb::entity::Kind::Swimlane(pb::Swimlane {
                id: Some(id("pay", "omitted")),
                ..Default::default()
            })),
            stored(pb::entity::Kind::Swimlane(pb::Swimlane {
                id: Some(id("pay", "internal")),
                ..Default::default()
            })),
        ];

        let board = walk(&all, &root, 2);
        assert_eq!(slugs(&board.own), ["shop/a", "shop/place-order"]);
        assert_eq!(
            slugs(&board.external),
            ["pay/payment.captured", "pay/payments"]
        );
        assert!(board.truncated);

        let root_only = walk(&all, &root, 1);
        assert_eq!(slugs(&root_only.own), ["shop/place-order"]);
        assert_eq!(slugs(&root_only.external), ["pay/payment.captured"]);
        assert!(root_only.truncated);
    }

    #[test]
    fn reaching_cap_without_omitting_own_entities_is_not_truncated() {
        let root = slice_emitting(
            "shop",
            "place-order",
            &[
                id("shop", "a"),
                id("shop", "a"),
                id("pay", "payment.captured"),
            ],
        );
        let all = vec![
            root.clone(),
            event("shop", "a", None, None),
            event("pay", "payment.captured", None, None),
        ];
        let board = walk(&all, &root, 2);
        assert_eq!(slugs(&board.own), ["shop/a", "shop/place-order"]);
        assert_eq!(slugs(&board.external), ["pay/payment.captured"]);
        assert!(!board.truncated);
    }
}
