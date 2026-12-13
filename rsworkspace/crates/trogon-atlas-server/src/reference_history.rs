//! Usage timeline over the ref graph: when a referrer's outbound refs
//! gained or lost one target.
//!
//! `GetEntityHistory` pages one entity's content. This walk answers the
//! other half: since when anything in scope has pointed at that entity.
//! Nothing stores the timeline. Each call pages the baseline changeset log
//! newest first, reads the revision row of every in-scope content op, and
//! diffs the outbound ref sets of the before and after images.
//!
//! The enumerator is [`trogon_atlas_core::refs::outbound_refs`], which is
//! the public ref graph and already runs `collect_field_refs` for every
//! field-typed pointer. A later read-optimised projection can replace the
//! live walk; the KV log stays the record.

use std::collections::BTreeSet;

use tonic::{Request, Response, Status};
use trogon_atlas_core::refs::{outbound_refs, OutboundRef};
use trogon_atlas_proto as pb;
use trogon_atlas_store::{
    store::{ChangesetOp, ChangesetPage, ChangesetScope},
    StoredEntity,
};

use super::{
    as_of, clamp_page_size, kind_from_i32, require_id, store_err, EventModelServiceImpl, Lens,
    CHANGESETS_DEFAULT_PAGE_SIZE, CHANGESETS_MAX_PAGE_SIZE,
};
use crate::graph::SLICE_KINDS;

/// Resume cursor encoded in `page_token`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cursor {
    pub changeset_id: String,
    /// `true` when the previous page ended mid-changeset and `skip` events
    /// of this changeset were already returned.
    pub resume: bool,
    pub skip: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EventKind {
    Added,
    Removed,
}

/// One derived usage event, before it is turned into the wire message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UsageEvent {
    kind: EventKind,
    referrer: pb::EntityRef,
    field_path: String,
}

/// Whether `outbound` names `target`.
///
/// Typed refs match kind and id. An intentionally untyped slice ref matches
/// a slice-kind target with the same id: the historical snapshot is not
/// reconstructed at each changeset, so the walk cannot probe which slice
/// kind the id named then.
#[must_use]
pub(super) fn hits_target(
    outbound: &OutboundRef,
    target_kind: pb::EntityKind,
    target_id: &pb::Id,
) -> bool {
    if outbound.to_id.namespace != target_id.namespace
        || outbound.to_id.slug != target_id.slug
        || outbound.to_id.version != target_id.version
    {
        return false;
    }
    match outbound.to_kind {
        Some(kind) => kind == target_kind,
        None => SLICE_KINDS.contains(&target_kind),
    }
}

fn paths_hitting(
    entity: Option<&pb::Entity>,
    target_kind: pb::EntityKind,
    target_id: &pb::Id,
) -> Result<BTreeSet<String>, Status> {
    let Some(entity) = entity else {
        return Ok(BTreeSet::new());
    };
    let refs = outbound_refs(entity).map_err(|err| {
        Status::failed_precondition(format!("stored entity references could not be read: {err}"))
    })?;
    Ok(refs
        .into_iter()
        .filter(|outbound| hits_target(outbound, target_kind, target_id))
        .map(|outbound| outbound.from_field)
        .collect())
}

/// Diff the before and after images of one revision into usage events.
pub(super) fn events_for_revision(
    referrer: &pb::EntityRef,
    before: Option<&pb::Entity>,
    after: Option<&pb::Entity>,
    target_kind: pb::EntityKind,
    target_id: &pb::Id,
) -> Result<Vec<UsageEvent>, Status> {
    let before_paths = paths_hitting(before, target_kind, target_id)?;
    let after_paths = paths_hitting(after, target_kind, target_id)?;
    let mut events = Vec::new();
    for path in after_paths.difference(&before_paths) {
        events.push(UsageEvent {
            kind: EventKind::Added,
            referrer: referrer.clone(),
            field_path: path.clone(),
        });
    }
    for path in before_paths.difference(&after_paths) {
        events.push(UsageEvent {
            kind: EventKind::Removed,
            referrer: referrer.clone(),
            field_path: path.clone(),
        });
    }
    events.sort_by(|a, b| {
        referrer_key(&a.referrer)
            .cmp(&referrer_key(&b.referrer))
            .then_with(|| a.field_path.cmp(&b.field_path))
            .then_with(|| a.kind.cmp(&b.kind))
    });
    Ok(events)
}

fn referrer_key(referrer: &pb::EntityRef) -> (i32, &str, &str, u64) {
    let id = referrer.id.as_ref();
    (
        referrer.kind,
        id.map_or("", |id| id.namespace.as_str()),
        id.map_or("", |id| id.slug.as_str()),
        id.map_or(0, |id| id.version),
    )
}

fn to_proto(
    event: UsageEvent,
    changeset_id: &str,
    at: &str,
    author: &str,
) -> pb::ReferenceChangeEvent {
    let kind = match event.kind {
        EventKind::Added => pb::reference_change_event::Kind::ReferenceAdded,
        EventKind::Removed => pb::reference_change_event::Kind::ReferenceRemoved,
    };
    pb::ReferenceChangeEvent {
        kind: kind as i32,
        referrer: Some(event.referrer),
        field_path: event.field_path,
        changeset_id: changeset_id.to_owned(),
        at: at.to_owned(),
        author: author.to_owned(),
    }
}

/// Changeset ids are lowercase hyphenated UUIDs, the same shape the store
/// accepts as a page cursor.
#[must_use]
pub(super) fn well_formed_changeset_id(id: &str) -> bool {
    id.len() == 36
        && id.as_bytes().iter().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => *b == b'-',
            _ => b.is_ascii_digit() || matches!(b, b'a'..=b'f'),
        })
}

pub(super) fn parse_page_token(token: &str) -> Result<Option<Cursor>, Status> {
    if token.is_empty() {
        return Ok(None);
    }
    let (id, skip) = match token.split_once(':') {
        Some((id, skip)) => {
            let skip = skip.parse::<usize>().map_err(|_| {
                Status::invalid_argument("page_token event index is not a non-negative integer")
            })?;
            if skip == 0 {
                return Err(Status::invalid_argument(
                    "page_token event index must be greater than zero",
                ));
            }
            (id, Some(skip))
        }
        None => (token, None),
    };
    if !well_formed_changeset_id(id) {
        return Err(Status::invalid_argument(
            "page_token is not a lowercase hyphenated changeset id",
        ));
    }
    Ok(Some(Cursor {
        changeset_id: id.to_owned(),
        resume: skip.is_some(),
        skip: skip.unwrap_or(0),
    }))
}

fn exclusive_token(changeset_id: &str) -> String {
    changeset_id.to_owned()
}

fn resume_token(changeset_id: &str, skip: usize) -> String {
    format!("{changeset_id}:{skip}")
}

/// Namespaces a project currently claims, matching `ValidateProject`.
#[must_use]
pub(super) fn project_namespaces(all: &[StoredEntity], project: &pb::Id) -> BTreeSet<String> {
    let domains: std::collections::HashSet<(String, String)> = all
        .iter()
        .filter_map(|stored| match stored.entity.kind.as_ref()? {
            pb::entity::Kind::Domain(domain) => {
                let domain_id = domain.id.as_ref()?;
                let claimed = domain.project.as_ref()?.id.as_ref()?;
                (claimed.namespace == project.namespace && claimed.slug == project.slug)
                    .then(|| (domain_id.namespace.clone(), domain_id.slug.clone()))
            }
            _ => None,
        })
        .collect();
    super::strategic_scope_namespaces(all, &domains)
}

fn op_in_scope(op: &ChangesetOp, lens: &Lens, namespaces: &BTreeSet<String>) -> bool {
    if !op.kind.is_content() {
        return false;
    }
    let Some(id) = op.entity_ref.id.as_ref() else {
        return lens.is_unrestricted();
    };
    namespaces.contains(&id.namespace) && lens.admits(&id.namespace)
}

fn skip_until_cursor(record_id: &str, cursor: &Cursor) -> bool {
    if record_id > cursor.changeset_id.as_str() {
        return true;
    }
    !cursor.resume && record_id == cursor.changeset_id
}

pub(super) async fn get_reference_history(
    svc: &EventModelServiceImpl,
    req: Request<pb::GetReferenceHistoryRequest>,
) -> Result<Response<pb::GetReferenceHistoryResponse>, Status> {
    let vis = EventModelServiceImpl::visibility_of(&req);
    let branch = EventModelServiceImpl::branch_from_metadata(&req)?;
    if branch.is_some() {
        return Err(Status::invalid_argument(
            "reference history covers baseline history only; send it without a branch header",
        ));
    }
    let req = req.into_inner();
    let target = req
        .target
        .as_ref()
        .ok_or_else(|| Status::invalid_argument("target is required"))?;
    let target_kind = kind_from_i32(target.kind, "target.kind")?;
    let target_id = require_id(target.id.as_ref(), "target")?.clone();
    svc.require_visible(&vis, &target_id.namespace).await?;

    let scope = req
        .scope
        .ok_or_else(|| Status::invalid_argument("scope is required (project_id or namespace)"))?;
    let namespaces = match scope {
        pb::get_reference_history_request::Scope::Namespace(namespace) => {
            if namespace.is_empty() {
                return Err(Status::invalid_argument("namespace must not be empty"));
            }
            svc.require_visible(&vis, &namespace).await?;
            BTreeSet::from([namespace])
        }
        pb::get_reference_history_request::Scope::ProjectId(project) => {
            require_id(Some(&project), "project_id")?;
            svc.require_visible(&vis, &project.namespace).await?;
            let (all, truncated) = svc.snapshot_with_truncation(None, &vis).await?;
            if truncated {
                return Err(Status::failed_precondition(
                    "project scope needs the full visible snapshot; the snapshot was truncated",
                ));
            }
            project_namespaces(&all, &project)
        }
    };

    let limit = clamp_page_size(
        req.page_size,
        CHANGESETS_DEFAULT_PAGE_SIZE,
        CHANGESETS_MAX_PAGE_SIZE,
    );
    let cursor = parse_page_token(&req.page_token)?;
    let lens = svc.lens(&vis).await?;
    let page_limit = usize::try_from(CHANGESETS_MAX_PAGE_SIZE).unwrap_or(500);

    let mut events = Vec::new();
    let mut examined = 0usize;
    let mut last_examined = String::new();
    let mut log_cursor: Option<String> = None;
    let mut next_page_token = String::new();

    'pages: loop {
        let page = svc
            .store
            .list_changesets(ChangesetPage {
                before: log_cursor.as_deref(),
                limit: page_limit,
                scope: ChangesetScope::Baseline,
                namespace: None,
            })
            .await
            .map_err(store_err)?;
        let exhausted = page.len() < page_limit;
        log_cursor = page.last().map(|record| record.id.clone());

        for record in page {
            if cursor
                .as_ref()
                .is_some_and(|cursor| skip_until_cursor(&record.id, cursor))
            {
                continue;
            }
            let ops: Vec<&ChangesetOp> = record
                .ops
                .iter()
                .filter(|op| op_in_scope(op, &lens, &namespaces))
                .collect();
            if ops.is_empty() {
                continue;
            }
            if examined >= as_of::MAX_REWIND_CHANGESETS {
                // Another in-scope changeset remains after the 1,000-row
                // window. Stop here so the next call continues from the
                // last examined id. Do not emit a token merely because
                // this call happened to inspect exactly 1,000 rows.
                next_page_token = exclusive_token(&last_examined);
                break 'pages;
            }
            examined += 1;
            last_examined = record.id.clone();

            let mut local = Vec::new();
            let mut seen = BTreeSet::new();
            for op in ops {
                let kind = kind_from_i32(op.entity_ref.kind, "changeset op kind")?;
                let id = require_id(op.entity_ref.id.as_ref(), "changeset op")?;
                let key = (
                    kind as i32,
                    id.namespace.clone(),
                    id.slug.clone(),
                    id.version,
                );
                if !seen.insert(key) {
                    continue;
                }
                let revision = svc
                    .store
                    .get_entity_revision(kind, id, &record.id, None)
                    .await
                    .map_err(|err| match err {
                        trogon_atlas_store::error::StoreError::NotFound => {
                            Status::failed_precondition(format!(
                                "changeset {} recorded no revision for {}/{}: it predates \
                                 revision recording or was written without changeset \
                                 attribution, so reference history cannot tell whether \
                                 the ref set changed",
                                record.id, id.namespace, id.slug
                            ))
                        }
                        other => store_err(other),
                    })?;
                let referrer = pb::EntityRef {
                    kind: kind as i32,
                    id: Some(id.clone()),
                };
                local.extend(events_for_revision(
                    &referrer,
                    revision.before.as_ref(),
                    revision.after.as_ref(),
                    target_kind,
                    &target_id,
                )?);
            }
            local.sort_by(|a, b| {
                referrer_key(&a.referrer)
                    .cmp(&referrer_key(&b.referrer))
                    .then_with(|| a.field_path.cmp(&b.field_path))
                    .then_with(|| a.kind.cmp(&b.kind))
            });

            let skip = cursor
                .as_ref()
                .filter(|cursor| cursor.resume && cursor.changeset_id == record.id)
                .map_or(0, |cursor| cursor.skip);
            for (index, event) in local.into_iter().enumerate() {
                if index < skip {
                    continue;
                }
                events.push(to_proto(event, &record.id, &record.at, &record.author));
                if events.len() == limit {
                    next_page_token = resume_token(&record.id, index + 1);
                    break 'pages;
                }
            }
        }

        if exhausted || log_cursor.is_none() {
            break;
        }
    }

    Ok(Response::new(pb::GetReferenceHistoryResponse {
        events,
        next_page_token,
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use trogon_atlas_proto::field_type;

    use super::*;

    fn id(slug: &str) -> pb::Id {
        pb::Id {
            namespace: "shop".into(),
            slug: slug.into(),
            version: 1,
        }
    }

    fn schema_ref_field(name: &str, target: pb::Id) -> pb::FieldSpec {
        pb::FieldSpec {
            name: name.into(),
            r#type: Some(pb::FieldType {
                kind: Some(field_type::Kind::Ref(field_type::RefType {
                    r#ref: Some(pb::TypeRef {
                        r#ref: Some(pb::type_ref::Ref::Schema(pb::SchemaRef {
                            id: Some(target),
                        })),
                    }),
                })),
            }),
            ..Default::default()
        }
    }

    fn schema(slug: &str, fields: Vec<pb::FieldSpec>) -> pb::Entity {
        pb::Entity {
            kind: Some(pb::entity::Kind::Schema(pb::Schema {
                id: Some(id(slug)),
                title: slug.into(),
                fields,
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    fn referrer() -> pb::EntityRef {
        pb::EntityRef {
            kind: pb::EntityKind::Schema as i32,
            id: Some(id("order")),
        }
    }

    #[test]
    fn gaining_a_field_ref_is_an_added_event() {
        let before = schema("order", vec![]);
        let after = schema("order", vec![schema_ref_field("product", id("product"))]);
        let events = events_for_revision(
            &referrer(),
            Some(&before),
            Some(&after),
            pb::EntityKind::Schema,
            &id("product"),
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, EventKind::Added);
        assert_eq!(events[0].field_path, "fields[0].ref");
    }

    #[test]
    fn losing_a_field_ref_is_a_removed_event() {
        let before = schema("order", vec![schema_ref_field("product", id("product"))]);
        let after = schema("order", vec![]);
        let events = events_for_revision(
            &referrer(),
            Some(&before),
            Some(&after),
            pb::EntityKind::Schema,
            &id("product"),
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, EventKind::Removed);
        assert_eq!(events[0].field_path, "fields[0].ref");
    }

    #[test]
    fn an_unchanged_ref_emits_nothing() {
        let entity = schema("order", vec![schema_ref_field("product", id("product"))]);
        let events = events_for_revision(
            &referrer(),
            Some(&entity),
            Some(&entity),
            pb::EntityKind::Schema,
            &id("product"),
        )
        .unwrap();
        assert_eq!(events, Vec::<UsageEvent>::new());
    }

    #[test]
    fn creating_a_referrer_adds_its_refs_and_deleting_it_removes_them() {
        let entity = schema("order", vec![schema_ref_field("product", id("product"))]);
        let added = events_for_revision(
            &referrer(),
            None,
            Some(&entity),
            pb::EntityKind::Schema,
            &id("product"),
        )
        .unwrap();
        assert_eq!(added[0].kind, EventKind::Added);
        let removed = events_for_revision(
            &referrer(),
            Some(&entity),
            None,
            pb::EntityKind::Schema,
            &id("product"),
        )
        .unwrap();
        assert_eq!(removed[0].kind, EventKind::Removed);
    }

    #[test]
    fn page_token_accepts_a_changeset_id_and_a_resume_index() {
        let id = "0193a0c0-7c3a-7b2e-8f11-2a4c6d8e0f12";
        assert_eq!(parse_page_token("").unwrap(), None);
        let exclusive = parse_page_token(id).unwrap().unwrap();
        assert!(!exclusive.resume);
        let resume = parse_page_token(&format!("{id}:2")).unwrap().unwrap();
        assert!(resume.resume);
        assert_eq!(resume.skip, 2);
        assert!(parse_page_token("not-an-id").is_err());
        assert!(parse_page_token(&format!("{id}:0")).is_err());
    }
}
