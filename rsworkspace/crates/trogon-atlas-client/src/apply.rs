// Apply engine: classify each manifest against live server state, then send
// only real changes through one atomic BatchMutate.
//
// Unchanged entities are skipped on purpose: a put commits to the git mirror,
// so re-applying an identical manifest set must be a no-op end to end
// (kubectl semantics), not a wall of empty mirror commits.
//
// Every write carries the revision it was planned against (`create_only` for
// an absent entity, `if_match` for a present one), so a plan that another
// writer overtook is refused as a `StalePlan` instead of overwriting them.
// A server too old to report revisions can still be diffed, but a plan made
// against it is refused at apply time rather than written unguarded.
//
// With pruning (`plan_with_prune`), entities the manifest set no longer
// declares, inside the namespaces it covers, become guarded deletes in the
// same batch. The server refuses the whole batch if anything left behind
// would still reference a pruned entity.

use std::fmt;

use anyhow::{bail, Context as _, Result};
use prost::Message as _;
use serde_json::{json, Value};
use trogon_atlas_core::{semantic_eq::semantically_equal, transcode::TranscodePool};
use trogon_atlas_proto as pb;

use crate::{
    client::Client,
    manifest::{entity_json_value, LoadedManifest, ManifestDocument},
    precondition::{Revision, StalePlan},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Create,
    Configure,
    Unchanged,
    /// Live entity the manifest set no longer declares, inside a namespace
    /// it covers; deleted by `apply` (only produced by `plan_with_prune`).
    Prune,
}

impl Action {
    fn verb(self, dry_run: bool) -> &'static str {
        match (self, dry_run) {
            (Action::Create, false) => "created",
            (Action::Create, true) => "created (server dry run)",
            (Action::Configure, false) => "configured",
            (Action::Configure, true) => "configured (server dry run)",
            (Action::Unchanged, _) => "unchanged",
            (Action::Prune, false) => "pruned",
            (Action::Prune, true) => "pruned (server dry run)",
        }
    }
}

/// Server-owned metadata is stamped on write; strip it so a round-tripped
/// entity compares equal to its manifest.
fn strip_system(entity: &pb::Entity) -> pb::Entity {
    let mut e = entity.clone();
    e.system = None;
    e
}

/// Decide what applying `desired` over `current` means.
///
/// Fast path is a byte compare, but bytes alone over-report drift: proto
/// map encoding order (e.g. `google.protobuf.Struct` scenario payloads) is
/// nondeterministic, so a re-encoded entity can differ byte-wise while
/// being the same model. Fall back to canonical-JSON equality before
/// declaring Configure; never rewrite an entity that is semantically
/// identical (rewrites churn the git mirror and shuffle stored bytes).
pub fn classify(desired: &pb::Entity, current: Option<&pb::Entity>) -> Action {
    match current {
        None => Action::Create,
        Some(current) => {
            let (cur, want) = (strip_system(current), strip_system(desired));
            if cur.encode_to_vec() == want.encode_to_vec() {
                return Action::Unchanged;
            }
            if trogon_atlas_core::decision_document::equivalent_manifest(&cur, &want)
                .unwrap_or(false)
                || trogon_atlas_core::connections::equivalent_with_unassigned_ids(&cur, &want)
                    .unwrap_or(false)
            {
                return Action::Unchanged;
            }
            match (entity_json_value(&cur), entity_json_value(&want)) {
                (Ok(a), Ok(b)) if a == b => Action::Unchanged,
                _ => Action::Configure,
            }
        }
    }
}

#[derive(Debug)]
pub struct PlannedChange {
    /// The declared manifest. For `Action::Prune` there is none: this holds
    /// the live entity instead, with `source` set to
    /// `<live, not declared by the manifest set>`.
    pub manifest: LoadedManifest,
    pub action: Action,
    pub current: Option<pb::Entity>,
    /// `None` when the server holds the entity but did not report its
    /// revision, so the change cannot be guarded.
    pub observed: Option<Revision>,
}

fn dedupe_manifests(manifests: Vec<LoadedManifest>) -> Result<Vec<LoadedManifest>> {
    let mut order: Vec<pb::EntityKey> = Vec::new();
    let mut by_key: std::collections::HashMap<pb::EntityKey, LoadedManifest> =
        std::collections::HashMap::new();
    for m in manifests {
        let key = pb::EntityKey::new(m.kind, &m.id);
        match by_key.get(&key) {
            None => {
                order.push(key.clone());
                by_key.insert(key, m);
            }
            Some(first) if semantically_equal(&first.entity, &m.entity) => {}
            Some(first) => {
                return Err(anyhow::Error::new(tonic::Status::invalid_argument(
                    format!(
                        "duplicate manifest for {key}: defined in both {} and {}",
                        first.source, m.source
                    ),
                )));
            }
        }
    }
    Ok(order
        .into_iter()
        .filter_map(|key| by_key.remove(&key))
        .collect())
}

/// Fetch live state for every manifest and classify it. Identical duplicates
/// (a slices-layout export bundles shared entities into every slice file)
/// collapse into one change; differing duplicates are an authoring error.
pub async fn plan(
    client: &mut Client,
    manifests: Vec<LoadedManifest>,
) -> Result<Vec<PlannedChange>> {
    let manifests = dedupe_manifests(manifests)?;
    let keys: Vec<(pb::EntityKind, pb::Id)> =
        manifests.iter().map(|m| (m.kind, m.id.clone())).collect();
    let live = read_live(client, &keys).await?;

    Ok(manifests
        .into_iter()
        .zip(live)
        .map(|(mut manifest, Live { current, observed })| {
            if let Some(current) = &current {
                // A manifest authored without connection IDs adopts the stored
                // ones. A rejected entity is left untouched for the server to
                // report.
                let _ = trogon_atlas_core::connections::adopt_connection_ids(
                    current,
                    &mut manifest.entity,
                );
            }
            let action = classify(&manifest.entity, current.as_ref());
            PlannedChange {
                manifest,
                action,
                current,
                observed,
            }
        })
        .collect())
}

/// Most keys one `BatchGetEntities` call may carry (the server's advertised
/// `max_batch_get_keys`).
const MAX_BATCH_GET_KEYS: usize = 500;

/// Most ops one `BatchMutate` call may carry (the server's `MAX_BATCH_OPS`).
/// A plan is one atomic batch, so a larger one is refused before it is sent.
const MAX_BATCH_OPS: usize = 1024;

/// What the server holds for one key.
struct Live {
    current: Option<pb::Entity>,
    /// `None` when the server holds the entity but reported no revision (it
    /// predates stale-plan protection), so a write to it cannot be guarded.
    observed: Option<Revision>,
}

/// Read `keys` back, one `BatchGetEntities` call per chunk the server
/// accepts, in key order.
async fn read_live(client: &mut Client, keys: &[(pb::EntityKind, pb::Id)]) -> Result<Vec<Live>> {
    let mut live = Vec::with_capacity(keys.len());
    for chunk in keys.chunks(MAX_BATCH_GET_KEYS) {
        let refs = chunk
            .iter()
            .map(|(kind, id)| pb::EntityRef {
                kind: *kind as i32,
                id: Some(id.clone()),
            })
            .collect();
        let resp = client
            .batch_get_entities(pb::BatchGetEntitiesRequest {
                keys: refs,
                dense: true,
            })
            .await
            .context("BatchGetEntities failed")?
            .into_inner();
        if resp.found.len() != chunk.len() || resp.entities.len() != chunk.len() {
            bail!(
                "server returned {} entities / {} found flags for {} keys",
                resp.entities.len(),
                resp.found.len(),
                chunk.len()
            );
        }
        let etags = if resp.etags.is_empty() {
            vec![String::new(); chunk.len()]
        } else {
            resp.etags
        };
        if etags.len() != chunk.len() {
            bail!(
                "server returned {} etags for {} keys",
                etags.len(),
                chunk.len()
            );
        }
        for ((entity, found), etag) in resp.entities.into_iter().zip(resp.found).zip(etags) {
            let observed = match Revision::from_wire(&etag)? {
                Revision::Absent if found => None,
                revision => Some(revision),
            };
            live.push(Live {
                current: found.then_some(entity),
                observed,
            });
        }
    }
    Ok(live)
}

/// `LoadedManifest.source` of a pruned entity: it comes from the live store,
/// not from any manifest file.
const PRUNE_SOURCE: &str = "<live, not declared by the manifest set>";

/// Every live key in `namespaces`, read from one atomic server snapshot.
///
/// `ListEntities` pages by offset over a snapshot that can change between
/// pages, so a concurrent delete can shift an entity past the next offset
/// and make a prune plan silently incomplete. `GetSnapshotId` returns the
/// whole bounded snapshot in one response; `include_entries` exposes its
/// exact key set. A truncated snapshot cannot be pruned safely.
async fn snapshot_keys(
    client: &mut Client,
    namespaces: &std::collections::BTreeSet<String>,
) -> Result<Vec<(pb::EntityKind, pb::Id)>> {
    let response = client
        .get_snapshot_id(pb::GetSnapshotIdRequest {
            namespaces: namespaces.iter().cloned().collect(),
            include_entries: true,
        })
        .await
        .context("GetSnapshotId failed")?
        .into_inner();
    if response.truncated {
        let scope = match namespaces.iter().collect::<Vec<_>>().as_slice() {
            [namespace] => format!("namespace {namespace:?}"),
            _ => format!("namespaces {namespaces:?}"),
        };
        bail!("{scope} cannot be read completely: the server snapshot exceeds its entity cap");
    }
    let expected = usize::try_from(response.entity_count).unwrap_or(usize::MAX);
    if expected != response.entries.len() {
        bail!(
            "GetSnapshotId returned {} entries for {expected} entities",
            response.entries.len()
        );
    }
    response
        .entries
        .into_iter()
        .map(|entry| {
            let entity = entry.entity.context("GetSnapshotId entry has no entity")?;
            let kind = pb::EntityKind::try_from(entity.kind)
                .ok()
                .filter(|kind| *kind != pb::EntityKind::Unspecified)
                .with_context(|| format!("GetSnapshotId entry has unknown kind {}", entity.kind))?;
            let id = entity.id.context("GetSnapshotId entry has no id")?;
            Ok((kind, id))
        })
        .collect()
}

/// [`plan`], and with `prune` also one `Action::Prune` change for every live
/// entity (any kind, any version) in a namespace the manifest set covers that
/// the set does not declare. Prunes follow the declared changes, sorted by
/// label.
///
/// The scope is the set's namespaces and nothing else: a namespace no
/// manifest names is never touched, and an empty manifest set prunes
/// nothing. Each prune is guarded by the revision it was planned against.
pub async fn plan_with_prune(
    client: &mut Client,
    manifests: Vec<LoadedManifest>,
    prune: bool,
) -> Result<Vec<PlannedChange>> {
    let mut changes = plan(client, manifests).await?;
    if !prune {
        return Ok(changes);
    }
    let declared: std::collections::HashSet<pb::EntityKey> = changes
        .iter()
        .map(|c| pb::EntityKey::new(c.manifest.kind, &c.manifest.id))
        .collect();
    let namespaces: std::collections::BTreeSet<String> = changes
        .iter()
        .map(|c| c.manifest.id.namespace.clone())
        .collect();
    if namespaces.is_empty() {
        return Ok(changes);
    }
    let mut undeclared: Vec<(pb::EntityKind, pb::Id)> = snapshot_keys(client, &namespaces)
        .await?
        .into_iter()
        .filter(|(kind, id)| !declared.contains(&pb::EntityKey::new(*kind, id)))
        .collect();
    undeclared.sort_by_cached_key(|(kind, id)| pb::canonical::id_string(*kind, id));
    undeclared.dedup();

    // Read each one back for the revision that guards its delete.
    let live = read_live(client, &undeclared).await?;
    for ((kind, id), Live { current, observed }) in undeclared.into_iter().zip(live) {
        // Deleted between the listing and the read: nothing left to prune.
        let Some(entity) = current else { continue };
        changes.push(PlannedChange {
            manifest: LoadedManifest {
                source: PRUNE_SOURCE.into(),
                kind,
                id,
                entity: entity.clone(),
            },
            action: Action::Prune,
            current: Some(entity),
            observed,
        });
    }
    Ok(changes)
}

/// Refuse a board import whose target lacks a foreign entity the board
/// references. Another namespace owns those entities, so the import never
/// writes them, and only their identity is checked: a bundled spec that no
/// longer transcodes must not hide a missing entity or block a present one.
pub async fn require_external(client: &mut Client, external: Vec<ManifestDocument>) -> Result<()> {
    if external.is_empty() {
        return Ok(());
    }
    let keys: Vec<(pb::EntityKind, pb::Id)> =
        external.iter().map(|d| (d.kind, d.id.clone())).collect();
    let live = read_live(client, &keys).await?;
    let missing: Vec<String> = external
        .iter()
        .zip(live)
        .filter(|(_, live)| live.current.is_none())
        .map(|(d, _)| pb::canonical::id_string(d.kind, &d.id))
        .collect();
    if !missing.is_empty() {
        crate::invalid_input!(
            "the target is missing external entities this board references; apply them from their own namespace first: {}",
            missing.join(", ")
        );
    }
    Ok(())
}

/// A batch was refused (`BatchMutateResponse.status == FAILED`) for a reason
/// other than a stale precondition: a validation rule, a referrer conflict,
/// or any other per-op diagnostic in `issues`. The precondition case is
/// `StalePlan` instead, since it carries different (and more actionable)
/// detail: the two revisions in play.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplyRejected {
    /// The manifest being applied when the batch failed, or `<unknown op>`
    /// when the server's index does not map back to one (which should not
    /// happen for a well-formed response).
    pub failed: String,
    pub issues: Vec<pb::ValidationIssue>,
    pub coverage: Option<pb::ValidationCoverage>,
}

impl ApplyRejected {
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut body = json!({
            "failed": self.failed,
            "issues": self.issues.iter().map(issue_to_json).collect::<Vec<_>>(),
        });
        insert_coverage(&mut body, self.coverage.as_ref());
        body
    }
}

impl fmt::Display for ApplyRejected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "apply failed at {}:\n{}",
            self.failed,
            self.issues
                .iter()
                .map(format_issue)
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

impl std::error::Error for ApplyRejected {}

/// JSON shape for one `ValidationIssue`, shared by `ApplyRejected::to_json`
/// and by any structured-output surface (trogon-atlas's `--format json`) that needs
/// to render issues without string-matching their text.
#[must_use]
pub fn issue_to_json(issue: &pb::ValidationIssue) -> Value {
    json!({
        "severity": severity_name(issue),
        "code": issue.code,
        "message": issue.message,
        "subject": ref_string(issue.subject.as_ref()),
        "evidence": issue.evidence.iter().map(evidence_to_json).collect::<Vec<_>>(),
        "acknowledged": issue.acknowledged,
    })
}

/// JSON shape for one finding cause, in the order the server sent it:
/// `{role, entity, field, target, occurrence: {storyboard, position}, detail}`
/// with absent parts as `null`.
#[must_use]
pub fn evidence_to_json(evidence: &pb::ValidationEvidence) -> Value {
    json!({
        "role": evidence_role_name(evidence),
        "entity": ref_string(evidence.entity.as_ref()),
        "field": (!evidence.field.is_empty()).then_some(evidence.field.as_str()),
        "target": ref_string(evidence.target.as_ref()),
        "occurrence": evidence.occurrence.as_ref().map(|o| json!({
            "storyboard": o
                .storyboard
                .as_ref()
                .map(|id| pb::canonical::id_string(pb::EntityKind::Storyboard, id)),
            "position": o.position,
        })),
        "detail": (!evidence.detail.is_empty()).then_some(evidence.detail.as_str()),
    })
}

fn ref_string(r: Option<&pb::EntityRef>) -> Option<String> {
    let r = r?;
    let kind = pb::EntityKind::try_from(r.kind).ok()?;
    Some(pb::canonical::id_string(kind, r.id.as_ref()?))
}

fn evidence_role_name(evidence: &pb::ValidationEvidence) -> String {
    pb::validation_evidence::Role::try_from(evidence.role)
        .unwrap_or_default()
        .as_str_name()
        .trim_start_matches("ROLE_")
        .to_lowercase()
}

/// The validation findings one batch op produced, with the op's position in
/// the batch and the canonical id of the entity it wrote.
pub struct OpIssues {
    /// Zero-based position among the batch's ops (unchanged manifests are
    /// not sent, so this is not the manifest index).
    pub op_index: usize,
    pub op_entity: String,
    pub issues: Vec<pb::ValidationIssue>,
}

pub struct ApplyOutcome {
    /// One human-readable line per manifest, in manifest order.
    pub lines: Vec<String>,
    /// Validation issues the server reported for applied/validated ops.
    pub issues: Vec<pb::ValidationIssue>,
    /// The same findings grouped by the op that produced them; ops with no
    /// findings are omitted.
    pub op_issues: Vec<OpIssues>,
    /// The batch's idempotency receipt, present only when the caller passed
    /// an `operation_id` to `apply` and at least one op ran.
    pub operation_receipt: Option<pb::OperationReceipt>,
    /// Server-reported suite coverage for the batch. Absent when no ops ran
    /// or the server omitted it (for example operation_id replay). Never
    /// invent coverage client-side.
    pub coverage: Option<pb::ValidationCoverage>,
    /// How a dry run would move the model's findings. Present only for a
    /// dry run that reached validation.
    pub consequence_delta: Option<pb::ConsequenceDelta>,
}

/// Adds a server-reported consequence delta to a JSON object. An absent
/// delta stays absent: no delta is not the same as no change.
pub fn insert_consequence_delta(body: &mut Value, delta: Option<&pb::ConsequenceDelta>) {
    if let (Some(fields), Some(delta)) = (body.as_object_mut(), delta) {
        fields.insert("consequence_delta".into(), consequence_delta_to_json(delta));
    }
}

/// Adds the server's advisory change assessment to a JSON object. An absent
/// assessment stays absent: it is never a verdict of `land`.
pub fn insert_change_assessment(body: &mut Value, assessment: Option<&pb::ChangeAssessment>) {
    if let (Some(fields), Some(assessment)) = (body.as_object_mut(), assessment) {
        fields.insert(
            "change_assessment".into(),
            change_assessment_to_json(assessment),
        );
    }
}

/// Add what approving a merge takes to a JSON body. A merge that needs no
/// approver leaves the body untouched.
pub fn insert_landing_approval(body: &mut Value, approval: Option<&pb::LandingApproval>) {
    if let (Some(fields), Some(approval)) = (body.as_object_mut(), approval) {
        fields.insert(
            "approval".into(),
            json!({
                "digest": approval.digest,
                "caller_may_approve": approval.caller_may_approve,
                "caller_may_bypass": approval.caller_may_bypass,
                "entities": approval.entities.iter().map(approval_entity).collect::<Vec<_>>(),
            }),
        );
    }
}

/// `kind/namespace/slug@version`, the label the server's refusals use.
#[must_use]
pub fn approval_entity(entity: &pb::EntityRef) -> String {
    let kind = pb::EntityKind::try_from(entity.kind).unwrap_or(pb::EntityKind::Unspecified);
    let id = entity.id.clone().unwrap_or_default();
    format!(
        "{}/{}/{}@{}",
        pb::canonical::kind_short(kind),
        id.namespace,
        id.slug,
        id.version
    )
}

/// JSON shape for [`pb::ChangeAssessment`]: the verdict and reason codes as
/// lowercase names without their enum prefix, e.g. `needs_review`.
#[must_use]
pub fn change_assessment_to_json(assessment: &pb::ChangeAssessment) -> Value {
    use pb::change_assessment::{Reason, Verdict};
    let code = |name: &str, prefix: &str| {
        name.strip_prefix(prefix)
            .unwrap_or(name)
            .to_ascii_lowercase()
    };
    let binding = assessment.binding.as_ref();
    json!({
        "verdict": code(
            Verdict::try_from(assessment.verdict)
                .unwrap_or(Verdict::Unspecified)
                .as_str_name(),
            "VERDICT_",
        ),
        "reasons": assessment.reasons.iter().map(|reason| code(
            Reason::try_from(*reason)
                .unwrap_or(Reason::Unspecified)
                .as_str_name(),
            "REASON_",
        )).collect::<Vec<_>>(),
        "binding": binding.map(|b| json!({
            "branch": b.branch,
            "baseline_snapshot_id": b.baseline_snapshot_id,
            "landed_snapshot_id": b.landed_snapshot_id,
            "entries": b.entries.iter().map(|pin| json!({
                "ref": ref_string(pin.r#ref.as_ref()),
                "baseline_etag": pin.baseline_etag,
            })).collect::<Vec<_>>(),
            "scope": b.scope,
            "catalogue_revision": b.catalogue_revision,
        })),
    })
}

/// JSON shape for [`pb::ConsequenceDelta`], for CLI/MCP structured output.
#[must_use]
pub fn consequence_delta_to_json(delta: &pb::ConsequenceDelta) -> Value {
    let finding = |issue: Option<&pb::ValidationIssue>| {
        issue.map(|issue| {
            let mut body = issue_to_json(issue);
            if let Some(fields) = body.as_object_mut() {
                fields.insert("subject_field".into(), issue.subject_field.clone().into());
            }
            body
        })
    };
    json!({
        "complete": delta.complete,
        "unchanged_count": delta.unchanged_count,
        "before_snapshot_id": delta.before_snapshot_id,
        "after_snapshot_id": delta.after_snapshot_id,
        "before_coverage": delta.before_coverage.as_ref().map(coverage_to_json),
        "after_coverage": delta.after_coverage.as_ref().map(coverage_to_json),
        "changes": delta.changes.iter().map(|c| json!({
            "kind": pb::finding_change::Kind::try_from(c.kind)
                .map_or("KIND_UNSPECIFIED", |k| k.as_str_name()),
            "check_id": c.check_id,
            "origin": ref_string(c.origin.as_ref()),
            "before": finding(c.before.as_ref()),
            "after": finding(c.after.as_ref()),
            "occurrences": c.occurrences,
            "occurrences_before": c.occurrences_before,
            "occurrences_after": c.occurrences_after,
            "reason": c.reason,
        })).collect::<Vec<_>>(),
    })
}

/// Adds server-reported coverage to a JSON object. Absent coverage stays
/// absent so a reader never mistakes an omitted report for a full-model pass.
pub fn insert_coverage(body: &mut Value, coverage: Option<&pb::ValidationCoverage>) {
    if let (Some(fields), Some(coverage)) = (body.as_object_mut(), coverage) {
        fields.insert("coverage".into(), coverage_to_json(coverage));
    }
}

/// JSON shape for [`pb::ValidationCoverage`], for CLI/MCP structured output.
/// Callers must pass through the server value; do not invent fields.
#[must_use]
pub fn coverage_to_json(coverage: &pb::ValidationCoverage) -> Value {
    json!({
        "snapshot_truncated": coverage.snapshot_truncated,
        "effective_scope": coverage.effective_scope.as_ref().map(|s| json!({
            "branch": s.branch,
            "namespace": s.namespace,
        })),
        "requested_scope": coverage.requested_scope.as_ref().map(|s| json!({
            "branch": s.branch,
            "namespace": s.namespace,
        })),
        "checks": coverage.checks.iter().map(|c| json!({
            "check_id": c.check_id,
            "state": check_state_name(c.state),
            "reason": c.reason,
            "subjects_examined": c.subjects_examined,
        })).collect::<Vec<_>>(),
    })
}

fn check_state_name(state: i32) -> &'static str {
    match pb::validation_check_result::State::try_from(state) {
        Ok(pb::validation_check_result::State::Completed) => "COMPLETED",
        Ok(pb::validation_check_result::State::Skipped) => "SKIPPED",
        Ok(pb::validation_check_result::State::Partial) => "PARTIAL",
        Ok(pb::validation_check_result::State::Error) => "ERROR",
        _ => "UNSPECIFIED",
    }
}

/// Groups the findings of put and delete results by op, tagging each group
/// with the op's position and the entity label at that position.
fn issues_by_op(results: &[pb::BatchMutateOpResult], labels: &[String]) -> Vec<OpIssues> {
    results
        .iter()
        .enumerate()
        .filter_map(|(op_index, result)| {
            let findings = match &result.result {
                Some(pb::batch_mutate_op_result::Result::Put(put)) => &put.validation,
                Some(pb::batch_mutate_op_result::Result::Delete(delete)) => &delete.validation,
                None => return None,
            };
            (!findings.is_empty()).then(|| OpIssues {
                op_index,
                op_entity: labels.get(op_index).cloned().unwrap_or_default(),
                issues: findings.clone(),
            })
        })
        .collect()
}

fn id_label(m: &LoadedManifest) -> String {
    pb::canonical::id_string(m.kind, &m.id)
}

/// Apply the plan. With `dry_run` the batch runs server-side validation for
/// every op but persists nothing (`BatchMutateRequest.validate_only`).
///
/// `operation_id`, when given, is the batch's idempotency key: it is set
/// only on the outer `BatchMutateRequest`, never on a nested op, which the
/// server rejects (a batch is one unit of idempotency, not several). It is
/// dropped entirely when `dry_run` is set: the server rejects an
/// `operation_id` paired with `validate_only`, since a dry run never
/// produces a write for a later replay to recover.
pub async fn apply(
    client: &mut Client,
    plan: Vec<PlannedChange>,
    dry_run: bool,
    operation_id: Option<&str>,
) -> Result<ApplyOutcome> {
    let changed: Vec<&PlannedChange> = plan
        .iter()
        .filter(|c| c.action != Action::Unchanged)
        .collect();

    let mut issues = Vec::new();
    let mut op_issues = Vec::new();
    let mut operation_receipt = None;
    let mut coverage = None;
    let mut consequence_delta = None;
    if changed.len() > MAX_BATCH_OPS {
        let prunes = changed.iter().filter(|c| c.action == Action::Prune).count();
        if prunes > 0 {
            crate::invalid_input!(
                "the plan has {} changes ({} writes, {prunes} prunes), more than the {MAX_BATCH_OPS} one atomic batch may carry; split the manifest set by whole namespaces, or remove obsolete entities separately while keeping every desired manifest in the apply",
                changed.len(),
                changed.len() - prunes,
            );
        }
        crate::invalid_input!(
            "the plan has {} changes, more than the {MAX_BATCH_OPS} one atomic batch may carry; apply the manifest set in smaller parts",
            changed.len(),
        );
    }
    if !changed.is_empty() {
        let ops = changed
            .iter()
            .map(|c| {
                let Some(observed) = &c.observed else {
                    bail!(
                        "server did not report the revision of {}; it predates stale-plan protection, so refusing a write that could overwrite a concurrent change",
                        id_label(&c.manifest)
                    );
                };
                if c.action == Action::Prune {
                    // FAIL_IF_REFERENCED: the server refuses the batch if
                    // anything it leaves behind still references this one.
                    return Ok(pb::BatchMutateOp {
                        op: Some(pb::batch_mutate_op::Op::Delete(pb::DeleteEntityRequest {
                            kind: c.manifest.kind as i32,
                            id: Some(c.manifest.id.clone()),
                            mode: pb::delete_entity_request::Mode::FailIfReferenced as i32,
                            if_match: observed.to_wire(),
                            operation_id: String::new(),
                        })),
                    });
                }
                Ok(pb::BatchMutateOp {
                    op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                        entity: Some(c.manifest.entity.clone()),
                        create_only: *observed == Revision::Absent,
                        if_match: observed.to_wire(),
                        validate_only: false,
                        force: false,
                        operation_id: String::new(),
                    })),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let operation_id = if dry_run {
            String::new()
        } else {
            operation_id.unwrap_or_default().to_string()
        };
        let resp = client
            .batch_mutate(pb::BatchMutateRequest {
                ops,
                validate_only: dry_run,
                operation_id,
            })
            .await
            .context("BatchMutate failed")?
            .into_inner();
        operation_receipt.clone_from(&resp.operation_receipt);

        let status = pb::batch_mutate_response::Status::try_from(resp.status)
            .unwrap_or(pb::batch_mutate_response::Status::Unspecified);
        if status == pb::batch_mutate_response::Status::Failed {
            if let Some(failure) = &resp.precondition_failure {
                return Err(anyhow::Error::new(StalePlan::from_wire(failure)?));
            }
            let failed = usize::try_from(resp.failed_op_index)
                .ok()
                .and_then(|i| changed.get(i))
                .map_or_else(|| "<unknown op>".to_string(), |c| id_label(&c.manifest));
            return Err(anyhow::Error::new(ApplyRejected {
                failed,
                issues: resp.failure.clone(),
                coverage: resp.coverage.clone(),
            }));
        }
        let expected = if dry_run {
            pb::batch_mutate_response::Status::Validated
        } else {
            pb::batch_mutate_response::Status::Applied
        };
        if status != expected {
            bail!(
                "apply returned unexpected status {status:?}, expected {expected:?} (dry_run={dry_run})"
            );
        }
        let labels: Vec<String> = changed.iter().map(|c| id_label(&c.manifest)).collect();
        op_issues = issues_by_op(&resp.results, &labels);
        issues = op_issues
            .iter()
            .flat_map(|o| o.issues.iter().cloned())
            .collect();
        coverage = resp.coverage;
        consequence_delta = resp.consequence_delta;
    }

    let lines = plan
        .iter()
        .map(|c| format!("{} {}", id_label(&c.manifest), c.action.verb(dry_run)))
        .collect();
    Ok(ApplyOutcome {
        lines,
        issues,
        op_issues,
        operation_receipt,
        coverage,
        consequence_delta,
    })
}

/// Render the plan as a unified diff of canonical proto JSON, kubectl-diff
/// style. Returns true when at least one entity would change.
pub fn render_diff(plan: &[PlannedChange], types: &TranscodePool) -> Result<(String, bool)> {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut changed = false;
    for c in plan {
        if c.action == Action::Unchanged {
            continue;
        }
        changed = true;
        let label = id_label(&c.manifest);
        let before = match &c.current {
            Some(current) => types.entity_to_json(&strip_system(current))? + "\n",
            None => String::new(),
        };
        let after = if c.action == Action::Prune {
            String::new()
        } else {
            types.entity_to_json(&c.manifest.entity)? + "\n"
        };
        let diff = similar::TextDiff::from_lines(&before, &after);
        let _ = write!(
            out,
            "diff {label}\n{}",
            diff.unified_diff()
                .context_radius(3)
                .header(&format!("live/{label}"), &format!("manifest/{label}"))
        );
    }
    Ok((out, changed))
}

fn severity_name(issue: &pb::ValidationIssue) -> &'static str {
    match pb::validation_issue::Severity::try_from(issue.severity) {
        Ok(pb::validation_issue::Severity::Error) => "error",
        Ok(pb::validation_issue::Severity::Warning) => "warning",
        Ok(pb::validation_issue::Severity::Info) => "info",
        _ => "issue",
    }
}

pub fn format_issue(issue: &pb::ValidationIssue) -> String {
    let severity = severity_name(issue);
    let subject = ref_string(issue.subject.as_ref())
        .map(|s| format!(" [{s}]"))
        .unwrap_or_default();
    let mut out = format!("  {severity} {}{subject}: {}", issue.code, issue.message);
    for evidence in &issue.evidence {
        out.push_str("\n    ");
        out.push_str(&format_evidence(evidence));
    }
    out
}

/// One cause on one line: `<role> <entity>[.<field>] -> <target> (<storyboard> #<position>)`.
fn format_evidence(evidence: &pb::ValidationEvidence) -> String {
    let mut out = evidence_role_name(evidence);
    if let Some(entity) = ref_string(evidence.entity.as_ref()) {
        out.push(' ');
        out.push_str(&entity);
    }
    if !evidence.field.is_empty() {
        out.push('.');
        out.push_str(&evidence.field);
    }
    if let Some(target) = ref_string(evidence.target.as_ref()) {
        out.push_str(" -> ");
        out.push_str(&target);
    }
    if let Some(o) = evidence.occurrence.as_ref() {
        let storyboard = o
            .storyboard
            .as_ref()
            .map(|id| pb::canonical::id_string(pb::EntityKind::Storyboard, id))
            .unwrap_or_default();
        out.push_str(" (");
        out.push_str(&storyboard);
        out.push_str(" #");
        out.push_str(&o.position.to_string());
        out.push(')');
    }
    if !evidence.detail.is_empty() {
        out.push_str(": ");
        out.push_str(&evidence.detail);
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn event(title: &str) -> pb::Entity {
        pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::Event(pb::Event {
                id: Some(pb::Id {
                    namespace: "shop".into(),
                    slug: "order.placed".into(),
                    version: 1,
                }),
                title: title.into(),
                ..Default::default()
            })),
        }
    }

    #[test]
    fn classify_missing_is_create() {
        assert_eq!(classify(&event("A"), None), Action::Create);
    }

    #[test]
    fn idless_connection_manifest_is_a_noop_only_when_everything_else_matches() {
        let desired = pb::Entity {
            kind: Some(pb::entity::Kind::CommandSlice(pb::CommandSlice {
                id: Some(pb::Id {
                    namespace: "shop".into(),
                    slug: "place-order".into(),
                    version: 1,
                }),
                command: Some(pb::CommandEdge {
                    command: Some(pb::CommandRef {
                        id: Some(pb::Id {
                            namespace: "shop".into(),
                            slug: "place".into(),
                            version: 1,
                        }),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            })),
            system: None,
        };
        let mut current = desired.clone();
        trogon_atlas_core::connections::assign_connection_ids(&mut current).unwrap();
        assert_eq!(classify(&desired, Some(&current)), Action::Unchanged);

        let mut changed = desired;
        let Some(pb::entity::Kind::CommandSlice(slice)) = changed.kind.as_mut() else {
            panic!("expected slice")
        };
        slice.command.as_mut().unwrap().doc = "changed connection".into();
        assert_eq!(classify(&changed, Some(&current)), Action::Configure);

        let mut changed_id = current.clone();
        let Some(pb::entity::Kind::CommandSlice(slice)) = changed_id.kind.as_mut() else {
            panic!("expected slice")
        };
        slice.command.as_mut().unwrap().connection_id =
            Some(trogon_atlas_core::connections::ConnectionId::new().into());
        assert_eq!(classify(&changed_id, Some(&current)), Action::Configure);
    }

    #[test]
    fn idless_manifest_with_an_added_annotation_adopts_stored_ids_and_configures() {
        let mut current = pb::Entity {
            kind: Some(pb::entity::Kind::CommandSlice(pb::CommandSlice {
                id: Some(pb::Id {
                    namespace: "acme-orders".into(),
                    slug: "place-order-slice".into(),
                    version: 1,
                }),
                command: Some(pb::CommandEdge {
                    command: Some(pb::CommandRef {
                        id: Some(pb::Id {
                            namespace: "acme-orders".into(),
                            slug: "place-order".into(),
                            version: 1,
                        }),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            })),
            system: None,
        };
        trogon_atlas_core::connections::assign_connection_ids(&mut current).unwrap();
        let stored_id = |entity: &pb::Entity| match entity.kind.as_ref() {
            Some(pb::entity::Kind::CommandSlice(slice)) => {
                slice.command.as_ref().unwrap().connection_id.clone()
            }
            _ => panic!("expected slice"),
        };
        let mut planned = current.clone();
        let Some(pb::entity::Kind::CommandSlice(slice)) = planned.kind.as_mut() else {
            panic!("expected slice")
        };
        let edge = slice.command.as_mut().unwrap();
        edge.connection_id = None;
        edge.doc = "open question".into();

        trogon_atlas_core::connections::adopt_connection_ids(&current, &mut planned).unwrap();
        assert_eq!(classify(&planned, Some(&current)), Action::Configure);
        assert_eq!(stored_id(&planned), stored_id(&current));
        assert!(stored_id(&planned).is_some());
    }

    #[test]
    fn classify_equal_is_unchanged_ignoring_system_meta() {
        let mut stored = event("A");
        stored.system = Some(pb::SystemMeta {
            uid: "0198-uid".into(),
            created_at: "2026-07-18T00:00:00Z".into(),
        });
        assert_eq!(classify(&event("A"), Some(&stored)), Action::Unchanged);
    }

    #[test]
    fn classify_different_is_configure() {
        assert_eq!(classify(&event("B"), Some(&event("A"))), Action::Configure);
    }

    fn manifest(entity: pb::Entity, source: &str) -> LoadedManifest {
        LoadedManifest {
            source: source.into(),
            kind: pb::EntityKind::Event,
            id: pb::Id {
                namespace: "shop".into(),
                slug: "order.placed".into(),
                version: 1,
            },
            entity,
        }
    }

    #[test]
    fn dedupe_collapses_identical_duplicates() {
        let manifests = vec![
            manifest(event("A"), "slice-one.yaml"),
            manifest(event("A"), "slice-two.yaml"),
        ];
        let deduped = dedupe_manifests(manifests).unwrap();
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].source, "slice-one.yaml");
    }

    #[test]
    fn dedupe_rejects_conflicting_duplicates() {
        let manifests = vec![
            manifest(event("A"), "slice-one.yaml"),
            manifest(event("B"), "slice-two.yaml"),
        ];
        let err = dedupe_manifests(manifests).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("slice-one.yaml"), "{msg}");
        assert!(msg.contains("slice-two.yaml"), "{msg}");
    }

    #[test]
    fn apply_rejected_displays_the_failed_manifest_and_every_issue() {
        let rejected = ApplyRejected {
            failed: "event:shop/order.placed@1".into(),
            issues: vec![pb::ValidationIssue {
                severity: pb::validation_issue::Severity::Error as i32,
                code: "SCENARIO_MISSING_REF".into(),
                message: "missing ref".into(),
                ..Default::default()
            }],
            coverage: None,
        };
        let rendered = rejected.to_string();
        assert!(rendered.contains("apply failed at event:shop/order.placed@1"));
        assert!(rendered.contains("SCENARIO_MISSING_REF"));
        assert!(rendered.contains("missing ref"));
    }

    #[test]
    fn apply_rejected_to_json_carries_every_issue_code() {
        let rejected = ApplyRejected {
            failed: "event:shop/order.placed@1".into(),
            issues: vec![pb::ValidationIssue {
                code: "ENTITY_REFERENCED".into(),
                message: "entity is referenced".into(),
                severity: pb::validation_issue::Severity::Error as i32,
                ..Default::default()
            }],
            coverage: None,
        };
        let json = rejected.to_json();
        assert_eq!(json["failed"], "event:shop/order.placed@1");
        assert_eq!(json["issues"][0]["code"], "ENTITY_REFERENCED");
        assert_eq!(json["issues"][0]["severity"], "error");
    }

    #[test]
    fn apply_rejected_to_json_keeps_the_server_coverage() {
        let rejected = ApplyRejected {
            failed: "event:shop/order.placed@1".into(),
            issues: Vec::new(),
            coverage: Some(pb::ValidationCoverage {
                checks: vec![pb::ValidationCheckResult {
                    check_id: "scenarios".into(),
                    state: pb::validation_check_result::State::Completed as i32,
                    subjects_examined: 1,
                    ..Default::default()
                }],
                ..Default::default()
            }),
        };
        let json = rejected.to_json();
        assert_eq!(json["coverage"]["checks"][0]["check_id"], "scenarios");
        assert_eq!(json["coverage"]["checks"][0]["state"], "COMPLETED");
        assert!(ApplyRejected {
            coverage: None,
            ..rejected
        }
        .to_json()
        .get("coverage")
        .is_none());
    }

    fn stale_pin_finding() -> pb::ValidationIssue {
        let id = |kind: pb::EntityKind, slug: &str, version| pb::EntityRef {
            kind: kind as i32,
            id: Some(pb::Id {
                namespace: "shop".into(),
                slug: slug.into(),
                version,
            }),
        };
        pb::ValidationIssue {
            severity: pb::validation_issue::Severity::Warning as i32,
            code: "SLICE_STALE_REF".into(),
            message: "stale".into(),
            evidence: vec![
                pb::ValidationEvidence {
                    role: pb::validation_evidence::Role::StalePin as i32,
                    entity: Some(id(pb::EntityKind::CommandSlice, "place", 1)),
                    field: "command".into(),
                    target: Some(id(pb::EntityKind::Command, "place", 1)),
                    ..Default::default()
                },
                pb::ValidationEvidence {
                    role: pb::validation_evidence::Role::Consumer as i32,
                    entity: Some(id(pb::EntityKind::ReadModelSlice, "view", 1)),
                    occurrence: Some(pb::StoryboardOccurrence {
                        storyboard: Some(pb::Id {
                            namespace: "shop".into(),
                            slug: "checkout".into(),
                            version: 1,
                        }),
                        position: 3,
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn issue_json_carries_every_evidence_part_in_server_order() {
        let json = issue_to_json(&stale_pin_finding());
        assert_eq!(
            json["evidence"],
            json!([
                {
                    "role": "stale_pin",
                    "entity": "command_slice:shop/place@1",
                    "field": "command",
                    "target": "command:shop/place@1",
                    "occurrence": null,
                    "detail": null,
                },
                {
                    "role": "consumer",
                    "entity": "read_model_slice:shop/view@1",
                    "field": null,
                    "target": null,
                    "occurrence": {"storyboard": "storyboard:shop/checkout@1", "position": 3},
                    "detail": null,
                },
            ])
        );
        assert_eq!(
            issue_to_json(&finding("X"))["evidence"],
            json!([]),
            "a finding without evidence still names the key"
        );
    }

    #[test]
    fn issue_json_carries_acknowledged_state() {
        let mut issue = finding("DECLARED");
        issue.acknowledged = true;
        assert_eq!(issue_to_json(&issue)["acknowledged"], json!(true));
        issue.acknowledged = false;
        assert_eq!(issue_to_json(&issue)["acknowledged"], json!(false));
    }

    #[test]
    fn format_issue_renders_one_line_per_cause() {
        let rendered = format_issue(&stale_pin_finding());
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(
            lines[1..],
            [
                "    stale_pin command_slice:shop/place@1.command -> command:shop/place@1",
                "    consumer read_model_slice:shop/view@1 (storyboard:shop/checkout@1 #3)",
            ]
        );
    }

    fn finding(code: &str) -> pb::ValidationIssue {
        pb::ValidationIssue {
            severity: pb::validation_issue::Severity::Warning as i32,
            code: code.into(),
            ..Default::default()
        }
    }

    #[test]
    fn issues_by_op_tags_put_and_delete_findings_and_skips_clean_ops() {
        use pb::batch_mutate_op_result::Result as OpResult;
        let results = vec![
            pb::BatchMutateOpResult {
                result: Some(OpResult::Put(pb::PutEntityResponse {
                    validation: vec![finding("REALIZES_MIXED_CLASSIFICATIONS")],
                    ..Default::default()
                })),
            },
            pb::BatchMutateOpResult {
                result: Some(OpResult::Put(pb::PutEntityResponse::default())),
            },
            pb::BatchMutateOpResult {
                result: Some(OpResult::Delete(pb::DeleteEntityResponse {
                    validation: vec![finding("REALIZES_DANGLING")],
                    ..Default::default()
                })),
            },
            pb::BatchMutateOpResult { result: None },
        ];
        let labels = vec![
            "bounded_context:shop/shop@1".to_string(),
            "event:shop/order.placed@1".to_string(),
            "subdomain:acme/ordering@1".to_string(),
        ];

        let grouped = issues_by_op(&results, &labels);

        let tagged: Vec<(usize, &str, &str)> = grouped
            .iter()
            .flat_map(|o| {
                o.issues
                    .iter()
                    .map(move |i| (o.op_index, o.op_entity.as_str(), i.code.as_str()))
            })
            .collect();
        assert_eq!(
            tagged,
            vec![
                (
                    0,
                    "bounded_context:shop/shop@1",
                    "REALIZES_MIXED_CLASSIFICATIONS"
                ),
                (2, "subdomain:acme/ordering@1", "REALIZES_DANGLING"),
            ]
        );
    }

    #[test]
    fn change_assessment_json_names_codes_without_enum_prefixes() {
        use pb::change_assessment::{Reason, Verdict};
        let assessment = pb::ChangeAssessment {
            verdict: Verdict::NeedsReview as i32,
            reasons: vec![Reason::FindingsIntroduced as i32],
            binding: Some(pb::AssessmentBinding {
                branch: "feature".into(),
                entries: vec![pb::AssessmentPin {
                    r#ref: Some(pb::EntityRef {
                        kind: pb::EntityKind::Event as i32,
                        id: Some(pb::Id {
                            namespace: "shop".into(),
                            slug: "order.placed".into(),
                            version: 1,
                        }),
                    }),
                    baseline_etag: "7".into(),
                }],
                scope: "*".into(),
                ..Default::default()
            }),
        };

        let body = change_assessment_to_json(&assessment);

        assert_eq!(body["verdict"], "needs_review");
        assert_eq!(body["reasons"], json!(["findings_introduced"]));
        assert_eq!(body["binding"]["branch"], "feature");
        assert_eq!(
            body["binding"]["entries"][0],
            json!({"ref": "event:shop/order.placed@1", "baseline_etag": "7"})
        );
    }
}
