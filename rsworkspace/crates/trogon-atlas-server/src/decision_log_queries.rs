//! Decision log queries. A log is derived on every read from the current
//! versions of Decision families that carry a record profile, so nothing here
//! is stored and nothing can drift from the Decisions themselves.

use std::collections::BTreeMap;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use prost::Message as _;
use sha2::{Digest, Sha256};
use tonic::{Code, Request, Response, Status};
use trogon_atlas_core::{
    agent_metadata::LIFECYCLE,
    authored_date::AuthoredDate,
    decision_history::{applied_on, AdoptedRevision, Applied, End},
    natural_order, schema, NamespaceSelection,
};
use trogon_atlas_proto::{
    decision_log as api, decision_log::decision_log_service_server::DecisionLogService,
};

use super::{
    decision_document_queries::CatalogQuery, entity_id, pb, store_err, AtlasServiceImpl, Lens,
    ListFilter, StoredEntity, Visibility, MAX_PROJECTION_ENTITIES,
};

const DEFAULT_PAGE_SIZE: usize = 100;
const MAX_PAGE_SIZE: u32 = 500;
const MAX_PAGE_TOKEN_BYTES: usize = 4096;
const MAX_LOG_BYTES: usize = 256;
const MAX_RECORD_ID_BYTES: usize = 128;
/// Names the record order in page tokens. Records follow the natural order of
/// `record_id`, so `9` comes before `10`; tokens minted under another order
/// are refused.
const RECORD_ORDER: &str = "natural";

/// One current Decision version that carries a readable record profile.
struct Candidate {
    /// Position in the query's sorted rows.
    index: usize,
    namespace: String,
    log: String,
    record_id: String,
    profile: pb::RecordAnnotation,
}

struct Unreadable {
    namespace: String,
    failure: pb::CatalogQueryFailure,
}

struct LogScan {
    query: CatalogQuery,
    candidates: Vec<Candidate>,
    unreadable: Vec<Unreadable>,
}

impl LogScan {
    fn failures(&self) -> Vec<pb::CatalogQueryFailure> {
        self.unreadable
            .iter()
            .map(|entry| entry.failure.clone())
            .collect()
    }
}

fn unreadable_profile(id: &pb::Id) -> Unreadable {
    Unreadable {
        namespace: id.namespace.clone(),
        failure: pb::CatalogQueryFailure {
            field: format!(
                "{}.metadata",
                pb::EntityKey::new(pb::EntityKind::Decision, id)
            ),
            connection_id: None,
            code: Code::DataLoss as i32,
            message: "record profile is unreadable".to_owned(),
        },
    }
}

fn not_found() -> Status {
    Status::not_found("decision record not found")
}

fn require_text(value: &str, max: usize, field: &str) -> Result<(), Status> {
    if value.trim().is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(Status::invalid_argument(format!("{field} is malformed")));
    }
    Ok(())
}

fn log_name(value: Option<&pb::LogName>) -> Result<String, Status> {
    let value = &value
        .ok_or_else(|| Status::invalid_argument("log required"))?
        .value;
    require_text(value, MAX_LOG_BYTES, "log")?;
    // A log is a logical name; the profile admission refuses the same shapes.
    if value.contains(['/', '\\']) {
        return Err(Status::invalid_argument("log is malformed"));
    }
    Ok(value.clone())
}

fn single_namespace(value: &str) -> Result<String, Status> {
    if value.is_empty() {
        return Err(Status::invalid_argument("namespace required"));
    }
    NamespaceSelection::from_requested(&[value])
        .map_err(|error| Status::invalid_argument(format!("namespace: {error}")))?;
    Ok(value.to_owned())
}

fn bound_date(value: Option<&pb::CalendarDate>, field: &str) -> Result<Option<String>, Status> {
    value
        .map(|date| {
            date.value
                .parse::<AuthoredDate>()
                .map(|date| date.as_str().to_owned())
                .map_err(|error| Status::invalid_argument(format!("{field}: {error}")))
        })
        .transpose()
}

fn identity_of(profile: &pb::RecordAnnotation) -> (String, String) {
    (
        profile
            .log
            .as_ref()
            .map(|value| value.value.clone())
            .unwrap_or_default(),
        profile
            .record_id
            .as_ref()
            .map(|value| value.value.clone())
            .unwrap_or_default(),
    )
}

/// The identity a caller names one record by.
struct RecordKey {
    namespace: String,
    log: String,
    record_id: String,
}

impl RecordKey {
    fn parse(
        namespace: &str,
        log: Option<&pb::LogName>,
        record_id: Option<&pb::RecordId>,
    ) -> Result<Self, Status> {
        let namespace = single_namespace(namespace)?;
        let log = log_name(log)?;
        let record_id = &record_id
            .ok_or_else(|| Status::invalid_argument("record_id required"))?
            .value;
        require_text(record_id, MAX_RECORD_ID_BYTES, "record_id")?;
        Ok(Self {
            namespace,
            log,
            record_id: record_id.clone(),
        })
    }

    /// The one record by this identity. An unreadable profile in the same
    /// namespace could be it, so absence is then not verified.
    fn find<'a>(&self, scan: &'a LogScan) -> Result<&'a Candidate, Status> {
        let mut matching = scan.candidates.iter().filter(|candidate| {
            candidate.namespace == self.namespace
                && candidate.log == self.log
                && candidate.record_id == self.record_id
        });
        let found = matching.next();
        if matching.next().is_some() {
            return Err(Status::failed_precondition(
                "record identity is claimed by more than one Decision family",
            ));
        }
        found.ok_or_else(|| {
            if scan
                .unreadable
                .iter()
                .any(|entry| entry.namespace == self.namespace)
            {
                Status::data_loss("decision log scan found unreadable records")
            } else {
                not_found()
            }
        })
    }
}

/// Whether a revision with this status can have applied. One this server does
/// not know reads as unspecified and counts, because skipping it would claim
/// it never did.
fn may_be_adopted(status: pb::DecisionStatus) -> bool {
    use pb::DecisionStatus::{Accepted, Deprecated, Superseded, Unspecified};
    matches!(status, Accepted | Superseded | Deprecated | Unspecified)
}

/// A stated date. Admission checks the format, so one that does not parse is
/// as good as none.
fn stated(date: Option<&pb::CalendarDate>) -> Option<AuthoredDate> {
    date?.value.parse().ok()
}

fn deprecated_on(decision: &pb::Decision) -> Option<AuthoredDate> {
    decision
        .metadata
        .iter()
        .filter(|any| schema::type_name(any) == LIFECYCLE)
        .filter_map(|any| pb::LifecycleAnnotation::decode(any.value.as_slice()).ok())
        .find_map(|lifecycle| stated(lifecycle.deprecated_on.as_ref()))
}

fn decision_of(row: &StoredEntity) -> Result<&pb::Decision, Status> {
    match &row.entity.kind {
        Some(pb::entity::Kind::Decision(decision)) => Ok(decision),
        _ => Err(Status::internal("decision scan returned another kind")),
    }
}

fn owner_uid(row: &StoredEntity) -> String {
    row.entity
        .system
        .as_ref()
        .map_or_else(String::new, |system| system.uid.clone())
}

/// The digest a retained Document carries, `None` when the body is not
/// retained. A retained body without a digest reads as the empty digest, which
/// can never equal a valid pin.
fn retained_digest(entity: &pb::Entity) -> Option<String> {
    let Some(pb::entity::Kind::Document(document)) = &entity.kind else {
        return None;
    };
    let digest = match &document.body {
        Some(pb::document::Body::Retained(body)) => body.digest.as_ref(),
        Some(pb::document::Body::RetainedContent(body)) => body.digest.as_ref(),
        _ => return None,
    };
    Some(digest.map(|value| value.sha256.clone()).unwrap_or_default())
}

fn page_context(binding: &impl serde::Serialize) -> Result<String, Status> {
    let bytes =
        serde_json::to_vec(binding).map_err(|_| Status::internal("cannot encode page context"))?;
    Ok(URL_SAFE_NO_PAD.encode(Sha256::digest(bytes)))
}

fn page_offset(token: &str, context: &str, total: usize) -> Result<usize, Status> {
    if token.is_empty() {
        return Ok(0);
    }
    if token.len() > MAX_PAGE_TOKEN_BYTES {
        return Err(Status::invalid_argument("invalid catalog page token"));
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(token)
        .map_err(|_| Status::invalid_argument("invalid catalog page token"))?;
    let (bound, offset): (String, usize) = serde_json::from_slice(&bytes)
        .map_err(|_| Status::invalid_argument("invalid catalog page token"))?;
    if bound != context || offset > total {
        return Err(Status::invalid_argument(
            "stale or mismatched catalog page context",
        ));
    }
    Ok(offset)
}

fn page_token(context: &str, end: usize) -> Result<String, Status> {
    Ok(URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&(context, end))
            .map_err(|_| Status::internal("cannot encode page token"))?,
    ))
}

/// Decision makers are pinned to a version, but a filter asks about the person
/// or team, so every pinned version of the same entity matches.
fn same_entity(reference: &pb::EntityRef, wanted: &pb::EntityRef) -> bool {
    reference.kind == wanted.kind
        && reference
            .id
            .as_ref()
            .zip(wanted.id.as_ref())
            .is_some_and(|(a, b)| a.namespace == b.namespace && a.slug == b.slug)
}

fn well_formed(reference: &pb::DecisionRef) -> bool {
    reference
        .id
        .as_ref()
        .is_some_and(|id| !id.namespace.is_empty() && !id.slug.is_empty() && id.version > 0)
}

impl AtlasServiceImpl {
    fn decision_log_context<T>(
        req: &Request<T>,
    ) -> Result<(Visibility, Option<String>, String), Status> {
        let vis = Self::visibility_of(req);
        let branch = Self::branch_from_metadata(req)?;
        let principal = Self::principal_from_metadata(req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        let caller = principal
            .as_ref()
            .map(|principal| format!("{principal:?}"))
            .unwrap_or_default();
        Ok((vis, branch, caller))
    }

    /// Reads the current version of every Decision family the caller may see
    /// in `namespaces` (every readable namespace when empty) and keeps the
    /// ones that carry a record profile. A namespace list is never handed to
    /// the store empty for a restricted caller, because empty means every
    /// tenant's namespaces there.
    async fn scan_decision_logs(
        &self,
        branch: Option<&str>,
        vis: &Visibility,
        namespaces: &[String],
    ) -> Result<LogScan, Status> {
        if let Some(branch) = branch {
            self.require_branch(branch).await?;
        }
        let lens = self.lens(vis).await?;
        let listed: Vec<String> = if namespaces.is_empty() {
            match &lens {
                Lens::Everything => Vec::new(),
                Lens::Only(set) => set.iter().map(|id| id.as_str().to_owned()).collect(),
            }
        } else {
            namespaces.to_vec()
        };
        let nothing_readable =
            namespaces.is_empty() && matches!(&lens, Lens::Only(set) if set.is_empty());
        let mut rows = if nothing_readable {
            Vec::new()
        } else {
            self.store
                .list(
                    ListFilter {
                        kinds: &[pb::EntityKind::Decision],
                        namespaces: &listed,
                        latest_versions_only: true,
                        ..Default::default()
                    },
                    Some(MAX_PROJECTION_ENTITIES + 1),
                    branch,
                )
                .await
                .map_err(store_err)?
        };
        if rows.len() > MAX_PROJECTION_ENTITIES {
            return Err(Status::resource_exhausted(
                "decision log scan exceeds its entity budget",
            ));
        }
        // The store honors the namespace list, and the lens is applied again
        // so a store answer can never widen the caller's view.
        rows.retain(|row| entity_id(&row.entity).is_ok_and(|id| lens.admits(&id.namespace)));
        let query = self.catalog_query_over(branch, vis, rows).await?;
        let mut candidates = Vec::new();
        let mut unreadable = Vec::new();
        for (index, row) in query.rows.iter().enumerate() {
            let id = entity_id(&row.entity)?;
            match trogon_atlas_core::agent_metadata::record_profile(&row.entity) {
                Ok(None) => {}
                Ok(Some(profile)) => {
                    let (log, record_id) = identity_of(&profile);
                    if log.is_empty() || record_id.is_empty() {
                        unreadable.push(unreadable_profile(id));
                    } else {
                        candidates.push(Candidate {
                            index,
                            namespace: id.namespace.clone(),
                            log,
                            record_id,
                            profile,
                        });
                    }
                }
                Err(_) => unreadable.push(unreadable_profile(id)),
            }
        }
        Ok(LogScan {
            query,
            candidates,
            unreadable,
        })
    }

    /// Compares the pinned source with what the caller can read now.
    ///
    /// The pin names one exact Document version, so only that version is
    /// read. A newer version of the same Document family is a different
    /// entity and neither refreshes nor stales the pin. The pin resolves when
    /// that version is readable and has a retained body, then it is current
    /// when the retained digest equals the pinned one and stale otherwise.
    /// Missing, hidden and link-only sources are all unavailable, and the
    /// answer never says which.
    async fn record_source_state(
        &self,
        query: &mut CatalogQuery,
        profile: &pb::RecordAnnotation,
    ) -> Result<(api::SourceState, Option<StoredEntity>), Status> {
        let Some(source) = &profile.source else {
            return Ok((api::SourceState::Undeclared, None));
        };
        let Some(id) = source
            .document
            .as_ref()
            .and_then(|document| document.id.as_ref())
            .filter(|id| id.version > 0 && !id.namespace.is_empty() && !id.slug.is_empty())
        else {
            return Ok((api::SourceState::Unavailable, None));
        };
        if !query.lens.admits(&id.namespace) {
            return Ok((api::SourceState::Unavailable, None));
        }
        let reference = pb::EntityRef {
            kind: pb::EntityKind::Document as i32,
            id: Some(id.clone()),
        };
        let Some(row) = self.catalog_read(query, &reference).await? else {
            return Ok((api::SourceState::Unavailable, None));
        };
        let Some(digest) = retained_digest(&row.entity) else {
            return Ok((api::SourceState::Unavailable, None));
        };
        let pinned = source.digest.as_ref().map(|value| value.value.as_str());
        let state = if pinned == Some(digest.as_str()) {
            api::SourceState::Current
        } else {
            api::SourceState::Stale
        };
        Ok((state, Some(row)))
    }

    fn decision_record(
        row: &StoredEntity,
        profile: Option<&pb::RecordAnnotation>,
        state: api::SourceState,
    ) -> Result<api::DecisionRecord, Status> {
        let decision = decision_of(row)?;
        Ok(api::DecisionRecord {
            decision: Some(pb::DecisionRef {
                id: Some(entity_id(&row.entity)?.clone()),
            }),
            owner_uid: owner_uid(row),
            profile: profile.cloned(),
            title: decision.title.clone(),
            status: decision.status,
            authored_on: decision.authored_on.clone(),
            decided_on: decision.decided_on.clone(),
            source_state: state as i32,
            decision_makers: decision.decision_makers.clone(),
        })
    }

    /// One unit per record plus one per decision maker and participant it
    /// carries, so a wide row costs what it ships.
    fn charge_record(
        budget: &mut crate::decision_document_resources::CatalogBudget,
        record: &api::DecisionRecord,
    ) -> Result<(), Status> {
        let nested = record.decision_makers.len()
            + record
                .profile
                .as_ref()
                .map_or(0, |profile| profile.participants.len());
        for _ in 0..=nested {
            budget.output()?;
        }
        Ok(())
    }

    pub(super) async fn decision_logs(
        &self,
        req: api::ListDecisionLogsRequest,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<api::ListDecisionLogsResponse, Status> {
        let _guard = self.lock_mutations().await;
        let selection = NamespaceSelection::from_requested(&req.namespaces)
            .map_err(|error| Status::invalid_argument(format!("namespaces: {error}")))?;
        let names = selection.names();
        for namespace in &names {
            self.require_visible(vis, namespace).await?;
        }
        let mut scan = self.scan_decision_logs(branch, vis, &names).await?;
        let mut logs: BTreeMap<(String, String), BTreeMap<i32, u32>> = BTreeMap::new();
        for candidate in &scan.candidates {
            let decision = decision_of(&scan.query.rows[candidate.index])?;
            *logs
                .entry((candidate.namespace.clone(), candidate.log.clone()))
                .or_default()
                .entry(decision.status)
                .or_default() += 1;
        }
        let mut out = Vec::with_capacity(logs.len());
        for ((namespace, log), counts) in logs {
            scan.query.budget.output()?;
            out.push(api::DecisionLog {
                namespace,
                log: Some(pb::LogName { value: log }),
                record_count: counts.values().sum(),
                status_counts: counts
                    .into_iter()
                    .map(|(status, count)| api::DecisionStatusCount { status, count })
                    .collect(),
            });
        }
        let failures = scan.failures();
        Ok(api::ListDecisionLogsResponse {
            logs: out,
            scope: Some(scan.query.scope()?),
            incomplete: !failures.is_empty(),
            failures,
        })
    }

    pub(super) async fn decision_records(
        &self,
        req: api::ListDecisionRecordsRequest,
        branch: Option<&str>,
        vis: &Visibility,
        caller: &str,
    ) -> Result<api::ListDecisionRecordsResponse, Status> {
        let _guard = self.lock_mutations().await;
        let namespace = single_namespace(&req.namespace)?;
        let log = log_name(req.log.as_ref())?;
        let status = pb::DecisionStatus::try_from(req.status)
            .map_err(|_| Status::invalid_argument("unknown decision status"))?;
        let wanted_source = api::SourceState::try_from(req.source_state)
            .map_err(|_| Status::invalid_argument("unknown source state"))?;
        let from = bound_date(req.decided_from.as_ref(), "decided_from")?;
        let to = bound_date(req.decided_to.as_ref(), "decided_to")?;
        if from
            .as_ref()
            .zip(to.as_ref())
            .is_some_and(|(from, to)| from > to)
        {
            return Err(Status::invalid_argument("decided_from follows decided_to"));
        }
        let maker = req
            .decision_maker
            .as_ref()
            .map(|selector| {
                let assignee = match &selector.assignee {
                    Some(api::decision_maker_selector::Assignee::Person(person)) => {
                        pb::decision_maker::Assignee::Person(person.clone())
                    }
                    Some(api::decision_maker_selector::Assignee::Team(team)) => {
                        pb::decision_maker::Assignee::Team(team.clone())
                    }
                    None => return Err(Status::invalid_argument("decision_maker is malformed")),
                };
                trogon_atlas_core::decision_document::decision_maker_ref(&pb::DecisionMaker {
                    assignee: Some(assignee),
                    ..Default::default()
                })
                .map_err(|_| Status::invalid_argument("decision_maker is malformed"))
            })
            .transpose()?;
        if req.page_size > MAX_PAGE_SIZE {
            return Err(Status::invalid_argument("page_size outside bounds"));
        }
        let size = match req.page_size {
            0 => DEFAULT_PAGE_SIZE,
            size => size as usize,
        };
        if req.page_token.len() > MAX_PAGE_TOKEN_BYTES {
            return Err(Status::invalid_argument("invalid catalog page token"));
        }
        self.require_visible(vis, &namespace).await?;

        let LogScan {
            mut query,
            candidates,
            unreadable,
        } = self
            .scan_decision_logs(branch, vis, std::slice::from_ref(&namespace))
            .await?;
        let failures: Vec<_> = unreadable
            .iter()
            .map(|entry| entry.failure.clone())
            .collect();
        let mut selected = Vec::new();
        for candidate in candidates {
            if candidate.namespace != namespace || candidate.log != log {
                continue;
            }
            let decision = decision_of(&query.rows[candidate.index])?;
            let decided = decision.decided_on.as_ref().map(|date| date.value.as_str());
            let in_range = match (&from, &to) {
                (None, None) => true,
                (from, to) => decided.is_some_and(|decided| {
                    from.as_deref().is_none_or(|from| decided >= from)
                        && to.as_deref().is_none_or(|to| decided <= to)
                }),
            };
            let maker_matches = maker.as_ref().is_none_or(|wanted| {
                decision.decision_makers.iter().any(|maker| {
                    trogon_atlas_core::decision_document::decision_maker_ref(maker)
                        .is_ok_and(|reference| same_entity(&reference, wanted))
                })
            });
            if (status == pb::DecisionStatus::Unspecified || decision.status == status as i32)
                && in_range
                && maker_matches
            {
                selected.push(candidate);
            }
        }
        selected.sort_by(|a, b| {
            natural_order::compare(&a.record_id, &b.record_id).then(a.index.cmp(&b.index))
        });

        // Source states are read only for the page unless the filter needs
        // every candidate, so a filtered page never depends on which page the
        // caller asked for.
        let mut kept: Vec<(Candidate, Option<api::SourceState>)> = Vec::new();
        if wanted_source == api::SourceState::Unspecified {
            kept.extend(selected.into_iter().map(|candidate| (candidate, None)));
        } else {
            for candidate in selected {
                let (state, _) = self
                    .record_source_state(&mut query, &candidate.profile)
                    .await?;
                if state == wanted_source {
                    kept.push((candidate, Some(state)));
                }
            }
        }

        // The token binds the caller, the branch, every filter, the record
        // order and the revision of what was checked, so a changed catalog,
        // another caller's token or a token from an older order is refused
        // instead of silently skipping or repeating records.
        let revision = query.checked_scope(Some(caller))?.revision;
        let context = page_context(&(
            caller,
            branch,
            "decision-records",
            RECORD_ORDER,
            &namespace,
            &log,
            req.status,
            &from,
            &to,
            maker.as_ref().map(prost::Message::encode_to_vec),
            req.source_state,
            &revision,
        ))?;
        let offset = page_offset(&req.page_token, &context, kept.len())?;
        let end = offset.saturating_add(size).min(kept.len());
        let next_page_token = if end < kept.len() {
            page_token(&context, end)?
        } else {
            String::new()
        };
        let mut records = Vec::with_capacity(end - offset);
        for (candidate, state) in &mut kept[offset..end] {
            let state = match state {
                Some(state) => *state,
                None => {
                    self.record_source_state(&mut query, &candidate.profile)
                        .await?
                        .0
                }
            };
            let record = Self::decision_record(
                &query.rows[candidate.index],
                Some(&candidate.profile),
                state,
            )?;
            Self::charge_record(&mut query.budget, &record)?;
            records.push(record);
        }
        Ok(api::ListDecisionRecordsResponse {
            records,
            scope: Some(query.scope()?),
            next_page_token,
            incomplete: !failures.is_empty(),
            failures,
        })
    }

    pub(super) async fn decision_record_detail(
        &self,
        req: api::GetDecisionRecordRequest,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<api::GetDecisionRecordResponse, Status> {
        let _guard = self.lock_mutations().await;
        let key = RecordKey::parse(&req.namespace, req.log.as_ref(), req.record_id.as_ref())?;
        self.require_record_namespace(vis, &key).await?;

        let mut scan = self.scan_decision_logs(branch, vis, &[]).await?;
        let found = key.find(&scan)?;
        let (index, profile) = (found.index, found.profile.clone());
        let row = scan.query.rows[index].clone();
        let decision = decision_of(&row)?.clone();
        let own_id = entity_id(&row.entity)?.clone();

        let (state, source) = self.record_source_state(&mut scan.query, &profile).await?;
        let record = Self::decision_record(&row, Some(&profile), state)?;

        let mut neighbors: Vec<api::DecisionRecordNeighbor> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        if let Some(target) = decision
            .replaced_by
            .as_ref()
            .and_then(|replacement| replacement.decision.as_ref())
        {
            self.push_neighbor(
                &mut scan,
                &mut neighbors,
                &mut seen,
                api::DecisionRecordRelation::ReplacedBy,
                target,
                true,
            )
            .await?;
        }
        for amendment in &decision.amends {
            if let Some(target) = &amendment.decision {
                self.push_neighbor(
                    &mut scan,
                    &mut neighbors,
                    &mut seen,
                    api::DecisionRecordRelation::Amends,
                    target,
                    false,
                )
                .await?;
            }
        }
        // A pin names one exact version, so a referrer counts only when its
        // pin is this version. Referrers come from the same authorized scan,
        // which keeps a hidden Decision from ever appearing.
        let mut incoming = Vec::new();
        for (position, candidate_row) in scan.query.rows.iter().enumerate() {
            let Some(pb::entity::Kind::Decision(other)) = &candidate_row.entity.kind else {
                continue;
            };
            let names_record = |reference: Option<&pb::DecisionRef>| {
                reference.and_then(|reference| reference.id.as_ref()) == Some(&own_id)
            };
            let other_id = entity_id(&candidate_row.entity)?.clone();
            if names_record(
                other
                    .replaced_by
                    .as_ref()
                    .and_then(|replacement| replacement.decision.as_ref()),
            ) {
                incoming.push((
                    position,
                    api::DecisionRecordRelation::Replaces,
                    other_id.clone(),
                ));
            }
            if other
                .amends
                .iter()
                .any(|amendment| names_record(amendment.decision.as_ref()))
            {
                incoming.push((position, api::DecisionRecordRelation::AmendedBy, other_id));
            }
        }
        for (position, relation, other_id) in incoming {
            let reference = pb::DecisionRef { id: Some(other_id) };
            if !seen.insert((relation as i32, reference.encode_to_vec())) {
                continue;
            }
            let neighbor_row = scan.query.rows[position].clone();
            neighbors.push(Self::resolved_neighbor(
                &mut scan,
                relation,
                reference,
                &neighbor_row,
            )?);
        }
        neighbors.sort_by(|a, b| {
            let key = |neighbor: &api::DecisionRecordNeighbor| {
                let id = neighbor
                    .decision
                    .as_ref()
                    .and_then(|value| value.id.as_ref());
                (
                    neighbor.relation,
                    id.map(|id| (id.namespace.clone(), id.slug.clone(), id.version)),
                )
            };
            key(a).cmp(&key(b))
        });
        for _ in &neighbors {
            scan.query.budget.output()?;
        }
        Self::charge_record(&mut scan.query.budget, &record)?;
        let failures = scan.failures();
        Ok(api::GetDecisionRecordResponse {
            record: Some(record),
            decision: Some(row.entity.clone()),
            etag: row.etag.clone(),
            source_document: source.map(|source| source.entity),
            neighbors,
            scope: Some(scan.query.scope()?),
            incomplete: !failures.is_empty(),
            failures,
        })
    }

    /// A namespace the caller cannot read answers exactly like a record that
    /// does not exist.
    async fn require_record_namespace(
        &self,
        vis: &Visibility,
        key: &RecordKey,
    ) -> Result<(), Status> {
        match self.require_visible(vis, &key.namespace).await {
            Err(status) if status.code() == Code::NotFound => Err(not_found()),
            other => other,
        }
    }

    pub(super) async fn decision_revisions(
        &self,
        req: api::ListDecisionRevisionsRequest,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<api::ListDecisionRevisionsResponse, Status> {
        let _guard = self.lock_mutations().await;
        let key = RecordKey::parse(&req.namespace, req.log.as_ref(), req.record_id.as_ref())?;
        let day = req
            .applied_on
            .as_ref()
            .map(|date| date.value.parse::<AuthoredDate>())
            .transpose()
            .map_err(|error| Status::invalid_argument(format!("applied_on: {error}")))?;
        self.require_record_namespace(vis, &key).await?;

        let mut scan = self
            .scan_decision_logs(branch, vis, std::slice::from_ref(&key.namespace))
            .await?;
        let current = key.find(&scan)?;
        let slug = entity_id(&scan.query.rows[current.index].entity)?
            .slug
            .clone();
        let mut ids = self
            .store
            .list(
                ListFilter {
                    kinds: &[pb::EntityKind::Decision],
                    namespaces: std::slice::from_ref(&key.namespace),
                    slug: Some(&slug),
                    latest_versions_only: false,
                },
                Some(MAX_PROJECTION_ENTITIES + 1),
                branch,
            )
            .await
            .map_err(store_err)?
            .iter()
            .map(|row| entity_id(&row.entity).cloned())
            .collect::<Result<Vec<_>, _>>()?;
        if ids.len() > MAX_PROJECTION_ENTITIES {
            return Err(Status::resource_exhausted(
                "decision revisions exceed the entity budget",
            ));
        }
        ids.sort_by_key(|id| id.version);

        let mut failures = scan.failures();
        let mut revisions = Vec::with_capacity(ids.len());
        let mut adopted = Vec::new();
        for id in &ids {
            let reference = pb::EntityRef {
                kind: pb::EntityKind::Decision as i32,
                id: Some(id.clone()),
            };
            let Some(row) = self.catalog_read(&mut scan.query, &reference).await? else {
                continue;
            };
            let profile = trogon_atlas_core::agent_metadata::record_profile(&row.entity)
                .unwrap_or_else(|_| {
                    failures.push(unreadable_profile(id).failure);
                    None
                });
            let state = match &profile {
                Some(profile) => self.record_source_state(&mut scan.query, profile).await?.0,
                None => api::SourceState::Undeclared,
            };
            let record = Self::decision_record(&row, profile.as_ref(), state)?;
            Self::charge_record(&mut scan.query.budget, &record)?;
            let decision = decision_of(&row)?;
            // Only the day needs to know what ended a revision, and finding
            // out can read records elsewhere.
            if day.is_some() && may_be_adopted(decision.status()) {
                let readable = decision.status() != pb::DecisionStatus::Unspecified;
                adopted.push(AdoptedRevision {
                    number: id.version,
                    decided_on: stated(decision.decided_on.as_ref()).filter(|_| readable),
                    end: self.revision_end(&mut scan.query, id, decision).await?,
                });
            }
            revisions.push(api::DecisionRevision {
                record: Some(record),
                change: decision.doc.clone().unwrap_or_default(),
            });
        }
        revisions.reverse();

        let reference = |version: u64| pb::DecisionRef {
            id: Some(pb::Id {
                namespace: key.namespace.clone(),
                slug: slug.clone(),
                version,
            }),
        };
        let applied = day.map(|day| {
            use api::applied_revision::Outcome;
            let (outcome, decision, unclear) = match applied_on(&adopted, &day) {
                Applied::Revision(number) => {
                    (Outcome::Applied, Some(reference(number)), Vec::new())
                }
                Applied::Nothing => (Outcome::None, None, Vec::new()),
                Applied::Unknown(numbers) => (
                    Outcome::Unknown,
                    None,
                    numbers.into_iter().map(reference).collect(),
                ),
            };
            api::AppliedRevision {
                outcome: outcome as i32,
                decision,
                unclear,
            }
        });
        Ok(api::ListDecisionRevisionsResponse {
            revisions,
            applied,
            scope: Some(scan.query.scope()?),
            incomplete: !failures.is_empty(),
            failures,
        })
    }

    /// What ended an adopted revision, other than the next revision of the
    /// same record. A replacement the caller cannot see answers like one with
    /// no date.
    async fn revision_end(
        &self,
        query: &mut CatalogQuery,
        id: &pb::Id,
        decision: &pb::Decision,
    ) -> Result<End, Status> {
        let dated = |date: Option<AuthoredDate>| date.map_or(End::Undated, End::On);
        Ok(match decision.status() {
            pb::DecisionStatus::Accepted => End::Open,
            pb::DecisionStatus::Deprecated => dated(deprecated_on(decision)),
            pb::DecisionStatus::Superseded => {
                let target = decision
                    .replaced_by
                    .as_ref()
                    .and_then(|replaced| replaced.decision.as_ref()?.id.as_ref())
                    .filter(|target| target.version > 0);
                let Some(target) = target else {
                    return Ok(End::Undated);
                };
                if !query.lens.admits(&target.namespace) {
                    return Ok(End::Undated);
                }
                let reference = pb::EntityRef {
                    kind: pb::EntityKind::Decision as i32,
                    id: Some(target.clone()),
                };
                let replacement = self.catalog_read(query, &reference).await?;
                if target.namespace == id.namespace && target.slug == id.slug {
                    // A later revision ends this one by its own date, but only
                    // while it is one that applies.
                    let successor = replacement.as_ref().map(decision_of).transpose()?;
                    let follows = target.version > id.version
                        && successor.is_some_and(|value| may_be_adopted(value.status()));
                    return Ok(if follows { End::Open } else { End::Undated });
                }
                let date = match &replacement {
                    Some(row) => stated(decision_of(row)?.decided_on.as_ref()),
                    None => None,
                };
                dated(date)
            }
            _ => End::Undated,
        })
    }

    /// Reports one neighbor the record names. A hidden, missing or
    /// not-yet-effective target carries only its state.
    async fn push_neighbor(
        &self,
        scan: &mut LogScan,
        neighbors: &mut Vec<api::DecisionRecordNeighbor>,
        seen: &mut std::collections::BTreeSet<(i32, Vec<u8>)>,
        relation: api::DecisionRecordRelation,
        target: &pb::DecisionRef,
        replacement: bool,
    ) -> Result<(), Status> {
        if !seen.insert((relation as i32, target.encode_to_vec())) {
            return Ok(());
        }
        let state = if well_formed(target) {
            self.catalog_decision_state(&mut scan.query, target, replacement)
                .await?
        } else {
            pb::CatalogResolutionState::Unresolved
        };
        let mut neighbor = api::DecisionRecordNeighbor {
            relation: relation as i32,
            decision: Some(target.clone()),
            state: state as i32,
            ..Default::default()
        };
        if state == pb::CatalogResolutionState::Resolved {
            let reference = pb::EntityRef {
                kind: pb::EntityKind::Decision as i32,
                id: target.id.clone(),
            };
            if let Some(row) = self.catalog_read(&mut scan.query, &reference).await? {
                Self::fill_neighbor(scan, &mut neighbor, &row)?;
            }
        }
        neighbors.push(neighbor);
        Ok(())
    }

    fn resolved_neighbor(
        scan: &mut LogScan,
        relation: api::DecisionRecordRelation,
        reference: pb::DecisionRef,
        row: &StoredEntity,
    ) -> Result<api::DecisionRecordNeighbor, Status> {
        let mut neighbor = api::DecisionRecordNeighbor {
            relation: relation as i32,
            decision: Some(reference),
            state: pb::CatalogResolutionState::Resolved as i32,
            ..Default::default()
        };
        scan.query.budget.owner(&row.entity)?;
        Self::fill_neighbor(scan, &mut neighbor, row)?;
        Ok(neighbor)
    }

    fn fill_neighbor(
        scan: &mut LogScan,
        neighbor: &mut api::DecisionRecordNeighbor,
        row: &StoredEntity,
    ) -> Result<(), Status> {
        let decision = decision_of(row)?;
        neighbor.owner_uid = owner_uid(row);
        neighbor.title.clone_from(&decision.title);
        neighbor.status = decision.status;
        if let Ok(profile) = trogon_atlas_core::agent_metadata::record_profile(&row.entity) {
            neighbor.profile = profile;
        } else {
            let unreadable = unreadable_profile(entity_id(&row.entity)?);
            if !scan
                .unreadable
                .iter()
                .any(|entry| entry.failure.field == unreadable.failure.field)
            {
                scan.unreadable.push(unreadable);
            }
        }
        Ok(())
    }
}

#[tonic::async_trait]
impl DecisionLogService for AtlasServiceImpl {
    async fn list_decision_logs(
        &self,
        req: Request<api::ListDecisionLogsRequest>,
    ) -> Result<Response<api::ListDecisionLogsResponse>, Status> {
        let (vis, branch, _) = Self::decision_log_context(&req)?;
        self.decision_logs(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_decision_records(
        &self,
        req: Request<api::ListDecisionRecordsRequest>,
    ) -> Result<Response<api::ListDecisionRecordsResponse>, Status> {
        let (vis, branch, caller) = Self::decision_log_context(&req)?;
        self.decision_records(req.into_inner(), branch.as_deref(), &vis, &caller)
            .await
            .map(Response::new)
    }

    async fn get_decision_record(
        &self,
        req: Request<api::GetDecisionRecordRequest>,
    ) -> Result<Response<api::GetDecisionRecordResponse>, Status> {
        let (vis, branch, _) = Self::decision_log_context(&req)?;
        self.decision_record_detail(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_decision_revisions(
        &self,
        req: Request<api::ListDecisionRevisionsRequest>,
    ) -> Result<Response<api::ListDecisionRevisionsResponse>, Status> {
        let (vis, branch, _) = Self::decision_log_context(&req)?;
        self.decision_revisions(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }
}
