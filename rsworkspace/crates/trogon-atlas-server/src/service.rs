#[path = "channel_messages.rs"]
mod channel_messages;
#[path = "glossary.rs"]
mod glossary;
#[path = "source_integration.rs"]
mod source_integration;
#[path = "term_domains.rs"]
mod term_domains;

#[path = "architecture_admission.rs"]
mod architecture_admission;
#[path = "backing_report.rs"]
mod backing_report;
#[path = "business_admission.rs"]
mod business_admission;
#[cfg(test)]
#[path = "business_reference_identity_test.rs"]
mod business_reference_identity_test;
#[path = "data_product_events.rs"]
mod data_product_events;
#[path = "data_product_inspection.rs"]
mod data_product_inspection;
#[path = "invariant_admission.rs"]
mod invariant_admission;
use invariant_admission::InvariantScope;
#[path = "decision_document_queries.rs"]
mod decision_document_queries;
#[path = "decision_log_queries.rs"]
mod decision_log_queries;
#[path = "design_topology_queries.rs"]
mod design_topology_queries;
#[path = "human_interaction_queries.rs"]
mod human_interaction_queries;
#[path = "reference_history.rs"]
mod reference_history;
#[path = "responsibility_queries.rs"]
mod responsibility_queries;
#[cfg(test)]
#[path = "source_business_bypass_test.rs"]
mod source_business_bypass_test;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    pin::Pin,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
};

use time::OffsetDateTime;
use tokio_stream::{wrappers::ReceiverStream, Stream};
use tonic::{Request, Response, Status};
use trogon_atlas_core::{
    attested_bundle::{self, UnresolvedCause},
    operation_id::{operation_claim_key, validate_operation_id},
    timestamp::{format_utc, parse_rfc3339, TimestampPrecision},
    NamespaceId, NamespaceName, OwnerId, WriterRole,
};
use trogon_atlas_proto as pb;
use trogon_atlas_semconv::semconv::attribute;
use trogon_atlas_store::{
    store::{
        ChangeRecord, ListFilter, MutationOp, MutationOutcome, OperationRecord, OperationStatus,
        WriterStatus,
    },
    ChangeKind, ChangesetOp, ChangesetPage, ChangesetRecord, ChangesetRef, ChangesetScope,
    ChangesetValidation, EntityIdentity, EntityRevisionRecord, LandingApproval, NamespaceTenure,
    ProtectionReason, ProtectionRecord, ProtectionRevision, ProtectionState, ProtectionUnknown,
    RevisionPage, Store, StoredEntity, StoredProtection, UnvalidatedReason, WriteContext,
};

use crate::{
    analysis,
    approval::{ApprovalGrant, ApprovalPolicy, Claimed},
    as_of, consequence,
    conv::{
        entity_id, entity_kind, kind_from_i32, require_id, store_err, validate_branch_name,
        validate_entity_content,
    },
    diff,
    git_mirror::{self, GitMirror, MirrorAuthor, MirrorBatch, MirrorChange},
    graph, latent_couplings,
    llm_analysis::LlmAnalyzer,
    metrics::ServerMetrics,
    operation_receipts,
    ownership::{
        Lens, NamespaceAuthorizer, NamespaceDirectory, RegistryAuthorizer, Visibility,
        WriteVerdict, DEFAULT_OWNER,
    },
    scope::{BaselineProtection, OutOfScope, WriteTargets},
    validation,
};

/// Whether a write that clears authorization goes on to persist anything.
///
/// Authorization is identical either way. The distinction exists because
/// clearing it can itself persist state: the first authorized write into an
/// unregistered namespace claims it. A dry run must not.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteEffect {
    Persist,
    DryRun,
}

impl WriteEffect {
    fn of(dry_run: bool) -> Self {
        if dry_run {
            Self::DryRun
        } else {
            Self::Persist
        }
    }
}

#[derive(Clone, Copy)]
enum ReferenceIndexPurpose {
    Discovery,
    CompleteReferrers,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeleteReportCoverage {
    Complete,
    SnapshotTruncated,
    VisibleResourceBudget,
}

struct DeleteReportingIndex {
    index: Arc<graph::ReverseIndex>,
    coverage: DeleteReportCoverage,
    emitted: usize,
}

impl DeleteReportingIndex {
    fn incomplete(&self) -> bool {
        self.coverage != DeleteReportCoverage::Complete
    }

    fn take_referrers(
        &mut self,
        kind: pb::EntityKind,
        id: &pb::Id,
    ) -> Result<Vec<pb::Reference>, Status> {
        let references = self.index.incoming(kind, id);
        let remaining = 4_096 - self.emitted;
        if references.len() > remaining
            && self.coverage != DeleteReportCoverage::VisibleResourceBudget
        {
            return Err(Status::resource_exhausted(
                "delete report output budget exceeded",
            ));
        }
        let result: Vec<_> = references.iter().take(remaining).cloned().collect();
        self.emitted += result.len();
        Ok(result)
    }
}

impl ReferenceIndexPurpose {
    fn check(self, index: &graph::ReverseIndex) -> Result<(), Status> {
        match self {
            Self::Discovery => index.check_discovery_budget(),
            Self::CompleteReferrers => Ok(()),
        }
    }

    fn build(self, all: &[StoredEntity]) -> Result<Arc<graph::ReverseIndex>, Status> {
        Ok(Arc::new(match self {
            Self::Discovery => graph::ReverseIndex::build_discovery(all)?,
            Self::CompleteReferrers => graph::ReverseIndex::build(all)?,
        }))
    }
}

pub const MAX_PROJECTION_ENTITIES: usize = 5000;

/// Core of `get_latest_version`, parameterized on the entity cap so the
/// truncation boundary can be exercised with a far smaller entity count in
/// tests than production's `MAX_PROJECTION_ENTITIES`.
///
/// An empty `namespace` means every namespace the caller may see, not every
/// namespace that exists: the cap is applied by the store before the result
/// is sorted, so a bound caller's own visible namespaces must be the ones
/// handed to `store.list`, never `""` (every tenant's). Otherwise another
/// tenant's entities can exhaust the cap before the caller's own entity is
/// ever reached, and visibility would be consulted too late to matter.
///
/// The store is also asked for `slug` alone, so the cap bounds how many
/// namespaces' identities of that one slug may be listed, never whether an
/// identity named exactly is found among its namespace's other identities.
pub async fn get_latest_version_with_cap(
    store: &Arc<dyn Store>,
    lens: &Lens,
    kind: pb::EntityKind,
    namespace: &str,
    slug: &str,
    cap: usize,
    branch: Option<&str>,
) -> Result<Option<pb::Entity>, Status> {
    if !namespace.is_empty() && !lens.admits(namespace) {
        return Ok(None);
    }
    let namespaces: Vec<String> = if namespace.is_empty() {
        match lens {
            Lens::Everything => vec![String::new()],
            Lens::Only(visible) => {
                if visible.is_empty() {
                    return Ok(None);
                }
                visible.iter().map(|id| id.as_str().to_owned()).collect()
            }
        }
    } else {
        vec![namespace.to_string()]
    };
    let kinds = [kind];
    let all = store
        .list(
            ListFilter {
                kinds: &kinds,
                namespaces: &namespaces,
                slug: Some(slug),
                latest_versions_only: true,
            },
            Some(cap),
            branch,
        )
        .await
        .map_err(store_err)?;
    Ok(all
        .into_iter()
        .find(|s| {
            matches!(entity_id(&s.entity), Ok(id)
                if id.slug == slug && lens.admits(&id.namespace))
        })
        .map(|s| s.entity))
}

/// Hard ceiling on `batch_mutate.ops.len()`. A single batch is held in
/// memory and serialized through the global mutation lock, so an unbounded
/// request starves every other writer. 1024 is well above the largest seed
/// fixture (~150 ops) and small enough to bound worst-case latency.
pub const MAX_BATCH_OPS: usize = 1024;

/// How many protection lookups one write keeps in flight at once.
const PROTECTION_LOOKUP_CONCURRENCY: usize = 32;

/// Limits advertised in `GetServerInfo`. Defining them as consts ensures the
/// values in the response and the enforcement in each handler cannot drift.
pub const ADVERTISED_MAX_PAGE_SIZE: i32 = 500;
pub const ADVERTISED_DEFAULT_PAGE_SIZE: i32 = 100;
pub const ADVERTISED_MAX_IMPACT_DEPTH: u32 = 16;
pub const ADVERTISED_MAX_BATCH_GET_KEYS: usize = 500;
pub const ADVERTISED_MAX_CHANGE_FEED_PAGE: i32 = 500;
/// How long a settled operation receipt stays readable through
/// `GetOperation`. Must match `trogon_atlas_store::nats::DEFAULT_OPERATIONS_RETENTION`
/// (7 days): this is what the server advertises, that is what the backend
/// actually enforces, and the two must not drift.
pub const ADVERTISED_OPERATION_RETENTION_SECONDS: u32 = 604_800;
/// Maximum number of additional store pages fetched during a scoped
/// `ListChanges` call when all records in the initial page are filtered out.
/// Bounds the worst-case latency of a single RPC when the change feed contains
/// long runs of out-of-scope records.
pub const LIST_CHANGES_MAX_LOOKAHEAD: usize = 8;

/// Same bound as `LIST_CHANGES_MAX_LOOKAHEAD`, for a bound caller's scoped
/// `ListChangesets` page.
pub const LIST_CHANGESETS_MAX_LOOKAHEAD: usize = 8;

/// Default and maximum page sizes for `ListChangesets`.
const CHANGESETS_DEFAULT_PAGE_SIZE: i32 = 50;
const CHANGESETS_MAX_PAGE_SIZE: i32 = 500;

/// How many baseline changesets `DiffBranch` will enumerate behind a
/// branch's fork point before giving up and setting `behind_truncated`.
///
/// A branch that far behind has one useful answer ("very"), and the review
/// surface should not turn into an unbounded history dump.
const BRANCH_BEHIND_CAP: usize = 100;

/// Principal name used when a request carries no authenticated identity,
/// which happens only when the auth layer is switched off entirely. It is a
/// label for logs and for relationship subjects, never a grant: an
/// unauthenticated request is unbound, so it never reaches an authorizer that
/// would look this up.
const UNAUTHENTICATED_PRINCIPAL: &str = "unauthenticated";

/// The changeset one mutation RPC's writes belong to.
///
/// Minted once at the top of the handler, threaded into every store call the
/// handler makes (so each resulting change event carries the same
/// `changeset_id`), and appended to the durable changeset log once the writes
/// commit. One `PutEntity` is one changeset; so is one 40-op `BatchMutate`,
/// and so is a `MergeBranch` that lands twelve entities.
///
/// The author is the authenticated principal, taken from the same
/// already-principal-bound path the git mirror uses. It is never
/// caller-supplied.
struct PendingChangeset {
    /// UUIDv7: lexicographic order is chronological order, which is what
    /// makes paging the log by id work.
    id: String,
    author: String,
    /// Name of the RPC, for the durable record.
    rpc: &'static str,
    /// Branch the mutation applies to. `None` = baseline.
    branch: Option<String>,
    /// Entities the mutation actually changed. A no-op write adds nothing,
    /// so an empty `ops` means there is nothing to record.
    ops: Vec<ChangesetOp>,
    /// The `operation_id` this mutation carried, if any. Denormalised onto
    /// the durable changeset; see `ChangesetRef::operation_id`.
    operation_id: Option<String>,
    /// The operation receipt's claim key, if one was claimed for this
    /// mutation. Threaded onto `WriteContext::operation_key` so a crash
    /// that interrupts this write still leaves `nats_journal`'s recovery
    /// pass a way to find and settle the claim it left pending.
    operation_key: Option<String>,
    validation: ChangesetValidation,
    /// How a landing that needed approval was let through.
    approval: Option<LandingApproval>,
    /// The receipt settles only after work that follows the store write;
    /// see `WriteContext::with_deferred_settlement`.
    settlement_deferred: bool,
}

impl PendingChangeset {
    fn mint(rpc: &'static str, author: &MirrorAuthor, branch: Option<&str>) -> Self {
        Self {
            id: uuid::Uuid::now_v7().to_string(),
            author: author.name.clone(),
            rpc,
            branch: branch.map(str::to_owned),
            ops: Vec::new(),
            operation_id: None,
            operation_key: None,
            validation: ChangesetValidation::Unvalidated(UnvalidatedReason::NoDeclaredCoverage),
            approval: None,
            settlement_deferred: false,
        }
    }

    /// Record what validation the write declared. Only paths that report
    /// coverage call this; every other changeset stays unvalidated.
    fn validated_by<'a>(
        &mut self,
        coverage: &pb::ValidationCoverage,
        issues: impl IntoIterator<Item = &'a pb::ValidationIssue>,
    ) {
        self.validation = crate::changeset_receipt::receipt(coverage, issues);
    }

    /// Attach the `operation_id` this mutation carried, so it ends up on
    /// the durable changeset.
    #[must_use]
    fn with_operation_id(mut self, operation_id: Option<&str>) -> Self {
        self.operation_id = operation_id.map(str::to_owned);
        self
    }

    /// Attach the operation receipt's claim key, so crash recovery can find
    /// and settle it. Only meaningful once a claim has actually been made;
    /// see `operation_receipts::claim`.
    #[must_use]
    fn with_operation_key(mut self, operation_key: Option<&str>) -> Self {
        self.operation_key = operation_key.map(str::to_owned);
        self
    }

    #[must_use]
    fn let_through(mut self, approval: Option<LandingApproval>) -> Self {
        self.approval = approval;
        self
    }

    #[must_use]
    fn deferring_settlement(mut self, deferred: bool) -> Self {
        self.settlement_deferred = deferred;
        self
    }

    /// Write context for every store call this RPC makes: the branch scope
    /// plus the attribution.
    fn write_ctx(&self) -> WriteContext<'_> {
        let ctx = WriteContext::scoped(self.branch.as_deref()).attributed(ChangesetRef {
            id: &self.id,
            author: &self.author,
            rpc: self.rpc,
            operation_id: self.operation_id.as_deref(),
            approval: self.approval.as_ref(),
        });
        let ctx = match self.operation_key.as_deref() {
            Some(key) => ctx.with_operation_key(key),
            None => ctx,
        };
        if self.settlement_deferred {
            ctx.with_deferred_settlement()
        } else {
            ctx
        }
    }

    fn record_put(&mut self, kind: pb::EntityKind, id: &pb::Id) {
        self.record(ChangeKind::Put, kind, id);
    }

    fn record_delete(&mut self, kind: pb::EntityKind, id: &pb::Id) {
        self.record(ChangeKind::Delete, kind, id);
    }

    fn record(&mut self, change: ChangeKind, kind: pb::EntityKind, id: &pb::Id) {
        self.ops.push(ChangesetOp {
            kind: change,
            entity_ref: pb::EntityRef {
                kind: kind as i32,
                id: Some(id.clone()),
            },
        });
    }

    /// Accumulate the ops a `batch_apply` actually landed, in input order.
    /// `Noop` outcomes contribute nothing: nothing changed, so there is
    /// nothing to attribute.
    fn record_batch(&mut self, metas: &[OpMetaLike], outcomes: &[MutationOutcome]) {
        for (meta, outcome) in metas.iter().zip(outcomes.iter()) {
            match outcome {
                MutationOutcome::Wrote { .. } => self.record_put(meta.kind, &meta.id),
                MutationOutcome::Deleted => self.record_delete(meta.kind, &meta.id),
                MutationOutcome::Noop { .. } => {}
            }
        }
    }

    fn record_protection(&mut self, change: ChangeKind, identity: &EntityIdentity, version: u64) {
        let id = pb::Id {
            namespace: identity.namespace().to_owned(),
            slug: identity.slug().to_owned(),
            version,
        };
        self.record(change, identity.kind(), &id);
    }

    fn into_record(self, message: String) -> ChangesetRecord {
        ChangesetRecord {
            id: self.id,
            author: self.author,
            at: format_utc(OffsetDateTime::now_utc(), TimestampPrecision::Milliseconds),
            message,
            rpc: self.rpc.into(),
            branch: self.branch,
            ops: self.ops,
            operation_id: self.operation_id,
            validation: self.validation,
            approval: self.approval,
        }
    }
}

/// The cached baseline view and whether the load that produced it hit the
/// entity cap. Kept together so readers never see one load's entities with
/// another load's truncation flag.
#[derive(Clone)]
struct BaselineSnapshot {
    entities: Arc<Vec<StoredEntity>>,
    truncated: bool,
    boundary_writer: Option<WriterStatus>,
}

/// One owner's filtered view, remembered together with the lens that
/// filtered it and the baseline it was filtered from.
///
/// The baseline is part of the key because a caller holding one baseline
/// must never be handed a view filtered from another: a reader comparing the
/// two would treat entities that only exist in the newer load as hidden or
/// missing ones as absent.
#[derive(Clone)]
struct OwnerView {
    lens: Lens,
    source: Arc<Vec<StoredEntity>>,
    entities: Arc<Vec<StoredEntity>>,
}

impl OwnerView {
    fn serves(
        &self,
        lens: &Lens,
        source: &Arc<Vec<StoredEntity>>,
    ) -> Option<Arc<Vec<StoredEntity>>> {
        (&self.lens == lens && Arc::ptr_eq(&self.source, source)).then(|| self.entities.clone())
    }
}

type OwnerSnapshotCache = tokio::sync::RwLock<HashMap<OwnerId, OwnerView>>;

/// The caller's view of baseline as of an older changeset. `truncated` is
/// the cap flag of the baseline load the rewind started from; `incomplete`
/// is set when keys the rewind needed were left unfetched.
struct AsOfView {
    entities: Arc<Vec<StoredEntity>>,
    truncated: bool,
    incomplete: bool,
    /// Whether the baseline load holds every changeset up to the target,
    /// as [`cached_boundary_verified`] decides it for the load.
    boundary_verified: bool,
}

/// The identity a protection RPC names. A kind, namespace and slug the
/// store would never accept for an entity cannot be protected either.
fn identity_from_request(kind: i32, namespace: &str, slug: &str) -> Result<EntityIdentity, Status> {
    let kind = kind_from_i32(kind, "kind")?;
    let id = pb::Id {
        namespace: namespace.to_owned(),
        slug: slug.to_owned(),
        version: 0,
    };
    crate::conv::validate_id_component("namespace", &id.namespace)?;
    crate::conv::validate_id_component("slug", &id.slug)?;
    EntityIdentity::of(kind, &id)
        .ok_or_else(|| Status::invalid_argument("kind, namespace and slug are required"))
}

pub struct AtlasServiceImpl {
    pub store: Arc<dyn Store>,
    artifacts: Option<Arc<crate::artifacts::ArtifactService>>,
    pub git_mirror: Option<Arc<GitMirror>>,
    pub llm_analyzer: Option<Arc<LlmAnalyzer>>,
    pub jev_analyzer: Option<Arc<crate::jev::JevAnalyzer>>,
    /// Serializes mutations within this process so batch apply (and its
    /// dry-run apply+rollback) can never interleave with other writers.
    /// Cross-instance atomicity still requires a single writer deployment.
    mutation_lock: tokio::sync::Mutex<()>,
    _source_retention_task: Option<source_integration::RetentionTask>,
    search_index: Arc<crate::search::SearchIndex>,
    search_ready: Arc<AtomicBool>,
    /// Indexes built for branch searches, keyed by branch and by a hash of
    /// the merged view they were built from. Branch writes never reach
    /// `search_index`, so a branch query must search something built from
    /// the merged view; without this cache it built one per request and
    /// threw it away. See `crate::search::BranchIndexCache`.
    branch_search_cache: Arc<crate::search::BranchIndexCache>,
    /// Same cache type, reused for a bound caller's own isolated index
    /// (keyed by owner rather than by branch). `search_index` spans every
    /// namespace, so its BM25 statistics (term document frequency, average
    /// document length) are shaped by every tenant's content; searching it
    /// directly would let an owner's result scores shift with another
    /// tenant's writes, which is itself a cross-tenant leak even though no
    /// other tenant's documents are ever returned. A bound caller is
    /// instead searched against an index built fresh from its own
    /// `snapshot`, so its statistics -- and therefore its scores -- depend
    /// only on what it can see.
    owner_search_cache: Arc<crate::search::BranchIndexCache>,
    /// In-process read-snapshot cache. Read RPCs that ask for "every
    /// stored entity" share the same `Arc<Vec<_>>` between calls so a
    /// burst of queries does not turn into a burst of full store scans
    /// (which is N `JetStream` KV list-scans for `NatsStore`, the killer at scale).
    ///
    /// Invalidated by every successful mutation through `invalidate_snapshot`.
    /// Other writers (different process) bypass this cache and may leave
    /// it stale until a local mutation refreshes it: single-writer
    /// deployments are the assumed posture (see `mutation_lock` above).
    ///
    /// Uses `tokio::sync::RwLock` so reads and writes are async-aware and
    /// cannot block the runtime (`parking_lot::RwLock` would block the thread).
    snapshot_cache: tokio::sync::RwLock<Option<BaselineSnapshot>>,
    snapshot_generation: AtomicU64,
    namespace_generation: AtomicU64,
    glossary_namespace_marker: tokio::sync::Mutex<Option<trogon_atlas_store::StoreNamespaceMarker>>,
    /// Entity cap of the baseline snapshot load.
    snapshot_cap: usize,
    /// Cached `ReverseIndex` co-located with the snapshot. Invalidated in
    /// lockstep with `snapshot_cache` so reference queries do not rebuild
    /// the index from the full snapshot on every call.
    reverse_index_cache: tokio::sync::RwLock<Option<Arc<graph::ReverseIndex>>>,
    /// Single-flight guard around the snapshot cache miss path. Without
    /// this, two concurrent readers that both see `None` would each
    /// trigger a full `load_all` (a `JetStream` KV list scan on NATS, the
    /// dominant read-path cost). The mutex serializes the *miss* path
    /// only; cache *hits* still go through the lock-free read path.
    snapshot_load_lock: tokio::sync::Mutex<()>,
    /// Counts RPCs currently executing. Drives the graceful-shutdown
    /// drain in `main.rs` -- drop on `Drop` of `RequestGuard`. Snapshot
    /// cache hit/miss counts go through the metrics recorder
    /// (`ServerMetrics::record_snapshot_cache_hit/miss`); we deliberately do not keep
    /// a duplicate atomic here.
    pub inflight_requests: Arc<std::sync::atomic::AtomicI64>,
    /// Counts active `StreamChanges` subscribers. Capped at
    /// `MAX_STREAM_CHANGES_SUBSCRIBERS`; new streams are rejected with
    /// `resource_exhausted` when the ceiling is reached. Decremented via
    /// RAII guard (`StreamChangesGuard`) when any stream ends.
    stream_changes_count: Arc<std::sync::atomic::AtomicUsize>,
    /// Mints and resolves the opaque cursor `ListChanges`' unscoped poll
    /// falls back to when its bounded lookahead advances past a run of
    /// records a bound caller cannot see. See `change_cursor` for why a raw
    /// sequence number cannot be handed back in that case.
    change_cursor_seal: Arc<crate::change_cursor::ChangeCursorSeal>,
    /// The key `ExportAttestedModel` signs bundles with. `None` seals them
    /// unsigned.
    attested_signing_key: Option<crate::attested_signing::SigningKeySource>,
    /// Which namespaces refuse direct baseline writes. Mutating RPCs
    /// (`PutEntity`, `DeleteEntity`, `BatchMutate`, `RetargetReferences`,
    /// `DeleteByQuery`) reject a request that carries no
    /// `x-trogon-atlas-branch` context and lands in a protected namespace,
    /// unless the caller is an Admin principal. Enforced by the single
    /// `authorize_write` helper (see `docs/explanation/branching.md`,
    /// "Baseline protection"). Defaults to `Off`, matching the behavior
    /// before protection existed.
    baseline_protection: BaselineProtection,
    /// Which decision records reach baseline only through a merge an
    /// approver signed off. Every baseline write route consults it, and
    /// `MergeBranch` is the only one that can satisfy it.
    approval: ApprovalPolicy,
    /// Cached view of the namespace registry: which namespace belongs to
    /// which owner, and which human name resolves to which id.
    ///
    /// The registry is the source of truth for a namespace's *existence* and
    /// naming regardless of who decides visibility, which is why this stays
    /// here rather than moving behind `authorizer`.
    directory: Arc<NamespaceDirectory>,
    /// Who decides whether a caller may see or write a namespace.
    ///
    /// Defaults to [`RegistryAuthorizer`], which answers from `directory` and
    /// is the behaviour ownership shipped with. Swapping in
    /// [`crate::spicedb::SpiceDbAuthorizer`] moves that one decision to
    /// SpiceDB and changes nothing else.
    authorizer: Arc<dyn NamespaceAuthorizer>,
    type_libraries: crate::type_libraries::TypeLibraryGate,
    invariants: invariant_admission::InvariantState,
    /// Per-owner projections of the baseline snapshot.
    ///
    /// Filtering is O(entities) and would otherwise run on every request of
    /// every scoped caller. Keyed by owner rather than by principal because
    /// visibility is a property of the owner, so two tokens under one tenant
    /// share the work. Invalidated in lockstep with `snapshot_cache`, and
    /// additionally whenever the registry changes: moving a namespace changes
    /// which entities an owner may see without changing any entity.
    ///
    /// The cached [`Lens`] is stored beside the entities and checked on every
    /// hit, because those two invalidations only cover the changes this
    /// process performs. An owner's view can also change from outside it: a
    /// grant written directly against SpiceDB, which
    /// `docs/explanation/authorization.md` says is how sharing is expressed
    /// and which this server never sees, or a registry move served by another
    /// replica. Keyed by owner alone, a revocation of either kind left the
    /// old entities being served indefinitely, since the fresh lens was never
    /// consulted on a hit. Comparing the lens costs one set comparison and
    /// makes the entry valid exactly as long as the decision behind it.
    owner_snapshot_cache: OwnerSnapshotCache,
    /// Per-owner reverse indexes, co-located with `owner_snapshot_cache` for
    /// the same reason `reverse_index_cache` sits beside `snapshot_cache`,
    /// and lens-keyed for the same reason.
    owner_reverse_index_cache:
        tokio::sync::RwLock<HashMap<OwnerId, (Lens, Arc<graph::ReverseIndex>)>>,
    metrics: ServerMetrics,
}

fn namespace_record_to_proto(record: &trogon_atlas_store::NamespaceRecord) -> pb::NamespaceRecord {
    pb::NamespaceRecord {
        id: record.id.to_string(),
        name: record.name.to_string(),
        parent: record.parent.to_string(),
        created_at: record.created_at.clone(),
        created_by: record.created_by.clone(),
        provisional_branch: record.tenure.branch().unwrap_or_default().to_owned(),
    }
}

/// Hard ceiling on concurrent `StreamChanges` subscribers. Each subscriber
/// holds a broadcast receiver and a spawned task; unbounded growth would
/// exhaust both goroutine stacks and broadcast buffer memory.
pub const MAX_STREAM_CHANGES_SUBSCRIBERS: usize = 500;

struct StreamChangesGuard(Arc<std::sync::atomic::AtomicUsize>);

impl Drop for StreamChangesGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

// Decode the LifecycleAnnotation status from an entity's metadata, returning
// None when the entity has no annotation. The returned string is already
// lowercased and trimmed. Malformed Any payloads are treated as absent.
fn entity_lifecycle_status(entity: &pb::Entity) -> Option<String> {
    let metadata = crate::validation::entity_metadata(entity);
    for any in metadata {
        if !crate::annotation_type::BuiltinAnnotation::LIFECYCLE.matches(any) {
            continue;
        }
        if let Ok(ann) = <pb::LifecycleAnnotation as prost::Message>::decode(any.value.as_slice()) {
            return Some(ann.status.trim().to_lowercase());
        }
        return None;
    }
    None
}

// Returns true when entity passes the lifecycle filter composed from the two
// repeated fields. Empty status_in and empty status_not_in both match all
// entities. status_key is already lowercased and trimmed, or "" for no
// annotation.
fn passes_lifecycle_filter(
    status_key: &str,
    status_in: &[String],
    status_not_in: &[String],
) -> bool {
    if !status_in.is_empty() {
        let normalized: bool = status_in
            .iter()
            .any(|v| v.trim().to_lowercase() == status_key);
        if !normalized {
            return false;
        }
    }
    if !status_not_in.is_empty() {
        let excluded: bool = status_not_in
            .iter()
            .any(|v| v.trim().to_lowercase() == status_key);
        if excluded {
            return false;
        }
    }
    true
}

impl AtlasServiceImpl {
    pub fn try_new(store: Arc<dyn Store>, metrics: ServerMetrics) -> anyhow::Result<Self> {
        Self::try_new_with_directory(store, Arc::new(NamespaceDirectory::new()), metrics)
    }

    /// As [`Self::try_new`], but with the registry cache supplied by the
    /// caller, which is how the freshness bound gets configured.
    pub fn try_new_with_directory(
        store: Arc<dyn Store>,
        directory: Arc<NamespaceDirectory>,
        metrics: ServerMetrics,
    ) -> anyhow::Result<Self> {
        let store_for_authorizer = store.clone();
        let search_index = Arc::new(
            crate::search::SearchIndex::new()
                .map_err(|e| anyhow::anyhow!("initializing in-RAM search index: {e}"))?,
        );
        let source_retention_task = source_integration::spawn_retention_sweep(store.clone());
        Ok(Self {
            store,
            artifacts: None,
            git_mirror: None,
            llm_analyzer: None,
            jev_analyzer: None,
            mutation_lock: tokio::sync::Mutex::new(()),
            _source_retention_task: source_retention_task,
            search_index,
            search_ready: Arc::new(AtomicBool::new(false)),
            branch_search_cache: Arc::new(crate::search::BranchIndexCache::default()),
            owner_search_cache: Arc::new(crate::search::BranchIndexCache::default()),
            snapshot_cache: tokio::sync::RwLock::new(None),
            snapshot_generation: AtomicU64::new(0),
            namespace_generation: AtomicU64::new(0),
            glossary_namespace_marker: tokio::sync::Mutex::new(None),
            snapshot_cap: MAX_PROJECTION_ENTITIES,
            reverse_index_cache: tokio::sync::RwLock::new(None),
            snapshot_load_lock: tokio::sync::Mutex::new(()),
            inflight_requests: Arc::new(std::sync::atomic::AtomicI64::new(0)),
            stream_changes_count: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            change_cursor_seal: Arc::new(crate::change_cursor::ChangeCursorSeal::new(
                &crate::change_cursor::ChangeCursorKey::generate(),
            )),
            attested_signing_key: None,
            baseline_protection: BaselineProtection::Off,
            approval: ApprovalPolicy::default(),
            directory: directory.clone(),
            authorizer: Arc::new(RegistryAuthorizer::new(directory, store_for_authorizer)),
            type_libraries: crate::type_libraries::TypeLibraryGate::default(),
            invariants: invariant_admission::InvariantState::default(),
            owner_snapshot_cache: tokio::sync::RwLock::new(HashMap::new()),
            owner_reverse_index_cache: tokio::sync::RwLock::new(HashMap::new()),
            metrics,
        })
    }

    /// Returns a read snapshot of every stored entity. Cached in process,
    /// invalidated on every local mutation. Each call returns a fresh
    /// `Vec` cloned from the cached `Arc`, the cost we pay to keep the
    /// existing `&[StoredEntity]` consumer signatures untouched. The
    /// clone is dwarfed by the store-list call we used to issue per RPC.
    /// Returns the cached store snapshot as a shared `Arc<Vec<StoredEntity>>`.
    /// All downstream consumers accept `&[StoredEntity]`; pass via
    /// `all.as_slice()` or `&all[..]`. The Arc is shared across concurrent
    /// callers: refcount bumps replace the previous per-RPC Vec clone
    /// (~15 MB at 1500 entities × ~10 KB), which was the dominant
    /// allocation cost on the read path.
    async fn baseline_snapshot(&self) -> Result<Arc<Vec<StoredEntity>>, Status> {
        Ok(self.baseline_snapshot_with_truncation().await?.entities)
    }

    /// [`baseline_snapshot`](Self::baseline_snapshot) together with the
    /// truncation flag of the very load that produced it, so a concurrent
    /// rebuild can never pair one load's entities with another's flag.
    async fn baseline_snapshot_with_truncation(&self) -> Result<BaselineSnapshot, Status> {
        if let Some(snap) = self.snapshot_cache.read().await.clone() {
            self.metrics.record_snapshot_cache_hit();
            return Ok(snap);
        }
        self.metrics.record_snapshot_cache_miss();
        // Single-flight: only one task issues the load; the rest wait on
        // the mutex and re-check the cache when they acquire it.
        let _load_guard = self.snapshot_load_lock.lock().await;
        if let Some(snap) = self.snapshot_cache.read().await.clone() {
            return Ok(snap);
        }
        let generation = self.snapshot_generation.load(Ordering::Acquire);
        // Instrument the async load with a span. Using `.instrument()` keeps
        // the span active across the await without holding an `EnteredSpan`
        // guard (which is `!Send`) across the suspension point.
        let writer_before = self.store.writer_status();
        let result = {
            use tracing::Instrument as _;
            graph::load_all_with_cap(&self.store, self.snapshot_cap, None)
                .instrument(tracing::info_span!("snapshot_rebuild"))
                .await?
        };
        let writer_after = self.store.writer_status();
        let snap = BaselineSnapshot {
            entities: Arc::new(result.entities),
            truncated: result.truncated,
            boundary_writer: snapshot_boundary_writer(
                &writer_before,
                &writer_after,
                self.store.is_writer(),
            ),
        };
        let mut cache = self.snapshot_cache.write().await;
        if self.snapshot_generation.load(Ordering::Acquire) == generation {
            *cache = Some(snap.clone());
        }
        Ok(snap)
    }

    /// The caller's view of the store.
    ///
    /// [`Visibility::Everything`] hands back the shared baseline `Arc`
    /// untouched, so an unscoped deployment -- which is every deployment
    /// whose token registry predates ownership -- pays literally nothing for
    /// this indirection.
    async fn snapshot(&self, vis: &Visibility) -> Result<Arc<Vec<StoredEntity>>, Status> {
        let all = self.baseline_snapshot().await?;
        self.narrow_baseline(all, vis).await
    }

    /// Restrict a snapshot to what `vis` admits, memoized per owner.
    ///
    /// Filtering by namespace is sound only because a stored `Id.namespace`
    /// is a [`NamespaceId`] (see the `ownership` module docs). If it held a
    /// human name, two owners' `orders` namespaces would be indistinguishable
    /// here and this filter would be a coin flip.
    async fn narrow(
        &self,
        all: Arc<Vec<StoredEntity>>,
        vis: &Visibility,
    ) -> Result<Arc<Vec<StoredEntity>>, Status> {
        if vis.is_unrestricted() {
            return Ok(all);
        }
        let lens = self.lens(vis).await?;
        Ok(Self::apply_lens(&all, &lens))
    }

    fn apply_lens(all: &[StoredEntity], lens: &Lens) -> Arc<Vec<StoredEntity>> {
        let filtered: Vec<StoredEntity> = all
            .iter()
            .filter(|se| entity_id(&se.entity).is_ok_and(|id| lens.admits(&id.namespace)))
            .cloned()
            .collect();
        Arc::new(filtered)
    }

    /// [`narrow`](Self::narrow) for the baseline view only, with the result
    /// cached per owner. Branch views are not cached, matching
    /// `snapshot_for`'s treatment of the baseline cache.
    async fn narrow_baseline(
        &self,
        all: Arc<Vec<StoredEntity>>,
        vis: &Visibility,
    ) -> Result<Arc<Vec<StoredEntity>>, Status> {
        let Some(owner) = vis.owner() else {
            return Ok(all);
        };
        let lens = self.lens(vis).await?;
        if let Some(hit) = self
            .owner_snapshot_cache
            .read()
            .await
            .get(owner)
            .and_then(|view| view.serves(&lens, &all))
        {
            return Ok(hit);
        }
        let filtered = Self::apply_lens(&all, &lens);
        self.owner_snapshot_cache.write().await.insert(
            owner.clone(),
            OwnerView {
                lens,
                source: all,
                entities: filtered.clone(),
            },
        );
        Ok(filtered)
    }

    async fn model_binding_issues(
        &self,
        model: &pb::EventModel,
        all: &[StoredEntity],
        branch: Option<&str>,
        truncated: bool,
    ) -> Result<validation::BindingIssues, Status> {
        let members: HashSet<_> = validation::member_terms(model)
            .map(pb::IdKey::new)
            .collect();
        validation::BindingIssues::for_snapshot(
            &self.type_libraries,
            all,
            |id| {
                members
                    .contains(&pb::IdKey::new(id))
                    .then_some(crate::type_libraries::CompilerOutage::ReportUnchecked)
            },
            branch,
            truncated,
        )
        .await
    }

    /// The built-in types plus every live type library in `namespace`, so
    /// tenant payloads and annotations render as JSON instead of bytes.
    async fn transcode_pool(
        &self,
        namespace: &str,
        branch: Option<&str>,
    ) -> Result<trogon_atlas_core::transcode::TranscodePool, Status> {
        self.transcode_pool_after_changes(namespace, &Default::default(), branch)
            .await
    }

    async fn transcode_pool_after_changes(
        &self,
        namespace: &str,
        changes: &crate::type_libraries::TypeLibraryChanges,
        branch: Option<&str>,
    ) -> Result<trogon_atlas_core::transcode::TranscodePool, Status> {
        let files = self
            .type_libraries
            .tenant_files_after_changes(&*self.store, namespace, changes, branch)
            .await?;
        trogon_atlas_core::transcode::TranscodePool::builtin()
            .and_then(|pool| pool.with_files(files))
            .map_err(|e| Status::internal(format!("building type pool: {e}")))
    }

    /// The built-in types plus the type libraries of every namespace
    /// `entities` belong to, so an operation digest renders tenant payloads
    /// instead of failing on them. A library among `entities` replaces its
    /// live version, so payloads written with the library that declares their
    /// type digest the same way as once it is live.
    async fn digest_pool<'a>(
        &self,
        entities: impl IntoIterator<Item = &'a pb::Entity>,
        branch: Option<&str>,
    ) -> Result<trogon_atlas_core::transcode::TranscodePool, Status> {
        let entities: Vec<&pb::Entity> = entities.into_iter().collect();
        let namespaces: std::collections::BTreeSet<&str> = entities
            .iter()
            .copied()
            .filter_map(trogon_atlas_core::refs::entity_id)
            .map(|id| id.namespace.as_str())
            .collect();
        let pending: Vec<&pb::TypeLibrary> = entities
            .iter()
            .filter_map(|entity| match entity.kind.as_ref()? {
                pb::entity::Kind::TypeLibrary(library) => Some(library),
                _ => None,
            })
            .collect();
        let mut files: Vec<prost_types::FileDescriptorProto> = Vec::new();
        for namespace in namespaces {
            for file in self
                .type_libraries
                .tenant_files(&*self.store, namespace, &pending, branch)
                .await?
            {
                match files.iter().find(|known| known.name == file.name) {
                    Some(known) if *known == file => {}
                    Some(_) => {
                        return Err(Status::failed_precondition(
                            "type libraries of the written namespaces declare conflicting files",
                        ))
                    }
                    None => files.push(file),
                }
            }
        }
        trogon_atlas_core::transcode::TranscodePool::builtin()
            .and_then(|pool| pool.with_files(files))
            .map_err(|e| Status::internal(format!("building type pool: {e}")))
    }

    /// Branch-aware variant of `snapshot()`. When `branch` is `None`,
    /// delegates to the cached baseline `snapshot()` unchanged. When
    /// `branch` is `Some`, always issues a fresh load scoped to
    /// that branch's merged view and never touches `snapshot_cache` --
    /// caching a branch's merged view alongside the baseline cache would
    /// require per-branch cache keys and per-branch invalidation, which
    /// Phase 1 does not need given branches are expected to be small,
    /// short-lived overlays (see `docs/explanation/branching.md`).
    async fn snapshot_for(
        &self,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<Arc<Vec<StoredEntity>>, Status> {
        Ok(self.snapshot_with_truncation(branch, vis).await?.0)
    }

    /// A `ClassifyImpact` input read from the snapshot the answer uses.
    async fn impact_input(
        &self,
        snapshot: &[StoredEntity],
        truncated: bool,
        kind: pb::EntityKind,
        id: &pb::Id,
        branch: Option<&str>,
    ) -> Result<pb::Entity, Status> {
        let found = snapshot.iter().find(|stored| {
            entity_kind(&stored.entity).is_ok_and(|k| k == kind)
                && entity_id(&stored.entity).is_ok_and(|i| i == id)
        });
        match found {
            Some(stored) => Ok(stored.entity.clone()),
            None if truncated => match self.store.get(kind, id, branch).await {
                // The point read only distinguishes absence from cap omission. Its entity
                // content cannot participate in the snapshot-scoped classification.
                Ok(_) => Err(Status::failed_precondition(
                    "the bounded snapshot omitted a requested impact input",
                )),
                Err(trogon_atlas_store::error::StoreError::NotFound) => {
                    Err(Status::not_found(format!(
                        "{} not found",
                        trogon_atlas_store::key::entity_key(kind, id)
                    )))
                }
                Err(error) => Err(store_err(error)),
            },
            None => Err(Status::not_found(format!(
                "{} not found",
                trogon_atlas_store::key::entity_key(kind, id)
            ))),
        }
    }

    /// Strategic findings deleting `kind`/`id` would leave on the entities
    /// that remain. Empty for kinds outside the problem space and context map.
    async fn delete_strategic_findings(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<Vec<pb::ValidationIssue>, Status> {
        if !is_strategic_kind(kind) {
            return Ok(Vec::new());
        }
        let before = self.snapshot_for(branch, vis).await?;
        let after = world_after(&before, &[(kind, id, None)]);
        Ok(
            validation::strategic_issues_for_deletes(&[(kind, id.clone())], &before, &after, &[])
                .into_iter()
                .flatten()
                .collect(),
        )
    }

    /// The caller's view of baseline right after `changeset_id` landed.
    ///
    /// Every newer baseline changeset is undone from its revision rows. A
    /// key a newer changeset touched takes its value from those rows alone,
    /// so the cached snapshot only supplies keys that have not changed
    /// since. That holds only while the cache is at least as new as
    /// `changeset_id`: a replica's cache can predate it and keep a key's
    /// older value. `attest` refreshes the cache the way a current
    /// attested export does, and `boundary_verified` reports whether the
    /// load can be trusted to hold the target.
    async fn snapshot_as_of(
        &self,
        changeset_id: &str,
        vis: &Visibility,
        principal: Option<&crate::auth::Principal>,
        root: (pb::EntityKind, &pb::Id),
        attest: bool,
    ) -> Result<AsOfView, Status> {
        // Validates the id and turns an unknown one into NOT_FOUND before
        // any walk starts.
        let target = self
            .store
            .get_changeset(changeset_id)
            .await
            .map_err(store_err)?;
        if let Some(branch) = target.branch.as_deref() {
            // Same answer `GetChangeset` gives, so the error cannot name a
            // branch this caller may not see.
            if !Self::branch_visible(principal, branch) {
                return Err(Status::not_found("entity not found"));
            }
            return Err(Status::invalid_argument(format!(
                "changeset {changeset_id} landed on branch {branch}; as_of_changeset reads \
                 baseline history only"
            )));
        }
        // Snapshot before listing: a write that lands in between is then
        // in `newer` and gets rewound, instead of leaking into the view.
        let BaselineSnapshot {
            entities: mut current,
            truncated,
            boundary_writer,
        } = if attest {
            self.attestation_baseline().await?
        } else {
            self.baseline_snapshot_with_truncation().await?
        };
        let lens = self.lens(vis).await?;
        let newer = self.baseline_changesets_after(changeset_id, &lens).await?;
        let pre_images = self.rewind_pre_images(&newer).await?;

        // The snapshot is capped, so it can omit the root and the members and
        // halo the board reaches. Fetch those by key and let the pre-images
        // rewind them with the rest. A key the snapshot holds or any newer
        // changeset touched is never fetched: rewinding restores or drops it,
        // and a fetch would resurrect what was created after the target. The
        // fetches are bounded; keys left unfetched make the view incomplete,
        // which the caller reports as truncated.
        let (root_kind, root_id) = root;
        let mut fetched = 0usize;
        let mut incomplete = false;
        if root_id.version == 0 {
            let kinds = [root_kind];
            let namespaces = [root_id.namespace.clone()];
            let mut candidates = self
                .store
                .list(
                    ListFilter {
                        kinds: &kinds,
                        namespaces: &namespaces,
                        slug: Some(&root_id.slug),
                        latest_versions_only: false,
                    },
                    Some(MAX_PROJECTION_ENTITIES + 1),
                    None,
                )
                .await
                .map_err(store_err)?;
            if candidates.len() > MAX_PROJECTION_ENTITIES {
                candidates.truncate(MAX_PROJECTION_ENTITIES);
                incomplete = true;
            }
            let mut held: std::collections::HashSet<pb::EntityKey> = current
                .iter()
                .filter_map(|se| {
                    trogon_atlas_store::refs::entity_kind(&se.entity)
                        .zip(trogon_atlas_store::refs::entity_id(&se.entity))
                        .map(|(kind, id)| pb::EntityKey::new(kind, id))
                })
                .collect();
            let mut with_versions = current.as_ref().clone();
            for candidate in candidates {
                let Some(candidate_id) = trogon_atlas_store::refs::entity_id(&candidate.entity)
                else {
                    continue;
                };
                if candidate_id.slug != root_id.slug {
                    continue;
                }
                if held.insert(pb::EntityKey::new(root_kind, candidate_id)) {
                    fetched += 1;
                    with_versions.push(candidate);
                }
            }
            current = Arc::new(with_versions);
        }
        let touched: std::collections::HashSet<pb::EntityKey> =
            pre_images.iter().map(|(key, _)| key.clone()).collect();
        let mut absent: std::collections::HashSet<pb::EntityKey> = std::collections::HashSet::new();
        let mut rewound = loop {
            let rewound = as_of::rewind(&current, pre_images.clone());
            let mut wanted: Vec<(pb::EntityKind, pb::Id)> = vec![(root_kind, root_id.clone())];
            let root_members = event_model_in(&rewound, root_id).and_then(|entity| {
                let Some(pb::entity::Kind::EventModel(model)) = entity.kind else {
                    return None;
                };
                Some(model.members)
            });
            if let Some(members) = root_members {
                wanted.extend(
                    graph::closure(&rewound, &members, MAX_PROJECTION_ENTITIES, &self.metrics)?
                        .missing,
                );
            }
            let held: std::collections::HashSet<pb::EntityKey> = current
                .iter()
                .filter_map(|se| {
                    trogon_atlas_store::refs::entity_kind(&se.entity)
                        .zip(trogon_atlas_store::refs::entity_id(&se.entity))
                        .map(|(k, i)| pb::EntityKey::new(k, i))
                })
                .collect();
            wanted.retain(|(k, i)| {
                let key = pb::EntityKey::new(*k, i);
                !held.contains(&key) && !touched.contains(&key) && !absent.contains(&key)
            });
            if wanted.is_empty() {
                break rewound;
            }
            let mut with_fetched = current.as_ref().clone();
            for (kind, id) in wanted {
                if fetched >= MAX_PROJECTION_ENTITIES {
                    incomplete = true;
                    break;
                }
                fetched += 1;
                match self.store.get(kind, &id, None).await {
                    Ok(stored) => with_fetched.push(stored),
                    Err(trogon_atlas_store::error::StoreError::NotFound) => {
                        absent.insert(pb::EntityKey::new(kind, &id));
                    }
                    Err(other) => return Err(store_err(other)),
                }
            }
            current = Arc::new(with_fetched);
            if incomplete {
                break as_of::rewind(&current, pre_images.clone());
            }
        };
        let closing_newer = self.baseline_changesets_after(changeset_id, &lens).await?;
        if closing_newer
            .iter()
            .map(|(id, _)| id)
            .ne(newer.iter().map(|(id, _)| id))
        {
            rewound = as_of::rewind(&current, self.rewind_pre_images(&closing_newer).await?);
        }
        // Narrow with the lens the walk used: a namespace admitted only by a
        // later lookup was never rewound and would show its current state.
        let entities = if lens.is_unrestricted() {
            Arc::new(rewound)
        } else {
            Self::apply_lens(&rewound, &lens)
        };
        Ok(AsOfView {
            entities,
            truncated,
            incomplete,
            boundary_verified: cached_boundary_verified(
                boundary_writer.as_ref(),
                &self.store.writer_status(),
                self.store.is_writer(),
            ),
        })
    }

    async fn rewind_pre_images(
        &self,
        newer: &[(String, Vec<ChangesetOp>)],
    ) -> Result<Vec<as_of::PreImage>, Status> {
        let mut pre_images = Vec::new();
        for (record_id, ops) in newer {
            for op in ops {
                let kind = kind_from_i32(op.entity_ref.kind, "changeset op kind")?;
                let id = require_id(op.entity_ref.id.as_ref(), "changeset op")?;
                let revision = self
                    .store
                    .get_entity_revision(kind, id, record_id, None)
                    .await
                    .map_err(|e| match e {
                        trogon_atlas_store::error::StoreError::NotFound => {
                            Status::failed_precondition(format!(
                                "changeset {} recorded no revision for {}/{}: it predates \
                                 revision recording or was written without changeset \
                                 attribution, so the model as of an older changeset is not recoverable",
                                record_id, id.namespace, id.slug
                            ))
                        }
                        other => store_err(other),
                    })?;
                pre_images.push((pb::EntityKey::new(kind, id), revision.before));
            }
        }
        Ok(pre_images)
    }

    /// Baseline changesets newer than `changeset_id`, newest first, with
    /// `changeset_id` itself excluded, each paired with the ops
    /// [`as_of::ops_to_rewind`] keeps for `lens`. A changeset left with no
    /// ops is dropped and does not count toward the rewind cap, so another
    /// owner's traffic cannot push this caller's target out of reach.
    async fn baseline_changesets_after(
        &self,
        changeset_id: &str,
        lens: &Lens,
    ) -> Result<Vec<(String, Vec<ChangesetOp>)>, Status> {
        let limit = usize::try_from(CHANGESETS_MAX_PAGE_SIZE).unwrap_or(500);
        let mut newer: Vec<(String, Vec<ChangesetOp>)> = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let page = self
                .store
                .list_changesets(ChangesetPage {
                    before: cursor.as_deref(),
                    limit,
                    scope: ChangesetScope::Baseline,
                    namespace: None,
                })
                .await
                .map_err(store_err)?;
            let exhausted = page.len() < limit;
            cursor = page.last().map(|r| r.id.clone());
            for record in page {
                // Ids are UUIDv7, so passing below the target means it is
                // not on the baseline log.
                if record.id.as_str() <= changeset_id {
                    if record.id == changeset_id {
                        return Ok(newer);
                    }
                    return Err(store_err(trogon_atlas_store::error::StoreError::NotFound));
                }
                let ops: Vec<ChangesetOp> = as_of::ops_to_rewind(&record, lens)
                    .into_iter()
                    .cloned()
                    .collect();
                if ops.is_empty() {
                    continue;
                }
                if newer.len() >= as_of::MAX_REWIND_CHANGESETS {
                    return Err(Status::failed_precondition(format!(
                        "changeset {changeset_id} is more than {} baseline changesets old; \
                         as_of_changeset rewinds at most that many",
                        as_of::MAX_REWIND_CHANGESETS
                    )));
                }
                newer.push((record.id, ops));
            }
            if exhausted || cursor.is_none() {
                return Err(store_err(trogon_atlas_store::error::StoreError::NotFound));
            }
        }
    }

    /// The newest baseline changeset with an op in `lens` minted at or
    /// before `at`.
    ///
    /// Changesets with no op the caller can read are passed over, so the
    /// answer never names another owner's changeset, and they do not count
    /// toward the rewind cap, matching
    /// [`baseline_changesets_after`](Self::baseline_changesets_after).
    async fn baseline_changeset_at(
        &self,
        at: as_of::AsOfTime,
        raw: &str,
        lens: &Lens,
    ) -> Result<String, Status> {
        let limit = usize::try_from(CHANGESETS_MAX_PAGE_SIZE).unwrap_or(500);
        let mut newer = 0usize;
        let mut cursor: Option<String> = None;
        loop {
            let page = self
                .store
                .list_changesets(ChangesetPage {
                    before: cursor.as_deref(),
                    limit,
                    scope: ChangesetScope::Baseline,
                    namespace: None,
                })
                .await
                .map_err(store_err)?;
            let exhausted = page.len() < limit;
            cursor = page.last().map(|r| r.id.clone());
            for record in page {
                if as_of::ops_to_rewind(&record, lens).is_empty() {
                    continue;
                }
                match at.admits(&record.id) {
                    Some(true) => return Ok(record.id),
                    Some(false) => {}
                    None => {
                        return Err(Status::internal(format!(
                            "baseline changeset {} has no UUIDv7 timestamp",
                            record.id
                        )))
                    }
                }
                if newer >= as_of::MAX_REWIND_CHANGESETS {
                    return Err(Status::failed_precondition(format!(
                        "as_of_time {raw} is more than {} baseline changesets old; \
                         an as-of read rewinds at most that many",
                        as_of::MAX_REWIND_CHANGESETS
                    )));
                }
                newer += 1;
            }
            if exhausted || cursor.is_none() {
                return Err(Status::failed_precondition(format!(
                    "no baseline changeset in a readable namespace was recorded at or before \
                     as_of_time {raw}, so no recorded state can be rewound to"
                )));
            }
        }
    }

    /// [`snapshot_for`](Self::snapshot_for) plus whether the load behind it
    /// was truncated. Baseline entities and their flag come from the same
    /// cache entry; branch entities and their flag come from the same load.
    async fn snapshot_with_truncation(
        &self,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<(Arc<Vec<StoredEntity>>, bool), Status> {
        let Some(branch) = branch else {
            let snap = self.baseline_snapshot_with_truncation().await?;
            let all = self.narrow_baseline(snap.entities, vis).await?;
            return Ok((all, snap.truncated));
        };
        // A branch that was never created must not silently fall back to the
        // baseline. Keep the same existence check used by other branch reads.
        self.require_branch(branch).await?;
        use tracing::Instrument as _;
        let loaded = graph::LoadedSnapshot::load(&self.store, self.snapshot_cap, Some(branch))
            .instrument(tracing::info_span!("snapshot_rebuild_branch", branch))
            .await?;
        let entities = self.narrow(loaded.entities, vis).await?;
        Ok((entities, loaded.coverage.truncated))
    }

    /// The cached baseline, reloaded first when this process holds the
    /// writer lease but the cache was loaded under another one, so a newly
    /// promoted writer never attests a load it did not confirm.
    async fn attestation_baseline(&self) -> Result<BaselineSnapshot, Status> {
        let snap = self.baseline_snapshot_with_truncation().await?;
        let writer = self.store.writer_status();
        let is_writer = self.store.is_writer();
        if !cached_boundary_needs_refresh(snap.boundary_writer.as_ref(), &writer, is_writer) {
            return Ok(snap);
        }
        let refresh = self
            .snapshot_cache
            .read()
            .await
            .as_ref()
            .is_none_or(|candidate| {
                cached_boundary_needs_refresh(
                    candidate.boundary_writer.as_ref(),
                    &writer,
                    is_writer,
                )
            });
        if !refresh {
            return Ok(snap);
        }
        self.invalidate_snapshot().await;
        self.baseline_snapshot_with_truncation().await
    }

    async fn snapshot_for_attestation(
        &self,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<(Arc<Vec<StoredEntity>>, bool, bool), Status> {
        let Some(branch) = branch else {
            let snap = self.attestation_baseline().await?;
            let all = self.narrow_baseline(snap.entities, vis).await?;
            let writer = self.store.writer_status();
            let boundary_verified = cached_boundary_verified(
                snap.boundary_writer.as_ref(),
                &writer,
                self.store.is_writer(),
            );
            return Ok((all, snap.truncated, boundary_verified));
        };
        use tracing::Instrument as _;
        let result = graph::load_all(&self.store, Some(branch))
            .instrument(tracing::info_span!("snapshot_rebuild_branch", branch))
            .await?;
        let entities = self.narrow(Arc::new(result.entities), vis).await?;
        Ok((entities, result.truncated, self.store.is_writer()))
    }

    /// Id of the newest changeset in `scope`, or empty when it holds none.
    async fn newest_changeset(&self, scope: ChangesetScope<'_>) -> Result<String, Status> {
        let page = self
            .store
            .list_changesets(ChangesetPage {
                before: None,
                limit: 1,
                scope,
                namespace: None,
            })
            .await
            .map_err(store_err)?;
        Ok(page.into_iter().next().map(|r| r.id).unwrap_or_default())
    }

    /// What identifies a branch's state for an attested export, compared
    /// before and after the export reads it.
    async fn branch_boundary(&self, branch: &str) -> Result<BranchBoundary, Status> {
        let info = self
            .store
            .list_branches()
            .await
            .map_err(store_err)?
            .into_iter()
            .find(|b| b.name == branch)
            .ok_or_else(|| branch_not_found(branch))?;
        Ok(BranchBoundary {
            created_at: info.created_at,
            fork_changeset_id: info.fork_changeset_id,
            delta_count: info.delta_count,
            newest_changeset: self
                .newest_changeset(ChangesetScope::Branch(branch))
                .await?,
        })
    }

    /// Manifests render through the live type libraries, so a historical
    /// export whose libraries changed since `changeset_id` describes old
    /// entities with new types. The export marks that instead of hiding it.
    async fn type_libraries_changed_after(
        &self,
        changeset_id: &str,
        lens: &Lens,
        rendered_namespaces: &BTreeSet<&str>,
    ) -> Result<bool, Status> {
        let newer = self.baseline_changesets_after(changeset_id, lens).await?;
        for op in newer.iter().flat_map(|(_, ops)| ops) {
            if op.entity_ref.kind != pb::EntityKind::TypeLibrary as i32 {
                continue;
            }
            let id = op.entity_ref.id.as_ref().ok_or_else(|| {
                Status::data_loss("type-library changeset operation has no entity id")
            })?;
            if rendered_namespaces.contains(id.namespace.as_str()) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Keys a branch holds its own delta for. A baseline write to one of
    /// them does not change what the branch shows.
    async fn branch_overlaid_keys(
        &self,
        branch: &str,
    ) -> Result<std::collections::HashSet<pb::EntityKey>, Status> {
        Ok(self
            .store
            .list_branch_deltas(branch)
            .await
            .map_err(store_err)?
            .into_iter()
            .map(|delta| pb::EntityKey::new(delta.kind, &delta.id))
            .collect())
    }

    /// Whether a baseline changeset newer than `since` touched an entity
    /// the export read or looked for, or a type library of a namespace it
    /// rendered, unless the export's branch overlays that key. Through
    /// `view_through`, a changeset that landed while the snapshot was read,
    /// any visible key counts: the snapshot may hold it, and the bundle
    /// names `since`. A changeset log it cannot walk counts as touched.
    #[allow(clippy::too_many_arguments)]
    async fn baseline_moved_under(
        &self,
        since: &str,
        view_through: Option<&str>,
        lens: &Lens,
        read: &std::collections::HashSet<pb::EntityKey>,
        versionless_root: Option<&pb::EntityKey>,
        namespaces: &BTreeSet<&str>,
        overlaid: &std::collections::HashSet<pb::EntityKey>,
    ) -> bool {
        let Ok(newer) = self.baseline_changesets_after(since, lens).await else {
            return true;
        };
        newer
            .iter()
            .flat_map(|(changeset, ops)| ops.iter().map(move |op| (changeset, op)))
            .any(|(changeset, op)| {
                let Some(id) = op.entity_ref.id.as_ref() else {
                    return true;
                };
                let Ok(kind) = pb::EntityKind::try_from(op.entity_ref.kind) else {
                    return true;
                };
                let key = pb::EntityKey::new(kind, id);
                if overlaid.contains(&key) {
                    return false;
                }
                view_through.is_some_and(|through| changeset.as_str() <= through)
                    || read.contains(&key)
                    || versionless_root.is_some_and(|root| {
                        root.kind == key.kind
                            && root.namespace == key.namespace
                            && root.slug == key.slug
                    })
                    || (kind == pb::EntityKind::TypeLibrary
                        && namespaces.contains(id.namespace.as_str()))
            })
    }

    /// How replacing `before` with `after` moves the findings of every
    /// compared suite. `truncated` says the `before` view hit the entity
    /// cap; `after` is derived from it, so it inherits the gap.
    /// Advisory: a failure to compute the delta never fails the dry run it
    /// rides on, so this reports `None` instead of an error.
    async fn consequence_delta(
        &self,
        before: &[StoredEntity],
        after: &[StoredEntity],
        truncated: bool,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Option<pb::ConsequenceDelta> {
        let started = std::time::Instant::now();
        let contexts = async {
            Ok::<_, Status>((
                self.architecture_validation_context(before, branch, vis)
                    .await?,
                self.architecture_validation_context(after, branch, vis)
                    .await?,
            ))
        };
        let (before_context, after_context) = match contexts.await {
            Ok(contexts) => contexts,
            Err(status) => {
                tracing::warn!(error = %status, "consequence delta skipped");
                return None;
            }
        };
        let before_context = consequence::context_outside(before_context, &[before]);
        let after_context = consequence::context_outside(after_context, &[before, after]);
        let scope = pb::ValidationScope {
            branch: branch.unwrap_or_default().to_owned(),
            ..Default::default()
        };
        let snapshot_scope = readable_scope(vis);
        let snapshot_id = |world: &[StoredEntity]| {
            snapshot_digest(world, &snapshot_scope, false).map(|digest| digest.snapshot_id)
        };
        let mut delta = consequence::compare(
            &consequence::Scan::of(before, &before_context, truncated, &scope),
            &consequence::Scan::of(after, &after_context, truncated, &scope),
            String::new(),
            String::new(),
        );
        match (snapshot_id(before), snapshot_id(after)) {
            (Ok(before_id), Ok(after_id)) => {
                delta.before_snapshot_id = before_id;
                delta.after_snapshot_id = after_id;
            }
            (Err(status), _) | (_, Err(status)) => {
                tracing::debug!(error = %status, "consequence delta has no snapshot binding");
                delta.complete = false;
            }
        }
        self.metrics.record_consequence_delta(started.elapsed());
        Some(delta)
    }

    async fn lock_mutations(&self) -> tokio::sync::MutexGuard<'_, ()> {
        let started = std::time::Instant::now();
        let guard = self.mutation_lock.lock().await;
        self.metrics.record_mutation_lock_wait(started.elapsed());
        guard
    }

    /// Marks the cached snapshot and reverse index stale. Every mutation path
    /// calls this after a successful apply so the next read re-fetches.
    async fn invalidate_snapshot(&self) {
        self.snapshot_generation.fetch_add(1, Ordering::AcqRel);
        *self.snapshot_cache.write().await = None;
        *self.reverse_index_cache.write().await = None;
        self.owner_snapshot_cache.write().await.clear();
        self.owner_reverse_index_cache.write().await.clear();
    }

    /// Returns a cached `ReverseIndex` built from the current snapshot. The index
    /// is rebuilt only when the snapshot was just loaded (cache miss path) or
    /// after a mutation invalidates both caches. Concurrent readers that hit the
    /// populated cache pay only a `RwLock` read-lock and an Arc clone.
    async fn reverse_index(
        &self,
        vis: &Visibility,
        purpose: ReferenceIndexPurpose,
    ) -> Result<Arc<graph::ReverseIndex>, Status> {
        if let Some(owner) = vis.owner() {
            let lens = self.lens(vis).await?;
            if let Some((cached, idx)) = self.owner_reverse_index_cache.read().await.get(owner) {
                if cached == &lens {
                    purpose.check(idx)?;
                    return Ok(idx.clone());
                }
            }
            let snap = self.snapshot(vis).await?;
            let complete = self
                .architecture_reference_snapshot(&snap, None, vis)
                .await?;
            let idx = purpose.build(&complete)?;
            let mut indexes = self.owner_reverse_index_cache.write().await;
            if let Some((cached, current)) = indexes.get(owner) {
                if cached == &lens {
                    purpose.check(current)?;
                    return Ok(current.clone());
                }
            }
            let snapshots = self.owner_snapshot_cache.read().await;
            if snapshots
                .get(owner)
                .is_some_and(|view| view.lens == lens && Arc::ptr_eq(&view.entities, &snap))
            {
                indexes.insert(owner.clone(), (lens, idx.clone()));
            }
            purpose.check(&idx)?;
            return Ok(idx);
        }
        if let Some(idx) = self.reverse_index_cache.read().await.clone() {
            purpose.check(&idx)?;
            return Ok(idx);
        }
        // Load the snapshot first (which may itself be cached).
        let snap = self.snapshot(vis).await?;
        let complete = self
            .architecture_reference_snapshot(&snap, None, vis)
            .await?;
        // Re-check after acquiring write lock: another task may have built the
        // index while we were loading the snapshot.
        let mut guard = self.reverse_index_cache.write().await;
        if let Some(idx) = guard.clone() {
            purpose.check(&idx)?;
            return Ok(idx);
        }
        let idx = purpose.build(&complete)?;
        if self
            .snapshot_cache
            .read()
            .await
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(&current.entities, &snap))
        {
            *guard = Some(idx.clone());
        }
        Ok(idx)
    }

    async fn reference_index_for(
        &self,
        branch: Option<&str>,
        vis: &Visibility,
        purpose: ReferenceIndexPurpose,
    ) -> Result<Arc<graph::ReverseIndex>, Status> {
        let Some(branch) = branch else {
            return self.reverse_index(vis, purpose).await;
        };
        let snap = self.snapshot_for(Some(branch), vis).await?;
        let complete = self
            .architecture_reference_snapshot(&snap, Some(branch), vis)
            .await?;
        purpose.build(&complete)
    }

    async fn delete_reporting_index(
        &self,
        branch: Option<&str>,
        vis: &Visibility,
    ) -> Result<DeleteReportingIndex, Status> {
        match self
            .reference_index_for(branch, vis, ReferenceIndexPurpose::CompleteReferrers)
            .await
        {
            Ok(index) => {
                let (_, incomplete) = self.snapshot_with_truncation(branch, vis).await?;
                Ok(DeleteReportingIndex {
                    index,
                    coverage: if incomplete {
                        DeleteReportCoverage::SnapshotTruncated
                    } else {
                        DeleteReportCoverage::Complete
                    },
                    emitted: 0,
                })
            }
            Err(status)
                if status.code() == tonic::Code::ResourceExhausted
                    && status.message()
                        == "architecture reference scan exceeds its entity budget" =>
            {
                let snapshot = self.snapshot_for(branch, vis).await?;
                Ok(DeleteReportingIndex {
                    index: Arc::new(graph::ReverseIndex::build(&snapshot)?),
                    coverage: DeleteReportCoverage::VisibleResourceBudget,
                    emitted: 0,
                })
            }
            Err(status) => Err(status),
        }
    }

    /// Refuses ops that remove a type library an entity schema would still
    /// name once they apply. Scans every tenant, like the referrer gate on
    /// deletes, so a bound caller cannot strand another tenant's schema.
    async fn reject_type_library_users(
        &self,
        branch: Option<&str>,
        vis: &Visibility,
        metas: &[OpMetaLike],
    ) -> Result<(), Status> {
        let removed: std::collections::HashSet<pb::EntityKey> = metas
            .iter()
            .filter(|m| !m.is_put)
            .map(|m| pb::EntityKey::new(m.kind, &m.id))
            .collect();
        let libraries: std::collections::HashSet<pb::EntityKey> = removed
            .iter()
            .filter(|k| k.kind == pb::EntityKind::TypeLibrary)
            .cloned()
            .collect();
        if libraries.is_empty() {
            return Ok(());
        }
        let puts: Vec<&pb::Entity> = metas
            .iter()
            .filter(|m| m.is_put)
            .filter_map(|m| m.entity.as_ref())
            .collect();
        let unrestricted = Visibility::unrestricted(vis.principal().into());
        let before = self.snapshot_for(branch, &unrestricted).await?;
        crate::type_libraries::reject_schema_users(&graph::schema_users(
            &before, &puts, &removed, &libraries,
        ))
    }

    /// Hand ownership decisions to something other than the namespace
    /// registry.
    ///
    /// The default authorizer reads the registry's `parent` column, which can
    /// only ever express one owner per namespace. Replacing it is how a
    /// deployment gets sharing, delegation, or an owner hierarchy without any
    /// of the handlers below knowing that happened.
    #[must_use]
    pub fn with_authorizer(mut self, authorizer: Arc<dyn NamespaceAuthorizer>) -> Self {
        self.authorizer = authorizer;
        self
    }

    pub fn with_artifacts(mut self, artifacts: Arc<crate::artifacts::ArtifactService>) -> Self {
        self.artifacts = Some(artifacts);
        self
    }

    fn artifact_service(&self) -> Result<&crate::artifacts::ArtifactService, Status> {
        self.artifacts
            .as_deref()
            .ok_or_else(|| Status::failed_precondition("artifact storage is disabled"))
    }

    async fn artifact_authorize<T>(
        &self,
        request: &Request<T>,
        namespace: &str,
        write: bool,
    ) -> Result<String, Status> {
        crate::artifacts::validate_namespace(namespace)?;
        let vis = Self::visibility_of(request);
        if write {
            let _guard = self.mutation_lock.lock().await;
            self.artifact_service()?;
            if !self.store.is_writer() {
                return Err(Status::failed_precondition(
                    "artifact upload requires the active writer",
                ));
            }
            let principal =
                Self::principal_from_metadata(request).unwrap_or_else(|| crate::auth::Principal {
                    name: Arc::from(UNAUTHENTICATED_PRINCIPAL),
                    role: crate::auth::Role::Admin,
                    kind: crate::auth::PrincipalKind::User,
                    is_anonymous: true,
                    namespaces: crate::scope::NamespaceScope::unrestricted(),
                    parent: None,
                    approves: Default::default(),
                    bypasses_approval: Default::default(),
                });
            if principal.role < crate::auth::Role::Writer {
                return Err(Status::permission_denied(
                    "artifact upload requires writer role",
                ));
            }
            self.require_namespace_scope_as(
                Some(&principal),
                &WriteTargets::of(namespace),
                &NamespaceTenure::Permanent,
                WriteEffect::Persist,
            )
            .await?;
            let id = NamespaceId::parse(namespace)
                .map_err(|_| Status::invalid_argument("invalid namespace ID"))?;
            self.store
                .promote_namespace(&id)
                .await
                .map_err(store_err)?
                .ok_or_else(|| Status::aborted("artifact namespace reservation disappeared"))?;
            self.invalidate_directory().await;
        }
        self.require_visible(&vis, namespace).await?;
        Ok(vis.principal().to_owned())
    }

    /// The registry cache this service reads namespace rows through.
    ///
    /// Exposed so a replacement authorizer shares it rather than opening a
    /// second one, which would let the two disagree about whether a namespace
    /// exists.
    #[must_use]
    pub fn directory(&self) -> Arc<NamespaceDirectory> {
        self.directory.clone()
    }

    pub fn with_git_mirror(mut self, mirror: Arc<GitMirror>) -> Self {
        self.git_mirror = Some(mirror);
        self
    }

    pub fn with_llm_analyzer(mut self, analyzer: Arc<LlmAnalyzer>) -> Self {
        self.llm_analyzer = Some(analyzer);
        self
    }

    pub fn with_jev_analyzer(mut self, analyzer: Arc<crate::jev::JevAnalyzer>) -> Self {
        self.jev_analyzer = Some(analyzer);
        self
    }

    /// Lower the entity cap for baseline and branch snapshots so the
    /// truncation boundary can be reached with a handful of entities in tests.
    #[must_use]
    pub fn with_snapshot_cap(mut self, cap: usize) -> Self {
        self.snapshot_cap = cap;
        self
    }

    /// Bound how many invariant declarations one write is judged against
    /// before the rest are reported as unevaluable.
    #[must_use]
    pub fn with_invariant_budget(mut self, budget: usize) -> Self {
        self.invariants = invariant_admission::InvariantState::with_budget(budget);
        self
    }

    /// Enable baseline write protection for every namespace
    /// (`--protect-baseline` / `TROGON_ATLAS_PROTECT_BASELINE`). See
    /// `authorize_write`.
    #[must_use]
    pub fn with_protect_baseline(self, protect: bool) -> Self {
        self.with_baseline_protection(if protect {
            BaselineProtection::All
        } else {
            BaselineProtection::Off
        })
    }

    /// Protect baseline in the named namespaces only
    /// (`--protect-baseline-namespaces` /
    /// `TROGON_ATLAS_PROTECT_BASELINE_NAMESPACES`). See `authorize_write`.
    #[must_use]
    pub fn with_baseline_protection(mut self, protection: BaselineProtection) -> Self {
        self.baseline_protection = protection;
        self
    }

    /// Require an approver to land decision records in these namespaces
    /// (`--require-approval-namespaces` /
    /// `TROGON_ATLAS_REQUIRE_APPROVAL_NAMESPACES`).
    #[must_use]
    pub fn with_approval_policy(mut self, policy: ApprovalPolicy) -> Self {
        self.approval = policy;
        self
    }

    /// Seal `ListChanges` cursors under an explicitly configured key
    /// (`--change-cursor-key` / `TROGON_ATLAS_CHANGE_CURSOR_KEY`) instead of
    /// the random one generated at construction. Required for any
    /// deployment where more than one process can serve the same poll (a
    /// standby, a reader role): a cursor minted by one process must open on
    /// another holding the same key.
    #[must_use]
    pub fn with_change_cursor_key(mut self, key: &crate::change_cursor::ChangeCursorKey) -> Self {
        self.change_cursor_seal = Arc::new(crate::change_cursor::ChangeCursorSeal::new(key));
        self
    }

    /// Sign every attested bundle with the key `source` names
    /// (`--attested-signing-key-file` / `--attested-signing-key-env`). The
    /// key is read on each export; an export whose key cannot be read is
    /// refused with `SIGNING_KEY_UNAVAILABLE`, never sealed unsigned.
    #[must_use]
    pub fn with_attested_signing_key(
        mut self,
        source: crate::attested_signing::SigningKeySource,
    ) -> Self {
        self.attested_signing_key = Some(source);
        self
    }

    fn attested_signer(
        &self,
    ) -> Result<Option<trogon_atlas_core::attested_signing::SigningKey>, Status> {
        let Some(source) = self.attested_signing_key.as_ref() else {
            return Ok(None);
        };
        source.load().map(Some).map_err(|e| {
            tracing::error!(error = %e, "attested export refused: signing key unavailable");
            crate::conv::signing_key_unavailable(
                "this server signs attested bundles and could not load its signing key",
                source.kind(),
            )
        })
    }

    fn author_from_metadata<T>(req: &Request<T>) -> MirrorAuthor {
        let md = req.metadata();
        let header_email = md
            .get("x-trogon-atlas-author-email")
            .and_then(|v| v.to_str().ok())
            .map(sanitize_author_field)
            .unwrap_or_default();

        // When the auth stack is present the Principal is in request
        // extensions and carries a verified name. Use it as the committed
        // author name so callers cannot spoof each other via headers.
        // The header email is still accepted as advisory (it carries
        // information the token registry does not hold); the header name is
        // silently ignored when a Principal is present.
        if let Some(principal) = req.extensions().get::<crate::auth::Principal>() {
            let principal_name = principal.name.as_ref().to_owned();
            // Derive a synthetic email from the principal name when no
            // advisory header email was supplied, keeping git commits
            // attributable without requiring operators to configure email.
            let email = if header_email.is_empty() {
                format!("{principal_name}@trogon-atlas")
            } else {
                header_email
            };
            return MirrorAuthor {
                name: principal_name,
                email,
            };
        }

        // No auth stack (e.g. unit tests that construct the service directly):
        // fall back to the self-asserted headers.
        let header_name = md
            .get("x-trogon-atlas-author-name")
            .and_then(|v| v.to_str().ok())
            .map(sanitize_author_field)
            .unwrap_or_default();
        if header_name.is_empty() || header_email.is_empty() {
            tracing::debug!(
                name_present = !header_name.is_empty(),
                email_present = !header_email.is_empty(),
                "x-trogon-atlas-author-name/email not provided; server default author will be used"
            );
        }
        MirrorAuthor {
            name: header_name,
            email: header_email,
        }
    }

    /// Extract and validate the optional `x-trogon-atlas-branch` request
    /// header (Phase 1: Isolation). Returns `Ok(None)` when the header is
    /// absent (the common case: baseline reads/writes), `Ok(Some(name))`
    /// when present and valid, or `Status::invalid_argument` when the header
    /// value is not valid UTF-8, fails the same charset rule as
    /// namespace/slug id components, or is the reserved name `"meta"`.
    fn branch_from_metadata<T>(req: &Request<T>) -> Result<Option<String>, Status> {
        let Some(value) = req.metadata().get("x-trogon-atlas-branch") else {
            return Ok(None);
        };
        let name = value.to_str().map_err(|_| {
            Status::invalid_argument("x-trogon-atlas-branch header is not valid UTF-8")
        })?;
        validate_branch_name(name)?;
        let principal = Self::principal_from_metadata(req);
        if !Self::branch_visible(principal.as_ref(), name) {
            return Err(Status::not_found("branch not found"));
        }
        Ok(Some(name.to_string()))
    }

    /// The authenticated caller, cloned out of request extensions so the
    /// authorization checks can run after `into_inner()` consumed the
    /// request. `None` when no auth stack is mounted (unit tests that build
    /// the service directly), which authorizes everything: there is no
    /// identity to scope against.
    fn principal_from_metadata<T>(req: &Request<T>) -> Option<crate::auth::Principal> {
        req.extensions().get::<crate::auth::Principal>().cloned()
    }

    /// What this request is allowed to see.
    ///
    /// A principal with no `parent` -- which is every principal in a token
    /// registry written before ownership existed, and every caller when auth
    /// is off entirely -- sees everything, exactly as before.
    fn visibility_of<T>(req: &Request<T>) -> Visibility {
        let principal = Self::principal_from_metadata(req);
        let name = principal
            .as_ref()
            .map_or_else(|| Arc::from(UNAUTHENTICATED_PRINCIPAL), |p| p.name.clone());
        match principal.and_then(|p| p.parent) {
            Some(owner) => Visibility::owned_by(name, owner),
            None => Visibility::unrestricted(name),
        }
    }

    /// The namespace registry, indexed. Registry facts only: who may see
    /// what is [`Self::lens`]'s question, not this one.
    async fn directory_view(&self) -> Result<Arc<crate::ownership::DirectoryView>, Status> {
        self.directory.view(&*self.store).await
    }

    /// Gate a direct-by-key read on ownership.
    ///
    /// Answers `NOT_FOUND` rather than `PERMISSION_DENIED` on purpose.
    /// `PERMISSION_DENIED` distinguishes "exists but is not yours" from "does
    /// not exist", which turns any lookup into an existence oracle over
    /// another tenant's model. A caller who cannot see a namespace should not
    /// be able to learn what is in it by guessing slugs.
    async fn require_visible(&self, vis: &Visibility, namespace: &str) -> Result<(), Status> {
        if vis.is_unrestricted() {
            return Ok(());
        }
        // A namespace that is not even a legal id belongs to nobody, and
        // must not slip through on a technicality.
        let Ok(id) = NamespaceId::parse(namespace) else {
            return Err(Status::not_found("entity not found"));
        };
        if self.authorizer.admits(vis, &id).await? {
            return Ok(());
        }
        Err(Status::not_found("entity not found"))
    }

    /// Map a direct read's store error, adding near-match slugs to a
    /// `NOT_FOUND`. Call only after `require_visible` has passed: the
    /// suggestions come from the lensed snapshot, but a hidden namespace must
    /// get the bare `NOT_FOUND` that `require_visible` already gave it.
    async fn read_err(
        &self,
        err: trogon_atlas_store::error::StoreError,
        vis: &Visibility,
        branch: Option<&str>,
        kind: pb::EntityKind,
        id: &pb::Id,
    ) -> Status {
        if !matches!(err, trogon_atlas_store::error::StoreError::NotFound) {
            return store_err(err);
        }
        match self.snapshot_for(branch, vis).await {
            Ok(all) => crate::conv::not_found_with_suggestions(&crate::suggest::did_you_mean(
                kind, id, &all,
            )),
            Err(_) => store_err(err),
        }
    }

    /// The set of namespaces this request may read, resolved once so the
    /// per-record filters that follow stay synchronous.
    async fn lens(&self, vis: &Visibility) -> Result<Lens, Status> {
        self.authorizer.lens(vis).await
    }

    /// Decide whether `next` is safe to hand back as a plain `ListChanges`
    /// cursor, or must be sealed through `change_cursor_seal` instead.
    ///
    /// Safe to return plain exactly when: the caller has no tenancy boundary
    /// to protect (`vis.is_unrestricted()`), the response already disclosed
    /// `next` itself (`disclosed`, true whenever some returned event's own
    /// seq is what `next` holds), or `next` is unchanged from a `since_token`
    /// the caller supplied as a plain number it already knew. Every other
    /// case -- an empty `since_token` this handler resolved to the store's
    /// live tip, a previously sealed token, or genuine progress past
    /// invisible-only records -- would hand a bound caller a number it did
    /// not already possess, so it gets sealed instead.
    fn list_changes_next_token(
        &self,
        vis: &Visibility,
        raw_since_token: &str,
        since: u64,
        next: u64,
        disclosed: bool,
    ) -> String {
        if vis.is_unrestricted() || disclosed {
            return next.to_string();
        }
        let since_given_plain =
            !raw_since_token.is_empty() && raw_since_token.parse::<u64>().is_ok();
        if since_given_plain && next == since {
            return next.to_string();
        }
        self.change_cursor_seal.seal(vis.principal(), next)
    }

    /// The sequence a change cursor stands for, whether it is plain or was
    /// sealed for this caller by [`Self::list_changes_next_token`]. `field`
    /// names the request field in the error.
    fn resolve_change_cursor(
        &self,
        vis: &Visibility,
        token: &str,
        field: &str,
    ) -> Result<u64, Status> {
        if let Ok(seq) = token.parse::<u64>() {
            return Ok(seq);
        }
        self.change_cursor_seal
            .resolve(vis.principal(), token)
            .map_err(|err| match err {
                crate::change_cursor::ResolveError::NotSealed => {
                    Status::invalid_argument(format!("invalid {field}"))
                }
                crate::change_cursor::ResolveError::FailedToOpen => {
                    crate::conv::cursor_rejected_err(format!(
                        "{field} could not be verified; restart the listing with an empty {field}"
                    ))
                }
            })
    }

    /// Whether `principal` may see a branch literally named `branch`.
    ///
    /// `None` (no auth stack mounted) and an unrestricted principal (no
    /// `parent`) see every branch, exactly as before ownership existed: this
    /// is the same boundary [`Visibility::is_unrestricted`] draws for
    /// namespaces. A bound principal sees only a branch whose name is an
    /// owned branch ([`crate::ownership::OwnedBranchName`]) it is delegated
    /// for ([`crate::auth::Principal::authorizes_owner`]); a classic/global
    /// branch stays exactly as unpartitioned to a bound caller as these RPCs
    /// used to be outright, because its deltas can still span namespaces no
    /// single owner can vouch for.
    fn branch_visible(principal: Option<&crate::auth::Principal>, branch: &str) -> bool {
        let Some(principal) = principal else {
            return true;
        };
        if principal.parent.is_none() {
            return true;
        }
        match crate::ownership::OwnedBranchName::try_parse(branch) {
            Some(Ok(owned)) => principal.authorizes_owner(owned.owner()),
            _ => false,
        }
    }

    /// Whether `principal` may see one changeset: delegates to
    /// [`Self::branch_visible`] on the changeset's own `branch` field, since
    /// a changeset inherits its branch's owner. A baseline changeset
    /// (`branch: None`) is treated the same as a classic/global branch name:
    /// visible only to an unrestricted caller.
    fn changeset_visible(
        principal: Option<&crate::auth::Principal>,
        record: &trogon_atlas_store::store::ChangesetRecord,
    ) -> bool {
        Self::branch_visible(principal, record.branch.as_deref().unwrap_or(""))
    }

    /// Refuse an RPC whose response cannot be honestly narrowed to one owner.
    ///
    /// A changeset or a branch diff is a single unit of work that may touch
    /// several namespaces at once. Returning it with the other owners' rows
    /// stripped out would describe a change that never happened, and
    /// returning it whole would leak. Neither is acceptable, so a bound
    /// caller is told plainly that the surface is not partitioned yet rather
    /// than being handed a plausible answer.
    fn refuse_unpartitioned(vis: &Visibility, surface: &str) -> Result<(), Status> {
        let Some(owner) = vis.owner() else {
            return Ok(());
        };
        Err(Status::permission_denied(format!(
            "{surface} is not partitioned by owner, so it cannot be shown to a caller bound to \
             parent {owner} without either leaking another owner's changes or misrepresenting \
             its own"
        )))
    }

    /// Gate a branch-mutating RPC (`CreateBranch`, `UpdateBranch`,
    /// `ResolveBranchEntry`, `DeleteBranch`, `MergeBranch`) by ownership
    /// delegation instead of [`Self::refuse_unpartitioned`]'s blanket
    /// refusal: refusing every write leaves a delegated agent unable to do
    /// any work on its own owner's branch, which defeats the point of
    /// delegation.
    ///
    /// `None` (no auth stack mounted) and an unrestricted principal (no
    /// `parent`) may write any branch, exactly as before ownership existed.
    /// A bound principal may write only an owned branch
    /// ([`crate::ownership::OwnedBranchName`]) whose owner it
    /// [authorizes][crate::auth::Principal::authorizes_owner]; a
    /// classic/global branch, or one owned by someone else, is refused.
    ///
    /// This clears only the delegation gate. `MergeBranch` lands real
    /// namespace writes, so it separately runs
    /// [`Self::require_namespace_scope`] over the merge diff afterward;
    /// `RevertChangeset` touches a surface with no owner at all and keeps
    /// calling [`Self::refuse_unpartitioned`] unconditionally.
    fn authorize_branch_write(
        principal: Option<&crate::auth::Principal>,
        branch: &str,
        surface: &str,
    ) -> Result<(), Status> {
        let Some(principal) = principal else {
            return Ok(());
        };
        if principal.parent.is_none() {
            return Ok(());
        }
        match crate::ownership::OwnedBranchName::try_parse(branch) {
            Some(Ok(owned)) if principal.authorizes_owner(owned.owner()) => Ok(()),
            _ => Err(Status::permission_denied(format!(
                "{surface} on branch {branch:?} is not delegated to principal {}; only an \
                 owned branch (`@owner:name`) whose owner this principal authorizes may be \
                 written",
                principal.name
            ))),
        }
    }

    /// Drop every cache whose contents depend on the registry.
    ///
    /// A registry write changes which entities an owner may see without
    /// changing a single entity, so the per-owner projections go stale even
    /// though `snapshot_cache` is still perfectly valid.
    async fn invalidate_directory(&self) {
        self.namespace_generation.fetch_add(1, Ordering::AcqRel);
        self.directory.invalidate().await;
        self.owner_snapshot_cache.write().await.clear();
        self.owner_reverse_index_cache.write().await.clear();
    }

    /// Single enforcement point for the two write axes that the role check in
    /// `AuthzLayer` cannot see, because both need the request body:
    ///
    /// 1. **Namespace scope.** The caller's `Principal` may carry an
    ///    allow-list (`crate::scope::NamespaceScope`). It applies to every
    ///    write, branch or baseline: a branch is a staging area for baseline,
    ///    so letting a scoped principal write outside its namespaces on a
    ///    branch would only defer the violation to merge time. An empty
    ///    allow-list, which is what every registry written before the field
    ///    existed parses into, admits everything.
    /// 2. **Baseline protection** (opt-in via `--protect-baseline` /
    ///    `--protect-baseline-namespaces`; see
    ///    `docs/explanation/branching.md`, "Baseline protection"). A request
    ///    with branch context is never a baseline write and is always
    ///    allowed. Without branch context, a write into a protected namespace
    ///    requires a genuinely authenticated `Role::Admin` --
    ///    `Principal::is_anonymous` must be false.
    ///    `--insecure-allow-anonymous` inserts a synthetic `Role::Admin`
    ///    principal with `is_anonymous: true` so ordinary RBAC checks still
    ///    pass with auth off; that principal is deliberately excluded from
    ///    this escape hatch so an anonymous dev stack with protection on
    ///    genuinely enforces branching, with no admin bypass available to
    ///    anonymous callers.
    ///
    /// Callers pass the namespaces the RPC is about to write. Scope is
    /// checked first: "you may not write there at all" is a more fundamental
    /// answer than "not directly on baseline".
    async fn authorize_write(
        &self,
        principal: Option<&crate::auth::Principal>,
        branch: Option<&str>,
        targets: &WriteTargets,
    ) -> Result<(), Status> {
        self.authorize_write_as(principal, branch, targets, WriteEffect::Persist)
            .await
    }

    /// [`Self::authorize_write`] for a request that may be a dry run.
    ///
    /// Every check is identical in both modes, so a dry run is refused exactly
    /// when the real write would be. The only difference is that
    /// [`WriteEffect::DryRun`] never claims an unregistered namespace.
    async fn authorize_write_as(
        &self,
        principal: Option<&crate::auth::Principal>,
        branch: Option<&str>,
        targets: &WriteTargets,
        effect: WriteEffect,
    ) -> Result<(), Status> {
        self.require_namespace_scope_as(
            principal,
            targets,
            &NamespaceTenure::for_branch(branch),
            effect,
        )
        .await?;
        if branch.is_some() || !self.baseline_protection.protects(targets) {
            return Ok(());
        }
        let is_authenticated_admin =
            principal.is_some_and(|p| p.role == crate::auth::Role::Admin && !p.is_anonymous);
        if is_authenticated_admin {
            return Ok(());
        }
        Err(Status::failed_precondition(
            "baseline is protected: make changes on a branch (x-trogon-atlas-branch metadata / \
             trogon-atlas --branch) and merge them",
        ))
    }

    /// Authorization runs before the mutation lock, so a row it saw can be
    /// released while the write waits, and landing anyway leaves entities in
    /// a namespace the next writer of any owner claims. A released legacy
    /// name can also be adopted by another owner under the same id, so a
    /// bound caller is asked again, under the lock, whether it may still
    /// write there. Dry runs and principal-less writes never claim a row, so
    /// they have none to lose.
    async fn require_targets_still_registered(
        &self,
        principal: Option<&crate::auth::Principal>,
        targets: &WriteTargets,
        effect: WriteEffect,
    ) -> Result<(), Status> {
        let (Some(principal), WriteTargets::Known(namespaces), WriteEffect::Persist) =
            (principal, targets, effect)
        else {
            return Ok(());
        };
        // Unbound callers are never denied on ownership, so only a bound
        // one can lose its authorization to a change of owner.
        let bound = principal
            .parent
            .clone()
            .map(|owner| Visibility::owned_by(principal.name.clone(), owner));
        for namespace in namespaces {
            let id = NamespaceId::parse(namespace).map_err(|e| {
                Status::invalid_argument(format!("invalid namespace {namespace:?}: {e}"))
            })?;
            if self
                .store
                .get_namespace(&id)
                .await
                .map_err(store_err)?
                .is_none()
            {
                return Err(Status::failed_precondition(format!(
                    "namespace {namespace:?} was removed while this write waited; retry the write",
                )));
            }
            if let Some(vis) = &bound {
                if !matches!(
                    self.authorizer.may_write(vis, &id).await?,
                    WriteVerdict::Allowed
                ) {
                    return Err(Status::failed_precondition(format!(
                        "namespace {namespace:?} changed owner while this write waited; retry \
                         the write",
                    )));
                }
            }
        }
        Ok(())
    }

    /// The namespace half of `authorize_write`, on its own. Used by
    /// `MergeBranch`, which lands on baseline by design and so must not
    /// consult baseline protection, but must still respect the caller's
    /// allow-list: merging is how a branch write reaches baseline, and a
    /// scoped principal cannot be allowed to launder a write through it.
    async fn require_namespace_scope(
        &self,
        principal: Option<&crate::auth::Principal>,
        targets: &WriteTargets,
        tenure: &NamespaceTenure,
    ) -> Result<(), Status> {
        self.require_namespace_scope_as(principal, targets, tenure, WriteEffect::Persist)
            .await
    }

    /// [`Self::require_namespace_scope`] with the dry-run distinction made
    /// explicit. See [`Self::authorize_write_as`].
    async fn require_namespace_scope_as(
        &self,
        principal: Option<&crate::auth::Principal>,
        targets: &WriteTargets,
        tenure: &NamespaceTenure,
        effect: WriteEffect,
    ) -> Result<(), Status> {
        let Some(principal) = principal else {
            return Ok(());
        };
        match principal.namespaces.deny_reason(targets) {
            None => {}
            Some(OutOfScope::Namespace(namespace)) => {
                return Err(Status::permission_denied(format!(
                    "principal {} may not write namespace {namespace:?}; its scope is {}",
                    principal.name, principal.namespaces,
                )));
            }
            Some(OutOfScope::Unbounded) => {
                return Err(Status::permission_denied(format!(
                    "principal {} is scoped to {} and this RPC rewrites entities it selects \
                     itself, which no allow-list can bound",
                    principal.name, principal.namespaces,
                )));
            }
        }
        self.require_namespace_ownership(principal, targets, tenure, effect)
            .await
    }

    /// The ownership half of the namespace check, and the point where a
    /// namespace first enters the registry.
    ///
    /// Two things happen here, in this order and for the same reason.
    ///
    /// **Claim.** A target with no registry row gets one, owned by the
    /// caller's `parent` (or [`DEFAULT_OWNER`] when the caller has none).
    /// Without this, ownership would be a thing operators had to remember to
    /// declare before writing, and the first thing they would notice is a
    /// scoped principal locked out of namespaces it just created. Claiming is
    /// idempotent and the id equals the name, so it neither renames anything
    /// nor moves any key.
    ///
    /// **Deny.** A target owned by somebody else is refused, and the caller
    /// is told to register a name of its own. That is the collision boundary:
    /// claim-on-write is first-come-first-served on the bare name, and
    /// [`Store::register_namespace`] is the path that always succeeds because
    /// it mints an id instead of adopting one.
    ///
    /// An unscoped principal is never denied. It still claims, so the
    /// registry stays complete and a later tenancy rollout has nothing to
    /// backfill.
    ///
    /// **Dry runs** run the deny half unchanged and skip the claim. A dry run
    /// persists nothing, and a registry row is persistent state: claiming here
    /// would list an empty namespace, tell the authorizer about it, and hand
    /// the bare name to whoever validated against it first. An unclaimed
    /// target is not a refusal for a real write either, so skipping the claim
    /// cannot make a dry run succeed where the write would fail.
    async fn require_namespace_ownership(
        &self,
        principal: &crate::auth::Principal,
        targets: &WriteTargets,
        tenure: &NamespaceTenure,
        effect: WriteEffect,
    ) -> Result<(), Status> {
        let owner = match principal.parent.clone() {
            Some(owner) => owner,
            None => OwnerId::parse(DEFAULT_OWNER)
                .map_err(|e| Status::internal(format!("default owner is invalid: {e}")))?,
        };
        let enforced = principal.parent.is_some();

        let WriteTargets::Known(namespaces) = targets else {
            // Nothing to claim, because nothing is enumerable. For an
            // unscoped caller that is merely a gap in bookkeeping; for a
            // scoped one it is a request to rewrite entities chosen by a
            // query, which cannot be shown to stay inside one tenant.
            if enforced {
                return Err(Status::permission_denied(format!(
                    "principal {} is bound to parent {owner} and this RPC rewrites entities it \
                     selects itself, which cannot be shown to stay within one owner",
                    principal.name,
                )));
            }
            return Ok(());
        };

        let vis = Visibility::owned_by(principal.name.clone(), owner.clone());
        let mut claimed = false;
        for namespace in namespaces {
            let id = NamespaceId::parse(namespace).map_err(|e| {
                Status::invalid_argument(format!("invalid namespace {namespace:?}: {e}"))
            })?;
            match self.authorizer.may_write(&vis, &id).await? {
                WriteVerdict::Allowed => continue,
                WriteVerdict::Denied { owner: holder } => {
                    if enforced {
                        // The holder goes to the operator, never to the
                        // caller: whoever is debugging "why can't my client
                        // write" needs the name, and the client that could
                        // ask this question for any namespace would otherwise
                        // enumerate its neighbours one guess at a time.
                        // "Taken, pick another" is all the caller needs.
                        tracing::info!(
                            principal = %principal.name,
                            %owner,
                            namespace = %namespace,
                            %holder,
                            "refused a write into a namespace held by another owner",
                        );
                        return Err(Status::permission_denied(format!(
                            "principal {} is bound to parent {owner} and namespace \
                             {namespace:?} is not available to it; register a namespace of your \
                             own to get a distinct id",
                            principal.name,
                        )));
                    }
                    continue;
                }
                WriteVerdict::Unclaimed => {}
            }
            if id.is_minted() {
                return Err(Status::failed_precondition(format!(
                    "namespace {namespace:?} is not registered; register a namespace to get a fresh id",
                )));
            }
            let name = NamespaceName::parse(namespace).map_err(|e| {
                Status::invalid_argument(format!("invalid namespace {namespace:?}: {e}"))
            })?;
            if effect == WriteEffect::DryRun {
                continue;
            }
            let claim = self
                .store
                .adopt_namespace(&name, &owner, tenure)
                .await
                .map_err(store_err)?;
            claimed = true;
            // Before the authorizer is told, so that an authorizer reading
            // the registry sees the row it is being told about.
            self.invalidate_directory().await;
            self.authorizer.on_registered(&claim.record).await?;
        }
        if claimed {
            self.invalidate_directory().await;
        }
        Ok(())
    }

    /// Settle the registry rows a branch was holding open, now that the
    /// branch has merged or been deleted.
    ///
    /// A row is released when its namespace holds nothing on baseline, and
    /// made permanent when it holds something. Which of the two applies is
    /// not decided by how the branch ended: a merge that landed nothing
    /// leaves the namespace as empty as an abandoned branch does, and a
    /// namespace somebody wrote on baseline while the branch was alive is
    /// public work whatever the branch went on to do. Asking baseline
    /// directly answers all of those without enumerating them.
    ///
    /// Reads the registry rather than the cached directory view, because the
    /// view is allowed to be stale by design and this decides what to delete.
    async fn settle_provisional_namespaces(&self, branch: &str) -> Result<(), Status> {
        let provisional: Vec<_> = self
            .store
            .list_namespaces()
            .await
            .map_err(store_err)?
            .into_iter()
            .filter(|record| record.tenure.branch() == Some(branch))
            .collect();
        if provisional.is_empty() {
            return Ok(());
        }
        let baseline = self.baseline_snapshot().await?;
        let occupied: std::collections::BTreeSet<&str> = baseline
            .iter()
            .filter_map(|se| trogon_atlas_store::refs::entity_id(&se.entity))
            .map(|id| id.namespace.as_str())
            .collect();
        for record in provisional {
            if occupied.contains(record.id.as_str()) {
                self.store
                    .promote_namespace(&record.id)
                    .await
                    .map_err(store_err)?;
                continue;
            }
            self.store
                .release_namespace(&record.id)
                .await
                .map_err(store_err)?;
            self.authorizer.on_released(&record).await?;
        }
        self.invalidate_directory().await;
        Ok(())
    }

    /// Refuses unless `entities` holds nothing in `id`. A truncated view
    /// cannot prove emptiness, so it refuses too.
    fn refuse_unless_empty(
        id: &NamespaceId,
        entities: &[StoredEntity],
        truncated: bool,
        view: &str,
    ) -> Result<(), Status> {
        if truncated {
            return Err(Status::failed_precondition(format!(
                "cannot prove namespace {id} is empty: the {view} view was truncated",
            )));
        }
        if entities
            .iter()
            .filter_map(|se| trogon_atlas_store::refs::entity_id(&se.entity))
            .any(|e| e.namespace == id.as_str())
        {
            return Err(Status::failed_precondition(format!(
                "namespace {id} still holds entities on {view}",
            )));
        }
        Ok(())
    }

    /// The owner a registration lands under.
    ///
    /// A bound caller may only register inside its own subtree, and may leave
    /// the field empty to mean exactly that. An unbound caller may name any
    /// owner, and gets [`DEFAULT_OWNER`] when it names none.
    fn resolve_write_parent(vis: &Visibility, requested: &str) -> Result<OwnerId, Status> {
        let requested = requested.trim();
        match vis.owner() {
            Some(owner) => {
                if requested.is_empty() || requested == owner.as_str() {
                    Ok(owner.clone())
                } else {
                    Err(Status::permission_denied(format!(
                        "caller is bound to parent {owner} and may not register under \
                         {requested:?}",
                    )))
                }
            }
            None if requested.is_empty() => OwnerId::parse(DEFAULT_OWNER)
                .map_err(|e| Status::internal(format!("default owner is invalid: {e}"))),
            None => OwnerId::parse(requested)
                .map_err(|e| Status::invalid_argument(format!("invalid parent: {e}"))),
        }
    }

    /// Where `info`'s branch sits relative to baseline as a whole: its fork
    /// point plus the baseline changesets recorded after it, newest first.
    ///
    /// Walks the changeset log backwards from newest until it reaches the
    /// fork point, so the cost is proportional to how far behind the branch
    /// is, not to the size of the log. A branch with no fork point (cut
    /// before the pointer existed, or from a store with no attributed write
    /// history) reports no ancestry rather than claiming the entire log
    /// landed after it.
    async fn branch_ancestry(
        &self,
        info: &trogon_atlas_store::store::BranchInfo,
    ) -> Result<pb::BranchAncestry, Status> {
        let Some(fork) = info.fork_changeset_id.as_deref() else {
            return Ok(pb::BranchAncestry::default());
        };
        let mut behind: Vec<pb::Changeset> = Vec::new();
        let mut cursor: Option<String> = None;
        let mut behind_truncated = false;
        loop {
            let page = self
                .store
                .list_changesets(ChangesetPage {
                    before: cursor.as_deref(),
                    limit: BRANCH_BEHIND_CAP,
                    scope: ChangesetScope::Baseline,
                    namespace: None,
                })
                .await
                .map_err(store_err)?;
            let exhausted = page.len() < BRANCH_BEHIND_CAP;
            cursor = page.last().map(|record| record.id.clone());
            for record in page {
                // Ids are UUIDv7: lexicographic order is chronological, so
                // reaching the fork point ends the walk. `<=` rather than
                // `==` so a fork point that was purged out from under us
                // still terminates instead of draining the whole log.
                if record.id.as_str() <= fork {
                    return Ok(pb::BranchAncestry {
                        fork_changeset_id: fork.to_owned(),
                        behind,
                        behind_truncated: false,
                    });
                }
                if behind.len() >= BRANCH_BEHIND_CAP {
                    behind_truncated = true;
                    break;
                }
                behind.push(changeset_to_proto(record));
            }
            if behind_truncated || exhausted || cursor.is_none() {
                break;
            }
        }
        Ok(pb::BranchAncestry {
            fork_changeset_id: fork.to_owned(),
            behind,
            behind_truncated,
        })
    }

    /// Move a merged-but-kept branch's fork point up to the merge it just
    /// produced (`landed`), or to the newest baseline changeset when the
    /// merge landed nothing because everything had already converged.
    ///
    /// Without this a branch kept across a merge immediately reports itself
    /// behind by its own merge, which is the one answer that is certainly
    /// wrong: its deltas were purged, so there is nothing left to reconcile.
    ///
    /// `landed` may name a changeset whose append was lost. That is harmless:
    /// the ancestry walk compares ids as positions and stops at the first one
    /// ordered at or below the fork point, so a fork point with no row behind
    /// it still terminates the walk.
    async fn catch_up_kept_branch(&self, name: &str, landed: Option<&str>) -> Result<(), Status> {
        let target = match landed {
            Some(id) => Some(id.to_owned()),
            None => self
                .store
                .newest_baseline_changeset()
                .await
                .map_err(store_err)?,
        };
        if let Some(target) = target {
            self.store
                .set_branch_fork_point(name, &target)
                .await
                .map_err(store_err)?;
        }
        self.note_write(Some(name), true);
        Ok(())
    }

    /// Look one branch up by name, or `NotFound`.
    async fn require_branch(
        &self,
        name: &str,
    ) -> Result<trogon_atlas_store::store::BranchInfo, Status> {
        self.store
            .list_branches()
            .await
            .map_err(store_err)?
            .into_iter()
            .find(|b| b.name == name)
            .ok_or_else(|| branch_not_found(name))
    }

    /// Classify one raw branch delta row against the *current* baseline
    /// (Phase 2: Review and merge). See `docs/explanation/branching.md`,
    /// "Merge conflicts", for the full decision table this implements.
    /// Classify a single branch delta against the live baseline.
    ///
    /// Returns the diff entry plus the freshly-read baseline etag paired
    /// with `theirs` (`None` when the baseline has no such key). The etag
    /// is not part of `BranchDiffEntry` on the wire; `update_branch` needs
    /// it to rebase a delta's `base_etag` forward to the CURRENT baseline
    /// revision, not the stale one recorded when the delta was created.
    async fn classify_branch_delta(
        &self,
        delta: trogon_atlas_store::store::BranchDeltaEntry,
    ) -> Result<(pb::BranchDiffEntry, Option<String>), Status> {
        let entity_ref = pb::EntityRef {
            kind: delta.kind as i32,
            id: Some(delta.id.clone()),
        };
        let current = self.store.get(delta.kind, &delta.id, None).await;
        let (theirs, theirs_etag) = match current {
            Ok(stored) => (Some(stored.entity), Some(stored.etag)),
            Err(trogon_atlas_store::error::StoreError::NotFound) => (None, None),
            Err(e) => return Err(store_err(e)),
        };

        let baseline_moved = match (&delta.base, &theirs) {
            (None, None) => false,
            (None, Some(_)) | (Some(_), None) => true,
            (Some(base), Some(theirs_entity)) => !connection_state_equal(base, theirs_entity),
        };

        let status = if delta.tombstone {
            if theirs.is_none() && delta.base.is_none() {
                // The branch created this key and later deleted it. Baseline
                // never had it, so both sides currently have nothing.
                pb::branch_diff_entry::Status::Converged
            } else if !baseline_moved {
                pb::branch_diff_entry::Status::Deleted
            } else if theirs.is_some() {
                pb::branch_diff_entry::Status::ConflictEditDelete
            } else {
                // Baseline already deleted it too: converges to nothing.
                pb::branch_diff_entry::Status::Converged
            }
        } else if delta.base.is_none() {
            // First touch on the branch created this key.
            if theirs.is_none() {
                pb::branch_diff_entry::Status::Added
            } else {
                // Baseline gained the same key after the branch forked with
                // no base recorded (created independently); treat as an
                // edit/edit conflict unless content converged.
                let ours_entity = delta.ours.as_ref();
                let converged = ours_entity
                    .zip(theirs.as_ref())
                    .is_some_and(|(o, t)| connection_state_equal(o, t));
                if converged {
                    pb::branch_diff_entry::Status::Converged
                } else {
                    pb::branch_diff_entry::Status::ConflictEditEdit
                }
            }
        } else if !baseline_moved {
            pb::branch_diff_entry::Status::Changed
        } else {
            match (&delta.ours, &theirs) {
                (Some(ours), Some(theirs_entity)) => {
                    if connection_state_equal(ours, theirs_entity) {
                        pb::branch_diff_entry::Status::Converged
                    } else {
                        pb::branch_diff_entry::Status::ConflictEditEdit
                    }
                }
                (Some(_), None) => pb::branch_diff_entry::Status::ConflictDeleteEdit,
                (None, _) => {
                    // `ours` absent but not a tombstone is not a valid delta
                    // shape; treat conservatively as a conflict so it is
                    // never silently dropped or landed.
                    pb::branch_diff_entry::Status::ConflictEditEdit
                }
            }
        };

        let incarnation_conflict = delta
            .base
            .as_ref()
            .and_then(|base| base.system.as_ref())
            .zip(theirs.as_ref().and_then(|theirs| theirs.system.as_ref()))
            .is_some_and(|(base, current)| {
                !base.uid.is_empty() && !current.uid.is_empty() && base.uid != current.uid
            });
        let is_edit_edit = matches!(status, pb::branch_diff_entry::Status::ConflictEditEdit);
        let mut conflict_field_paths = if is_edit_edit {
            match (&delta.ours, &theirs) {
                (Some(ours), Some(theirs_entity)) => {
                    conflict_field_paths(ours, theirs_entity).unwrap_or_default()
                }
                _ => Vec::new(),
            }
        } else {
            Vec::new()
        };

        if incarnation_conflict && is_edit_edit {
            conflict_field_paths.push("system.uid".into());
        }

        // A three-way merge needs all three sides. An edit/edit conflict
        // without a recorded `base` is the independent-creation case: both
        // sides authored the key from nothing, and there is no common
        // ancestor to attribute either side's fields to.
        let auto_merged = match (is_edit_edit, &delta.base, &delta.ours, &theirs) {
            (true, Some(base), Some(ours), Some(theirs_entity)) if !incarnation_conflict => {
                match crate::merge3::three_way(base, ours, theirs_entity) {
                    Ok(crate::merge3::Merge3::Merged(entity)) => Some(*entity),
                    Ok(crate::merge3::Merge3::Conflict(_)) => None,
                    Err(err) => {
                        tracing::debug!(error = %err, "structural three-way merge unavailable");
                        None
                    }
                }
            }
            _ => None,
        };

        let state = pb::BranchEntryState {
            base_etag: delta.base_etag.clone(),
            ours_etag: delta.etag,
            theirs_etag: theirs_etag.clone().unwrap_or_default(),
        };
        Ok((
            pb::BranchDiffEntry {
                r#ref: Some(entity_ref),
                status: status as i32,
                base: delta.base,
                base_etag: delta.base_etag,
                ours: delta.ours,
                theirs,
                conflict_field_paths,
                auto_merged,
                state: Some(state),
            },
            theirs_etag,
        ))
    }

    async fn mirror_apply(&self, batch: MirrorBatch) {
        if let Some(mirror) = self.git_mirror.as_ref() {
            use tracing::Instrument as _;
            let fut = async {
                if let Err(err) = mirror.apply(batch).await {
                    tracing::warn!(error = %err, "git mirror apply failed");
                    self.metrics.record_git_mirror_failure();
                }
            };
            fut.instrument(tracing::info_span!("mirror_apply")).await;
        }
    }

    async fn mirror_source_current(&self, marker: &pb::SourceCommitMarker, principal: &str) {
        if marker.branch.is_some() || self.git_mirror.is_none() {
            return;
        }
        let mut changes = Vec::with_capacity(marker.values.len());
        for value in &marker.values {
            let Some(owner) = value
                .observed
                .as_ref()
                .and_then(|observed| observed.owner.as_ref())
            else {
                tracing::warn!("source mirror owner is unavailable");
                self.metrics.record_git_mirror_failure();
                return;
            };
            let (Ok(kind), Some(id)) = (pb::EntityKind::try_from(owner.kind), owner.id.as_ref())
            else {
                tracing::warn!("source mirror identity is unavailable");
                self.metrics.record_git_mirror_failure();
                return;
            };
            match self.store.get(kind, id, None).await {
                Ok(current) => changes.push(MirrorChange::Put(current.entity)),
                Err(trogon_atlas_store::StoreError::NotFound) => {
                    changes.push(MirrorChange::Delete {
                        kind,
                        id: id.clone(),
                    });
                }
                Err(error) => {
                    tracing::warn!(error = %error, "source mirror current-state read failed");
                    self.metrics.record_git_mirror_failure();
                    return;
                }
            }
        }
        if !changes.is_empty() {
            self.mirror_apply(MirrorBatch {
                message: git_mirror::batch_commit_message(changes.len()),
                changes,
                author: MirrorAuthor {
                    name: principal.to_owned(),
                    email: format!("{principal}@trogon-atlas"),
                },
            })
            .await;
        }
    }

    /// Seed the live search index from a full store snapshot on first use.
    /// The store scan happens entirely outside the mutation lock so writers are
    /// never blocked by index initialization. The ready flag is set with a
    /// `compare_exchange` so only the first concurrent winner publishes the index.
    pub async fn ensure_search_index(&self) -> Result<(), Status> {
        if self.search_ready.load(Ordering::Acquire) {
            return Ok(());
        }
        // Build the index without holding any lock; a concurrent caller may
        // do the same work and that is acceptable -- the last compare_exchange
        // winner's index is the one that gets used.
        let all = self
            .store
            .list(ListFilter::default(), Some(MAX_PROJECTION_ENTITIES), None)
            .await
            .map_err(store_err)?;
        // replace_all acquires a parking_lot mutex and calls writer.commit()
        // (blocking I/O); push onto the blocking pool so we do not stall the
        // async runtime for the duration of the Tantivy commit.
        let index = self.search_index.clone();
        tokio::task::spawn_blocking(move || index.replace_all(&all))
            .await
            .map_err(|e| Status::internal(format!("search index build task panicked: {e}")))?
            .map_err(|e| Status::internal(format!("search index build failed: {e}")))?;
        // Atomically publish. If another task already set the flag, this
        // is a no-op; either index is valid.
        let _ =
            self.search_ready
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire);
        Ok(())
    }

    /// Shared handles needed to warm up the search index in the background.
    /// `main.rs` clones these before consuming `self` into the tonic server
    /// so the first `SearchEntities` caller does not pay the full
    /// `list + replace_all` cost.
    pub fn search_warmup_handles(
        &self,
    ) -> (
        Arc<dyn Store>,
        Arc<crate::search::SearchIndex>,
        Arc<AtomicBool>,
    ) {
        (
            self.store.clone(),
            self.search_index.clone(),
            self.search_ready.clone(),
        )
    }

    /// Index maintenance must never fail a mutation; on error the index is
    /// marked stale and rebuilt on the next search. The Tantivy writer holds
    /// a `parking_lot` mutex and calls `commit()` which is blocking I/O; push the
    /// call onto the `spawn_blocking` pool so it does not stall the async runtime.
    fn search_apply_put(&self, entity: &pb::Entity) {
        if !self.search_ready.load(Ordering::Acquire) {
            return;
        }
        let index = self.search_index.clone();
        let ready = self.search_ready.clone();
        let metrics = self.metrics.clone();
        let entity = entity.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(err) = index.apply_put(&entity) {
                tracing::warn!(error = %err, "search index put failed; index will rebuild");
                ready.store(false, Ordering::Release);
                metrics.record_search_index_error();
            }
        });
    }

    fn search_apply_delete(&self, kind: pb::EntityKind, id: &pb::Id) {
        if !self.search_ready.load(Ordering::Acquire) {
            return;
        }
        let index = self.search_index.clone();
        let ready = self.search_ready.clone();
        let metrics = self.metrics.clone();
        let id = id.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(err) = index.apply_delete(kind, &id) {
                tracing::warn!(error = %err, "search index delete failed; index will rebuild");
                ready.store(false, Ordering::Release);
                metrics.record_search_index_error();
            }
        });
    }

    /// Apply each successful outcome of a `batch_apply` to the
    /// downstream side-effect channels: the search index and the git
    /// mirror. Change records are already written atomically by
    /// `batch_apply` itself; this method handles only the non-durable
    /// side effects. The lock is held by the caller.
    async fn apply_batch_side_effects(
        &self,
        metas: &[OpMetaLike],
        outcomes: &[MutationOutcome],
        author: MirrorAuthor,
    ) {
        let mut mirror_changes: Vec<MirrorChange> = Vec::with_capacity(metas.len());
        for (meta, oc) in metas.iter().zip(outcomes.iter()) {
            match oc {
                // Side effects see the entity AS STORED (system stamp
                // included) so the git mirror stays byte-faithful to the
                // store, not to whatever the client happened to send.
                MutationOutcome::Wrote { entity, .. } => {
                    self.search_apply_put(entity);
                    mirror_changes.push(MirrorChange::Put(entity.clone()));
                }
                // A skipped write changed nothing downstream.
                MutationOutcome::Noop { .. } => {}
                MutationOutcome::Deleted => {
                    self.search_apply_delete(meta.kind, &meta.id);
                    mirror_changes.push(MirrorChange::Delete {
                        kind: meta.kind,
                        id: meta.id.clone(),
                    });
                }
            }
        }
        if !mirror_changes.is_empty() {
            self.mirror_apply(MirrorBatch {
                message: git_mirror::batch_commit_message(mirror_changes.len()),
                changes: mirror_changes,
                author,
            })
            .await;
        }
    }

    /// Append the durable record of what this RPC landed.
    ///
    /// Called after the entity writes commit, with the ops that actually
    /// landed. A changeset that changed nothing (every write a no-op, or a
    /// dry run) is not recorded: an empty changeset is noise, not history.
    ///
    /// A failed append is logged and counted, not returned. The writes are
    /// already durable; failing the RPC here would tell the caller their
    /// mutation did not happen when it did. The window this leaves is
    /// narrower than the change feed's: losing a changeset takes a KV write
    /// failing on a store that just accepted the entity writes, whereas the
    /// change feed drops events whenever a publish exhausts its retries.
    /// Watch `trogon_atlas.changesets.lost` alongside
    /// `trogon_atlas.store.change_events.lost`.
    async fn record_changeset(&self, changeset: PendingChangeset, message: String) {
        if changeset.ops.is_empty() {
            return;
        }
        let touches_models = changeset
            .ops
            .iter()
            .any(|op| op.entity_ref.kind == pb::EntityKind::EventModel as i32);
        self.note_entity_write(changeset.branch.as_deref(), touches_models)
            .await;
        let record = changeset.into_record(message);
        if let Err(err) = self.store.append_changeset(&record).await {
            self.metrics.record_changeset_lost();
            tracing::error!(
                changeset_id = %record.id,
                rpc = %record.rpc,
                op_count = record.ops.len(),
                error = %err,
                "changeset append failed after the writes committed; \
                 those changes have no durable attribution"
            );
        }
    }

    /// One identity's protection, with a failed lookup folded into
    /// `Unknown` so every caller fails closed the same way.
    async fn protection_state(&self, identity: &EntityIdentity) -> ProtectionState {
        match self.store.get_protection(identity).await {
            Ok(state) => state,
            Err(e) => ProtectionState::unreadable(identity.clone(), &e),
        }
    }

    /// Refuse a write that would change any protected identity among
    /// `refs`, looking each one up on its own; nothing scans the registry.
    /// Every write route calls this inside its existing mutation-lock
    /// section, so a concurrent `ProtectEntity` either lands first and is
    /// seen here or lands after the write completes. An identity whose state
    /// cannot be read is refused too, with its own reason, so a caller can
    /// tell "protected" from "could not check". It applies to admins as
    /// well, because lifting protection is a separate, audited act.
    async fn refuse_protected<'a, I>(&self, refs: I) -> Result<(), Status>
    where
        I: IntoIterator<Item = (pb::EntityKind, &'a pb::Id)>,
    {
        let wanted: Vec<EntityIdentity> = refs
            .into_iter()
            .filter_map(|(kind, id)| EntityIdentity::of(kind, id))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut protected = Vec::new();
        let mut unknown = Vec::new();
        for chunk in wanted.chunks(PROTECTION_LOOKUP_CONCURRENCY) {
            let lookups: Vec<_> = chunk.iter().map(|i| self.protection_state(i)).collect();
            for state in futures::future::join_all(lookups).await {
                match state {
                    ProtectionState::Unprotected => {}
                    ProtectionState::Protected(stored) => protected.push(stored.record),
                    ProtectionState::Unknown(u) => unknown.push(u),
                }
            }
        }
        if !protected.is_empty() {
            protected.sort_by(|a, b| a.identity.cmp(&b.identity));
            return Err(crate::conv::entity_protected(&protected));
        }
        if !unknown.is_empty() {
            unknown.sort_by(|a, b| a.identity.cmp(&b.identity));
            return Err(crate::conv::protection_state_unknown(&unknown));
        }
        Ok(())
    }

    /// Refuse a baseline write to a record only an approver may land. Every
    /// write route but `MergeBranch` calls it, and it binds admins too: the
    /// one way in is a merge an approver signed off or a grant holder
    /// bypasses with a reason. Branch writes
    /// pass, because a branch is where a record is drafted. A route that
    /// replays receipts asks only when it has none to replay, since a write
    /// that landed before the requirement existed changes nothing again.
    fn refuse_unapproved<'a>(
        &self,
        branch: Option<&str>,
        refs: impl IntoIterator<Item = (pb::EntityKind, &'a pb::Id)>,
    ) -> Result<(), Status> {
        if branch.is_some() || self.approval.is_off() {
            return Ok(());
        }
        let governed = self.approval.governed(refs);
        if governed.is_empty() {
            return Ok(());
        }
        Err(crate::conv::approval_required(&governed, None))
    }

    /// Decide whether this merge may land the records that need an approver.
    /// A dry run that claims nothing is told what approving takes instead of
    /// being refused, because that is how a reviewer learns the digest.
    async fn judge_landing_approval(
        &self,
        principal: Option<&crate::auth::Principal>,
        metas: &[OpMetaLike],
        req: &pb::MergeBranchRequest,
        vis: &Visibility,
    ) -> Result<LandingJudgement, Status> {
        let claimed = Claimed::parse(&req.approval_digest, &req.approval_bypass_reason)
            .map_err(Status::invalid_argument)?;
        let governed = self
            .approval
            .governed(metas.iter().map(|m| (m.kind, &m.id)));
        if governed.is_empty() && !matches!(claimed, Claimed::Approval(_)) {
            return Ok(LandingJudgement::default());
        }
        self.require_governed_sources(metas).await?;
        self.require_ordered_history(metas, !matches!(claimed, Claimed::Bypass(_)), vis)
            .await?;
        let digest = crate::approval::landing_digest(
            metas
                .iter()
                .map(|m| (m.kind, &m.id, m.entity.as_ref().filter(|_| m.is_put))),
        )
        .map_err(|e| Status::internal(format!("landing digest: {e}")))?;
        let beyond = |grant: fn(&crate::auth::Principal) -> &ApprovalGrant| match principal {
            Some(principal) => grant(principal).uncovered(&governed),
            None => governed.clone(),
        };
        let unapprovable = beyond(|p| &p.approves);
        let unbypassable = beyond(|p| &p.bypasses_approval);
        let approval = match claimed {
            Claimed::Nothing if req.dry_run => None,
            Claimed::Nothing => {
                return Err(crate::conv::approval_required(&governed, Some(digest)));
            }
            Claimed::Approval(_) if !unapprovable.is_empty() => {
                return Err(crate::conv::approval_not_granted(&unapprovable));
            }
            Claimed::Approval(named) if named != digest => {
                return Err(crate::conv::approval_stale(named, digest));
            }
            Claimed::Approval(digest) => Some(LandingApproval::Approved { digest }),
            Claimed::Bypass(_) if !unbypassable.is_empty() => {
                return Err(crate::conv::approval_bypass_not_granted(&unbypassable));
            }
            Claimed::Bypass(reason) => Some(LandingApproval::Bypassed { digest, reason }),
        };
        if governed.is_empty() {
            return Ok(LandingJudgement::default());
        }
        Ok(LandingJudgement {
            approval,
            terms: Some(pb::LandingApproval {
                digest: digest.to_hex(),
                entities: governed,
                caller_may_approve: unapprovable.is_empty(),
                caller_may_bypass: unbypassable.is_empty(),
            }),
        })
    }

    /// A record is approved together with its text and the files that text
    /// lists. One kept in a namespace that needs no approval could change
    /// afterwards, so it is refused. A text this merge does not write may be
    /// older than the requirement, so its files are checked as stored.
    async fn require_governed_sources(&self, metas: &[OpMetaLike]) -> Result<(), Status> {
        for meta in metas {
            if !meta.is_put || !self.approval.governs(meta.kind, &meta.id.namespace) {
                continue;
            }
            let Some(entity) = &meta.entity else {
                continue;
            };
            let vouched = self.require_governed_documents(meta.kind, &meta.id, entity)?;
            if meta.kind != pb::EntityKind::Decision {
                continue;
            }
            for text in vouched {
                let lands = metas
                    .iter()
                    .any(|other| other.kind == pb::EntityKind::Document && other.id == text);
                if lands {
                    continue;
                }
                // Admission refuses a record whose text is missing.
                if let Some(stored) = self.stored_document(&text).await? {
                    self.require_governed_documents(pb::EntityKind::Document, &text, &stored)?;
                }
            }
        }
        Ok(())
    }

    /// Hold the landing to what the history of a record depends on.
    async fn require_ordered_history(
        &self,
        metas: &[OpMetaLike],
        dates_required: bool,
        vis: &Visibility,
    ) -> Result<(), Status> {
        let stored = self.records_behind(metas).await?;
        let writes: Vec<_> = metas
            .iter()
            .map(|meta| crate::record_history::Write {
                kind: meta.kind,
                id: &meta.id,
                entity: meta.entity.as_ref().filter(|_| meta.is_put),
            })
            .collect();
        let Err(broken) =
            crate::record_history::check(&self.approval, &stored, &writes, dates_required)
        else {
            return Ok(());
        };
        let lens = self.lens(vis).await?;
        let used_by = broken
            .used_by
            .as_ref()
            .filter(|id| lens.admits(&id.namespace));
        Err(crate::conv::record_history_broken(&broken, used_by))
    }

    /// What is stored of the records a landing can affect. It reads the store
    /// and not the snapshot, whose entity cap would otherwise decide whether
    /// records can land at all, and it reads for every caller alike, because a
    /// record the caller cannot see can still depend on what they change.
    async fn records_behind(&self, metas: &[OpMetaLike]) -> Result<Vec<pb::Entity>, Status> {
        let governed = |kind| {
            metas
                .iter()
                .filter(move |meta| meta.kind == kind)
                .filter(|meta| self.approval.governs(meta.kind, &meta.id.namespace))
        };
        let mut stored = Vec::new();
        let mut rewrites = false;
        for meta in governed(pb::EntityKind::Document) {
            let Some(before) = self.stored_document(&meta.id).await? else {
                continue;
            };
            let after = meta.entity.as_ref().filter(|_| meta.is_put);
            rewrites |= crate::record_history::changes_content(&before, after);
            stored.push(before);
        }

        if !rewrites {
            let families: std::collections::BTreeSet<(&str, &str)> =
                governed(pb::EntityKind::Decision)
                    .map(|meta| (meta.id.namespace.as_str(), meta.id.slug.as_str()))
                    .collect();
            for (namespace, slug) in families {
                stored.extend(
                    self.stored_decisions(&[namespace.to_string()], Some(slug))
                        .await?,
                );
            }
            return Ok(stored);
        }
        // Any record can use a Document that changes, as its text or through
        // the files its text lists.
        let decisions = self.stored_decisions(&[], None).await?;
        let mut texts: std::collections::BTreeMap<(String, String, u64), pb::Id> = decisions
            .iter()
            .filter_map(|decision| crate::approval::vouched_documents(decision).ok())
            .flatten()
            .map(|id| ((id.namespace.clone(), id.slug.clone(), id.version), id))
            .collect();
        for meta in governed(pb::EntityKind::Document) {
            texts.remove(&(
                meta.id.namespace.clone(),
                meta.id.slug.clone(),
                meta.id.version,
            ));
        }
        let texts: Vec<pb::Id> = texts.into_values().collect();
        for chunk in texts.chunks(PROTECTION_LOOKUP_CONCURRENCY) {
            let reads = chunk.iter().map(|id| self.stored_document(id));
            for text in futures::future::join_all(reads).await {
                stored.extend(text?);
            }
        }
        stored.extend(decisions);
        Ok(stored)
    }

    async fn stored_document(&self, id: &pb::Id) -> Result<Option<pb::Entity>, Status> {
        match self.store.get(pb::EntityKind::Document, id, None).await {
            Ok(row) => Ok(Some(row.entity)),
            Err(trogon_atlas_store::error::StoreError::NotFound) => Ok(None),
            Err(error) => Err(store_err(error)),
        }
    }

    /// Every stored version of the Decisions that need approval, in the given
    /// namespaces (all of them when empty). There is no cap: a partial answer
    /// would miss a record, and a refusal would let the size of the catalog
    /// decide whether records can land.
    async fn stored_decisions(
        &self,
        namespaces: &[String],
        slug: Option<&str>,
    ) -> Result<Vec<pb::Entity>, Status> {
        let rows = self
            .store
            .list(
                ListFilter {
                    kinds: &[pb::EntityKind::Decision],
                    namespaces,
                    slug,
                    latest_versions_only: false,
                },
                None,
                None,
            )
            .await
            .map_err(store_err)?;
        Ok(rows
            .into_iter()
            .map(|row| row.entity)
            .filter(|entity| {
                entity_id(entity).is_ok_and(|id| {
                    self.approval
                        .governs(pb::EntityKind::Decision, &id.namespace)
                })
            })
            .collect())
    }

    /// The Documents this entity vouches for, once each of them needs approval
    /// to change.
    fn require_governed_documents(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        entity: &pb::Entity,
    ) -> Result<Vec<pb::Id>, Status> {
        let vouched =
            crate::approval::vouched_documents(entity).map_err(Status::invalid_argument)?;
        let open = vouched.iter().find(|document| {
            !self
                .approval
                .governs(pb::EntityKind::Document, &document.namespace)
        });
        match open {
            Some(open) => Err(crate::conv::approval_source_ungoverned(kind, id, open)),
            None => Ok(vouched),
        }
    }

    /// Strip any `ProtectionAnnotation` from a proposed entity and decide
    /// whether to act on it. Only an authenticated admin writing baseline is
    /// heard; anyone else's annotation is dropped, so an imported model
    /// cannot grant itself protection.
    fn honored_protection(
        entity: &mut pb::Entity,
        principal: Option<&crate::auth::Principal>,
        branch: Option<&str>,
    ) -> Result<Option<ProtectionReason>, Status> {
        let Some(request) = crate::protection::take_request(entity) else {
            return Ok(None);
        };
        if branch.is_some() || !crate::protection::is_authenticated_admin(principal) {
            return Ok(None);
        }
        ProtectionReason::parse(&request.reason)
            .map(Some)
            .map_err(store_err)
    }

    /// Who may set or lift protection: an authenticated, non-anonymous
    /// admin, acting on baseline. Without an auth stack there is no one to
    /// attribute the change to, so this fails closed.
    fn require_protection_admin<'p>(
        principal: Option<&'p crate::auth::Principal>,
        branch: Option<&str>,
    ) -> Result<&'p crate::auth::Principal, Status> {
        if branch.is_some() {
            return Err(Status::failed_precondition(
                "protection applies to an identity on every branch; send it without \
                 x-trogon-atlas-branch",
            ));
        }
        match principal {
            Some(p) if crate::protection::is_authenticated_admin(Some(p)) => Ok(p),
            _ => Err(Status::permission_denied(
                "only an authenticated admin may set or lift entity protection",
            )),
        }
    }

    /// Register protection for `identity` inside `changeset`, so the audit
    /// record and whatever write accompanies it share one changeset. Call
    /// under the mutation lock, on baseline. `None` when it was already
    /// protected.
    async fn protect_identity(
        &self,
        identity: EntityIdentity,
        reason: ProtectionReason,
        version: u64,
        changeset: &mut PendingChangeset,
    ) -> Result<Option<StoredProtection>, Status> {
        let record = ProtectionRecord {
            identity,
            reason,
            protected_by: changeset.author.clone(),
            protected_at: format_utc(OffsetDateTime::now_utc(), TimestampPrecision::Milliseconds),
            changeset_id: changeset.id.clone(),
        };
        let revision = match self.store.put_protection(&record).await {
            Ok(revision) => revision,
            Err(trogon_atlas_store::error::StoreError::AlreadyExists) => return Ok(None),
            Err(e) => match self.protection_state(&record.identity).await {
                // The registry write timed out or failed after landing.
                ProtectionState::Protected(stored)
                    if stored.record.changeset_id == changeset.id =>
                {
                    stored.revision
                }
                _ => return Err(store_err(e)),
            },
        };
        changeset.record_protection(ChangeKind::Protect, &record.identity, version);
        Ok(Some(StoredProtection { record, revision }))
    }

    /// Identities among `requested` that an earlier attempt of this same
    /// operation protected, each with the changeset that attempt recorded.
    /// The claim's digest proves the retry carries the very same writes, so
    /// they change nothing on these identities. A `NotApplied` attempt
    /// landed its content and then failed or could not confirm a protection
    /// step, so the retry may run to finish the job; an `Applied` one is
    /// replayed rather than refused by its own protection. Each lookup is
    /// per identity.
    async fn protections_resumed_by(
        &self,
        attempt: Option<&operation_receipts::OperationAttempt>,
        rpc: &str,
        operation_id: &str,
        author: &str,
        requested: &[&EntityIdentity],
    ) -> std::collections::BTreeMap<EntityIdentity, String> {
        let mut resumed = std::collections::BTreeMap::new();
        let Some(attempt) = attempt.filter(|_| !requested.is_empty()) else {
            return resumed;
        };
        let claimed_changeset_id = match self.store.get_operation(&attempt.claim_key).await {
            Ok(Some(record))
                if matches!(
                    record.status,
                    OperationStatus::NotApplied | OperationStatus::Applied
                ) && record.digest == attempt.digest
                    && record.rpc == rpc
                    && record.branch.is_none() =>
            {
                record.changeset_id
            }
            _ => return resumed,
        };
        for &identity in requested {
            let ProtectionState::Protected(stored) = self.protection_state(identity).await else {
                continue;
            };
            // The claim itself names the changeset that set this mark, which
            // holds even when that changeset's append was lost.
            if !claimed_changeset_id.is_empty()
                && stored.record.changeset_id == claimed_changeset_id
                && stored.record.protected_by == author
            {
                resumed.insert(identity.clone(), claimed_changeset_id.clone());
                continue;
            }
            let Ok(changeset) = self.store.get_changeset(&stored.record.changeset_id).await else {
                continue;
            };
            if changeset.rpc == rpc
                && changeset.branch.is_none()
                && changeset.author == author
                && stored.record.protected_by == author
                && changeset.operation_id.as_deref() == Some(operation_id)
            {
                resumed.insert(identity.clone(), changeset.id);
            }
        }
        resumed
    }

    /// The changeset in which an earlier attempt of this same operation
    /// landed its content before a later step failed, as its not-applied
    /// claim records it. The digest proves the retry carries the very same
    /// writes, and the changeset must carry this operation's own
    /// attribution. A changeset whose append was lost cannot be checked, so
    /// the claim stands for it, as in `protections_resumed_by`: callers still
    /// confirm the revision rows that changeset id wrote.
    async fn content_landed_by(
        &self,
        attempt: Option<&operation_receipts::OperationAttempt>,
        rpc: &str,
        operation_id: &str,
        author: &str,
    ) -> Option<String> {
        let attempt = attempt?;
        let record = match self.store.get_operation(&attempt.claim_key).await {
            Ok(Some(record))
                if record.status == OperationStatus::NotApplied
                    && !record.changeset_id.is_empty()
                    && record.digest == attempt.digest
                    && record.rpc == rpc
                    && record.branch.is_none() =>
            {
                record
            }
            _ => return None,
        };
        match self.store.get_changeset(&record.changeset_id).await {
            Ok(changeset) => (changeset.rpc == rpc
                && changeset.branch.is_none()
                && changeset.author == author
                && changeset.operation_id.as_deref() == Some(operation_id))
            .then_some(changeset.id),
            Err(trogon_atlas_store::error::StoreError::NotFound) => Some(record.changeset_id),
            Err(_) => None,
        }
    }

    /// What `changeset_id` left at `kind`/`id` on baseline, when that is
    /// still what the store holds: `Some(Some(_))` for the entity it wrote,
    /// `Some(None)` for a key it deleted, `None` once anything moved since.
    async fn still_as_landed(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        changeset_id: &str,
    ) -> Option<Option<trogon_atlas_store::store::StoredEntity>> {
        let revision = self
            .store
            .get_entity_revision(kind, id, changeset_id, None)
            .await
            .ok()?;
        let current = match self.store.get(kind, id, None).await {
            Ok(current) => Some(current),
            Err(trogon_atlas_store::error::StoreError::NotFound) => None,
            Err(_) => return None,
        };
        match (revision.after, current) {
            (Some(after), Some(current)) if after == current.entity => Some(Some(current)),
            (None, None) => Some(None),
            _ => None,
        }
    }

    /// The content an earlier attempt of this `PutEntity` landed, when it is
    /// still current, with the changeset that landed it.
    async fn put_landed_by(
        &self,
        attempt: Option<&operation_receipts::OperationAttempt>,
        operation_id: &str,
        author: &str,
        kind: pb::EntityKind,
        id: &pb::Id,
    ) -> Option<(String, trogon_atlas_store::store::StoredEntity)> {
        let changeset_id = self
            .content_landed_by(attempt, "PutEntity", operation_id, author)
            .await?;
        let current = self.still_as_landed(kind, id, &changeset_id).await??;
        Some((changeset_id, current))
    }

    /// The outcomes an earlier attempt of this `BatchMutate` landed, when
    /// every op's result is still current, with the changeset that landed
    /// them.
    async fn batch_landed_by(
        &self,
        attempt: Option<&operation_receipts::OperationAttempt>,
        operation_id: &str,
        author: &str,
        metas: &[OpMetaLike],
    ) -> Option<(String, Vec<MutationOutcome>)> {
        let changeset_id = self
            .content_landed_by(attempt, "BatchMutate", operation_id, author)
            .await?;
        let mut outcomes = Vec::with_capacity(metas.len());
        for meta in metas {
            let outcome = match self
                .still_as_landed(meta.kind, &meta.id, &changeset_id)
                .await?
            {
                Some(current) if meta.is_put => MutationOutcome::Noop {
                    etag: current.etag,
                    entity: current.entity,
                },
                None if !meta.is_put => MutationOutcome::Deleted,
                _ => return None,
            };
            outcomes.push(outcome);
        }
        Some((changeset_id, outcomes))
    }

    /// Turns each `Create` that an earlier attempt of this `BatchMutate`
    /// already landed, and that is still as that attempt left it, into a
    /// `Put` of the same entity. The store then sees an unchanged write
    /// instead of failing the whole batch as already existing, while every
    /// other op still faces its own preconditions.
    async fn creates_landed_as_puts(
        &self,
        attempt: Option<&operation_receipts::OperationAttempt>,
        operation_id: &str,
        author: &str,
        metas: &[OpMetaLike],
        mutations: &mut [MutationOp],
    ) {
        let Some(changeset_id) = self
            .content_landed_by(attempt, "BatchMutate", operation_id, author)
            .await
        else {
            return;
        };
        for (meta, op) in metas.iter().zip(mutations) {
            let MutationOp::Create { kind, entity } = op else {
                continue;
            };
            if matches!(
                self.still_as_landed(meta.kind, &meta.id, &changeset_id)
                    .await,
                Some(Some(_))
            ) {
                *op = MutationOp::Put {
                    kind: *kind,
                    entity: entity.clone(),
                    if_match: None,
                    force: false,
                };
            }
        }
    }

    /// Whether applying `op` to `id` on baseline would leave what is stored
    /// there exactly as it is. Anything that cannot be confirmed counts as a
    /// change.
    async fn rewrite_leaves_unchanged(&self, id: &pb::Id, op: &MutationOp) -> bool {
        let kind = match op {
            MutationOp::Create { kind, .. }
            | MutationOp::Put { kind, .. }
            | MutationOp::Delete { kind, .. } => *kind,
        };
        let current = match self.store.get(kind, id, None).await {
            Ok(current) => Some(current.entity),
            Err(trogon_atlas_store::error::StoreError::NotFound) => None,
            Err(_) => return false,
        };
        match (op, current) {
            (MutationOp::Put { force: true, .. } | MutationOp::Create { .. }, _)
            | (MutationOp::Put { .. }, None) => false,
            (MutationOp::Put { entity, .. }, Some(current)) => {
                trogon_atlas_core::connection_persistence::prepare_entity(Some(&current), entity)
                    .is_ok_and(|prepared| {
                        trogon_atlas_core::semantically_equal(&current, &prepared)
                    })
            }
            (MutationOp::Delete { .. }, current) => current.is_none(),
        }
    }

    /// The latest stored version of `identity` on baseline, through the
    /// caller's lens.
    async fn latest_of(
        &self,
        lens: &Lens,
        identity: &EntityIdentity,
    ) -> Result<Option<pb::Id>, Status> {
        let latest = get_latest_version_with_cap(
            &self.store,
            lens,
            identity.kind(),
            identity.namespace(),
            identity.slug(),
            MAX_PROJECTION_ENTITIES,
            None,
        )
        .await?;
        Ok(latest.and_then(|entity| entity_id(&entity).ok().cloned()))
    }

    /// Builds the failure response for a `batch_apply` that rejected an
    /// op. Both the dry-run and real-apply branches of `batch_mutate`
    /// emit the same shape -- pulled out so the two stay aligned.
    ///
    /// Expects `err` to be `StoreError::BatchFailed`; any other variant
    /// is treated as an unknown batch failure at index 0. The issue
    /// message goes through `store_err` so backend detail stays in the
    /// server log. `code` is one of the reasons documented at
    /// `docs/reference/failure-reasons.md`, chosen by
    /// `batch_mutate_failure_code` from `mutations` and the failing op's
    /// own error, so a caller can branch on it instead of the prose in
    /// `message`.
    fn batch_failure_response(
        metas: &[OpMetaLike],
        mutations: &[MutationOp],
        err: trogon_atlas_store::error::StoreError,
    ) -> pb::BatchMutateResponse {
        let (index, source) = match err {
            trogon_atlas_store::error::StoreError::BatchFailed { index, source } => {
                (index, *source)
            }
            other => (0, other),
        };
        let code = Self::batch_mutate_failure_code(mutations, index, &source);
        let message = store_err(source).message().to_owned();
        // Bound-check `metas[index]`: defensively, a store that returns an
        // out-of-range index would panic the RPC. Fall back to a sentinel
        // subject; the message still carries `index` so the operator can
        // trace it.
        let subject = metas.get(index).map(|m| pb::EntityRef {
            kind: m.kind as i32,
            id: Some(m.id.clone()),
        });
        pb::BatchMutateResponse {
            invariant_check: None,
            status: pb::batch_mutate_response::Status::Failed as i32,
            results: Vec::new(),
            failed_op_index: i32::try_from(index).unwrap_or(i32::MAX),
            failure: vec![pb::ValidationIssue {
                severity: pb::validation_issue::Severity::Error as i32,
                code: code.into(),
                message,
                subject,
                subject_field: String::new(),
                ..Default::default()
            }],
            precondition_failure: None,
            operation_receipt: None,
            coverage: None,
            consequence_delta: None,
        }
    }

    /// A replayed `BatchMutate` is reported Applied with no per-op results
    /// rather than reconstructing one result per original op: the batch is
    /// one unit of idempotency, and `changeset_id` is enough for the caller
    /// to confirm it already landed.
    fn batch_replay(
        operation_id: &str,
        record: &OperationRecord,
    ) -> Result<Response<pb::BatchMutateResponse>, Status> {
        if record.status == OperationStatus::Rejected {
            return Err(operation_receipts::replay_rejected_status(record));
        }
        Ok(Response::new(pb::BatchMutateResponse {
            status: pb::batch_mutate_response::Status::Applied as i32,
            results: Vec::new(),
            failed_op_index: 0,
            failure: Vec::new(),
            precondition_failure: None,
            operation_receipt: Some(operation_receipts::replay_receipt(operation_id, record)),
            invariant_check: None,
            coverage: None,
            consequence_delta: None,
        }))
    }

    /// A replayed `PutEntity` reconstructs the current state rather than a
    /// byte-identical response: the entity may have moved on since the
    /// original call, and GetEntity-shaped data is the only honest answer to
    /// "what does it look like now". It re-ran no write-path suites.
    async fn put_replay(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        branch: Option<&str>,
        operation_id: &str,
        record: &OperationRecord,
    ) -> Result<Response<pb::PutEntityResponse>, Status> {
        if record.status == OperationStatus::Rejected {
            return Err(operation_receipts::replay_rejected_status(record));
        }
        let current = self.store.get(kind, id, branch).await.map_err(store_err)?;
        Ok(Response::new(pb::PutEntityResponse {
            no_op: false,
            etag: current.etag,
            entity: Some(current.entity),
            validation: Vec::new(),
            operation_receipt: Some(operation_receipts::replay_receipt(operation_id, record)),
            invariant_check: None,
            coverage: None,
            consequence_delta: None,
        }))
    }

    /// The best available `Status` for a `batch_failure_response`, used only
    /// to settle an operation receipt. `batch_failure_response` already
    /// collapses every store error into one "BATCH_OP_FAILED" issue, so this
    /// settles with the same generic code rather than re-deriving the
    /// original error's exact gRPC code from information the response no
    /// longer carries.
    fn batch_failure_status(resp: &pb::BatchMutateResponse) -> Status {
        let message = resp
            .failure
            .first()
            .map_or_else(|| "batch_mutate failed".to_owned(), |f| f.message.clone());
        Status::failed_precondition(message)
    }

    /// The `ValidationIssue.code` for a batch op failure: `STALE_PRECONDITION`
    /// when the op was refused because planned-against state moved,
    /// `ENTITY_NOT_FOUND` / `INVALID_OP` when the store names a more specific
    /// cause, and `BATCH_OP_FAILED` only as the fallback for everything else
    /// (a backend error, a lost change event, and similar causes that are
    /// not actionable by the caller beyond retrying).
    fn batch_mutate_failure_code(
        mutations: &[MutationOp],
        index: usize,
        source: &trogon_atlas_store::error::StoreError,
    ) -> &'static str {
        use trogon_atlas_store::error::StoreError;
        if Self::refused_precondition(mutations, index, source).is_some() {
            return "STALE_PRECONDITION";
        }
        match source {
            StoreError::NotFound => "ENTITY_NOT_FOUND",
            StoreError::InvalidArgument(_) => "INVALID_OP",
            _ => "BATCH_OP_FAILED",
        }
    }

    /// `batch_failure_response`'s `ENTITY_REFERENCED` case: a batch delete
    /// op whose mode defaults to (or asks for) `FAIL_IF_REFERENCED` found a
    /// referrer, so the whole batch is rejected before any op commits --
    /// the same refusal `delete_entity` gives a standalone caller. Runs
    /// before any operation_id is claimed, so a retry simply re-derives the
    /// same deterministic rejection rather than needing a stored receipt.
    fn batch_referenced_response(metas: &[OpMetaLike], index: usize) -> pb::BatchMutateResponse {
        let subject = metas.get(index).map(|m| pb::EntityRef {
            kind: m.kind as i32,
            id: Some(m.id.clone()),
        });
        pb::BatchMutateResponse {
            invariant_check: None,
            status: pb::batch_mutate_response::Status::Failed as i32,
            results: Vec::new(),
            failed_op_index: i32::try_from(index).unwrap_or(i32::MAX),
            failure: vec![pb::ValidationIssue {
                severity: pb::validation_issue::Severity::Error as i32,
                code: "ENTITY_REFERENCED".into(),
                message: "entity is referenced; pass mode=FORCE or repair referrers first".into(),
                subject,
                subject_field: String::new(),
                ..Default::default()
            }],
            precondition_failure: None,
            operation_receipt: None,
            coverage: None,
            consequence_delta: None,
        }
    }

    /// `batch_failure_response`, plus the structured precondition failure
    /// when the failed op was refused because the state it was planned
    /// against moved. Must run under the mutation lock so the reported
    /// actual etag is the one that refused the op.
    async fn batch_failure(
        &self,
        metas: &[OpMetaLike],
        mutations: &[MutationOp],
        err: trogon_atlas_store::error::StoreError,
        branch: Option<&str>,
        coverage: &pb::ValidationCoverage,
    ) -> Result<pb::BatchMutateResponse, Status> {
        use trogon_atlas_store::error::StoreError;
        let refused = match &err {
            StoreError::BatchFailed { index, source } => {
                Self::refused_precondition(mutations, *index, source)
            }
            _ => None,
        };
        let mut resp = Self::batch_failure_response(metas, mutations, err);
        resp.coverage = Some(coverage.clone());
        let Some((index, expected_etag)) = refused else {
            return Ok(resp);
        };
        let Some(meta) = metas.get(index) else {
            return Ok(resp);
        };
        let actual_etag = match self.store.get(meta.kind, &meta.id, branch).await {
            Ok(stored) => stored.etag,
            Err(StoreError::NotFound) => String::new(),
            Err(e) => return Err(store_err(e)),
        };
        resp.precondition_failure = Some(pb::PreconditionFailure {
            subject: Some(pb::EntityRef {
                kind: meta.kind as i32,
                id: Some(meta.id.clone()),
            }),
            expected_etag,
            actual_etag,
        });
        Ok(resp)
    }

    /// The failed op's index and the etag it expected, when the op was
    /// refused because the state it was planned against moved.
    fn refused_precondition(
        mutations: &[MutationOp],
        index: usize,
        source: &trogon_atlas_store::error::StoreError,
    ) -> Option<(usize, String)> {
        use trogon_atlas_store::error::StoreError;
        let expected_etag = match (mutations.get(index), source) {
            (Some(MutationOp::Create { .. }), StoreError::AlreadyExists) => String::new(),
            (
                Some(
                    MutationOp::Put {
                        if_match: Some(expected),
                        ..
                    }
                    | MutationOp::Delete {
                        if_match: Some(expected),
                        ..
                    },
                ),
                StoreError::EtagMismatch { .. } | StoreError::NotFound,
            ) => expected.clone(),
            _ => return None,
        };
        Some((index, expected_etag))
    }
}

/// Strip control characters (including newlines, CR, and other C0/C1 controls)
/// from a git author field and cap its length, preventing header-injection
/// in git commits.
fn sanitize_author_field(s: &str) -> String {
    const MAX_LEN: usize = 256;
    s.chars()
        .filter(|c| !c.is_control())
        .take(MAX_LEN)
        .collect()
}

/// Whether a Put `if_match` holds against the live etag for a dry-run preview.
///
/// Baseline apply parses `if_match` as `u64`, so `"01"` matches live `"1"`.
/// Branch overlay etags stay opaque and compare as exact strings.
fn put_if_match_holds(branch: Option<&str>, live: &str, if_match: &str) -> bool {
    if branch.is_some() {
        return live == if_match;
    }
    if live == if_match {
        return true;
    }
    match (live.parse::<u64>(), if_match.parse::<u64>()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Advisory strategic findings a merge leaves behind, at every severity: what
/// the landed contexts, domains and subdomains (and the entities they affect)
/// report in the post-merge world, plus what the landed deletions leave
/// dangling or unrealized. `pre_world` is the baseline before the merge. They
/// never block the merge; only the store-level checks do.
fn merge_strategic_findings(
    op_metas: &[OpMetaLike],
    pre_world: &[StoredEntity],
    post_world: &[StoredEntity],
) -> Vec<pb::ValidationIssue> {
    let changes: Vec<validation::StrategicChange> = op_metas
        .iter()
        .filter(|m| m.is_put && is_strategic_kind(m.kind))
        .map(|m| (m.kind, m.id.clone()))
        .collect();
    let mut findings: Vec<pb::ValidationIssue> =
        validation::strategic_issues_by_change(&changes, pre_world, post_world)
            .into_iter()
            .flatten()
            .collect();
    let deletions: Vec<validation::StrategicChange> = op_metas
        .iter()
        .filter(|m| !m.is_put && is_strategic_kind(m.kind))
        .map(|m| (m.kind, m.id.clone()))
        .collect();
    if !deletions.is_empty() {
        let before = world_after(pre_world, &put_changes(op_metas));
        findings.extend(
            validation::strategic_issues_for_deletes(&deletions, &before, post_world, &findings)
                .into_iter()
                .flatten(),
        );
    }
    findings
}

/// The puts of `metas` as world changes, in order.
fn put_changes(metas: &[OpMetaLike]) -> Vec<(pb::EntityKind, &pb::Id, Option<&pb::Entity>)> {
    metas
        .iter()
        .filter(|m| m.is_put)
        .map(|m| (m.kind, &m.id, m.entity.as_ref()))
        .collect()
}

/// The kinds whose write-time findings come from the strategic rules
/// (problem space and context map) rather than slice scenarios.
fn is_strategic_kind(kind: pb::EntityKind) -> bool {
    matches!(
        kind,
        pb::EntityKind::BoundedContext | pb::EntityKind::Domain | pb::EntityKind::Subdomain
    )
}

/// The store as it will be once `changes` landed: each put replaces the
/// stored entity with the same key (or joins the world), each `None` removes
/// it. Applied in order, so the last change to a key wins.
fn world_after(
    base: &[StoredEntity],
    changes: &[(pb::EntityKind, &pb::Id, Option<&pb::Entity>)],
) -> Vec<StoredEntity> {
    world_after_with(base, changes, |_, entity| entity.clone())
}

fn world_after_with(
    base: &[StoredEntity],
    changes: &[(pb::EntityKind, &pb::Id, Option<&pb::Entity>)],
    prepare: impl Fn(Option<&pb::Entity>, &pb::Entity) -> pb::Entity,
) -> Vec<StoredEntity> {
    let mut world: Vec<Option<StoredEntity>> = base.iter().cloned().map(Some).collect();
    let mut index: std::collections::HashMap<pb::EntityKey, usize> = base
        .iter()
        .enumerate()
        .filter_map(|(i, se)| {
            let kind = trogon_atlas_store::refs::entity_kind(&se.entity)?;
            let id = trogon_atlas_store::refs::entity_id(&se.entity)?;
            Some((pb::EntityKey::new(kind, id), i))
        })
        .collect();
    for (kind, id, entity) in changes {
        let key = pb::EntityKey::new(*kind, id);
        match (entity, index.get(&key).copied()) {
            (Some(entity), Some(at)) => {
                world[at] = Some(StoredEntity {
                    entity: prepare(world[at].as_ref().map(|stored| &stored.entity), entity),
                    etag: String::new(),
                });
            }
            (Some(entity), None) => {
                index.insert(key, world.len());
                world.push(Some(StoredEntity {
                    entity: prepare(None, entity),
                    etag: String::new(),
                }));
            }
            (None, Some(at)) => {
                world[at] = None;
                index.remove(&key);
            }
            (None, None) => {}
        }
    }
    world.into_iter().flatten().collect()
}

/// `base` after the overlay `outcomes`, each paired with the key it landed
/// on. Etags are dropped: the overlay's are not the store's.
fn world_with_outcomes<'a>(
    base: &[StoredEntity],
    keys: impl IntoIterator<Item = (pb::EntityKind, &'a pb::Id)>,
    outcomes: &[MutationOutcome],
) -> Vec<StoredEntity> {
    let changes: Vec<_> = keys
        .into_iter()
        .zip(outcomes)
        .filter_map(|((kind, id), outcome)| match outcome {
            MutationOutcome::Wrote { entity, .. } => Some((kind, id, Some(entity))),
            MutationOutcome::Deleted => Some((kind, id, None)),
            MutationOutcome::Noop { .. } => None,
        })
        .collect();
    world_after(base, &changes)
}

struct SnapshotDigest {
    snapshot_id: String,
    entity_count: u32,
    entries: Vec<pb::SnapshotEntry>,
}

pub(crate) fn snapshot_reader(vis: &Visibility) -> trogon_atlas_core::SnapshotReader {
    vis.owner().cloned().map_or(
        trogon_atlas_core::SnapshotReader::Everything,
        trogon_atlas_core::SnapshotReader::Owner,
    )
}

/// The question `GetSnapshotId` answers when the caller names no namespaces:
/// everything this reader can see.
pub(crate) fn readable_scope(vis: &Visibility) -> trogon_atlas_core::SnapshotScope {
    trogon_atlas_core::SnapshotScope::new(
        snapshot_reader(vis),
        trogon_atlas_core::NamespaceSelection::Readable,
    )
}

/// Content identity of `all`, restricted to the namespaces `scope` declares.
fn snapshot_digest(
    all: &[StoredEntity],
    scope: &trogon_atlas_core::SnapshotScope,
    include_entries: bool,
) -> Result<SnapshotDigest, Status> {
    let in_scope = all.iter().map(|se| &se.entity).filter(|entity| {
        trogon_atlas_store::refs::entity_id(entity)
            .is_none_or(|id| scope.namespaces().admits(&id.namespace))
    });
    let (hasher, entries) = snapshot_identity(in_scope, include_entries)?;
    Ok(SnapshotDigest {
        snapshot_id: hasher.finish(scope).to_hex(),
        entity_count: u32::try_from(hasher.len()).unwrap_or(u32::MAX),
        entries,
    })
}

fn subject_count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn build_op_results(
    metas: &[OpMetaLike],
    outcomes: &[MutationOutcome],
    validated: bool,
    per_op_validation: &[Vec<pb::ValidationIssue>],
    per_op_referrers: &[Vec<pb::Reference>],
    referrers_incomplete: bool,
) -> Vec<pb::BatchMutateOpResult> {
    metas
        .iter()
        .zip(outcomes.iter())
        .enumerate()
        .map(|(i, (m, oc))| {
            if m.is_put {
                let (etag, no_op, stored) = match oc {
                    MutationOutcome::Wrote { etag, entity } => {
                        let etag = if validated {
                            String::new()
                        } else {
                            etag.clone()
                        };
                        (etag, false, Some(entity.clone()))
                    }
                    MutationOutcome::Noop { etag, entity } => {
                        let etag = if validated {
                            String::new()
                        } else {
                            etag.clone()
                        };
                        (etag, true, Some(entity.clone()))
                    }
                    MutationOutcome::Deleted => (String::new(), false, None),
                };
                let validation = per_op_validation.get(i).cloned().unwrap_or_default();
                pb::BatchMutateOpResult {
                    result: Some(pb::batch_mutate_op_result::Result::Put(
                        pb::PutEntityResponse {
                            invariant_check: None,
                            entity: stored.or_else(|| m.entity.clone()),
                            etag,
                            validation,
                            no_op,
                            operation_receipt: None,
                            // Suite coverage for the batch lives on
                            // BatchMutateResponse.coverage.
                            coverage: None,
                            consequence_delta: None,
                        },
                    )),
                }
            } else {
                let referrers = per_op_referrers.get(i).cloned().unwrap_or_default();
                let validation = per_op_validation.get(i).cloned().unwrap_or_default();
                pb::BatchMutateOpResult {
                    result: Some(pb::batch_mutate_op_result::Result::Delete(
                        pb::DeleteEntityResponse {
                            invariant_check: None,
                            referrers_incomplete,
                            referrers,
                            operation_receipt: None,
                            validation,
                        },
                    )),
                }
            }
        })
        .collect()
}

/// What approval made of one merge. `terms` is set whenever the landing needs
/// approval, `approval` only when the caller approved or bypassed it.
#[derive(Default)]
struct LandingJudgement {
    terms: Option<pb::LandingApproval>,
    approval: Option<LandingApproval>,
}

#[derive(Clone)]
struct OpMetaLike {
    kind: pb::EntityKind,
    id: pb::Id,
    is_put: bool,
    entity: Option<pb::Entity>,
}

fn library_changes(metas: &[OpMetaLike]) -> Vec<crate::type_libraries::LibraryChange<'_>> {
    metas
        .iter()
        .filter_map(|meta| {
            if meta.kind != pb::EntityKind::TypeLibrary {
                return None;
            }
            if meta.is_put {
                match meta.entity.as_ref()?.kind.as_ref()? {
                    pb::entity::Kind::TypeLibrary(library) => {
                        Some(crate::type_libraries::LibraryChange::Put(library))
                    }
                    _ => None,
                }
            } else {
                Some(crate::type_libraries::LibraryChange::Remove(&meta.id))
            }
        })
        .collect()
}

// `PAGE_TOKEN_PREFIX` keeps clients out of the encoding's internals: a bare
// integer offset reads like an integer offset and clients will start to
// depend on the format. Wrapping the offset in an opaque-looking prefix +
// base64 makes the contract obvious: round-trip the string as-is.
const PAGE_TOKEN_PREFIX: &str = "v1.offset.";

// `tonic::Status` is ~176 bytes and cannot be shrunk (third-party type).
// The allows below are justified: boxing would add an allocation for no benefit.
#[allow(clippy::result_large_err)]
fn parse_page_token(token: &str) -> Result<usize, Status> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    if token.is_empty() {
        return Ok(0);
    }
    let body = token
        .strip_prefix(PAGE_TOKEN_PREFIX)
        .ok_or_else(|| Status::invalid_argument("invalid page_token"))?;
    let bytes = URL_SAFE_NO_PAD
        .decode(body)
        .map_err(|_| Status::invalid_argument("invalid page_token"))?;
    let s =
        std::str::from_utf8(&bytes).map_err(|_| Status::invalid_argument("invalid page_token"))?;
    s.parse::<usize>()
        .map_err(|_| Status::invalid_argument("invalid page_token"))
}

fn encode_page_token(offset: usize) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    let body = URL_SAFE_NO_PAD.encode(offset.to_string());
    format!("{PAGE_TOKEN_PREFIX}{body}")
}

fn slice_from_entity(entity: &pb::Entity) -> Option<pb::Slice> {
    use pb::entity::Kind as K;
    match entity.kind.clone()? {
        K::CommandSlice(s) => Some(pb::Slice {
            kind: Some(pb::slice::Kind::Command(s)),
        }),
        K::ReadModelSlice(s) => Some(pb::Slice {
            kind: Some(pb::slice::Kind::ReadModel(s)),
        }),
        K::AutomationSlice(s) => Some(pb::Slice {
            kind: Some(pb::slice::Kind::Automation(s)),
        }),
        K::UiSlice(s) => Some(pb::Slice {
            kind: Some(pb::slice::Kind::Ui(s)),
        }),
        _ => None,
    }
}

fn clamp_page_size(requested: i32, default: i32, max: i32) -> usize {
    let v = if requested <= 0 {
        default
    } else {
        requested.min(max)
    };
    // Both `default` and `max` are positive i32 consts; v >= 1 after the
    // max(1) call, so the sign-loss cast is always in range.
    usize::try_from(v.max(1)).unwrap_or(1)
}

fn format_scenario_issues(issues: &[pb::ValidationIssue]) -> String {
    let parts: Vec<String> = issues
        .iter()
        .filter(|i| i.severity == pb::validation_issue::Severity::Error as i32)
        .map(|i| format!("{}: {}", i.code, i.message))
        .collect();
    if parts.is_empty() {
        "scenario validation failed".into()
    } else {
        format!("scenario validation failed: {}", parts.join("; "))
    }
}

/// Convert this process's writer-lease status into the wire message
/// `GetServerInfoResponse` advertises it as.
fn writer_status_to_pb(status: WriterStatus) -> pb::get_server_info_response::WriterStatus {
    use pb::get_server_info_response::WriterRole as PbWriterRole;
    let role = match status.role {
        WriterRole::Writer => PbWriterRole::Writer,
        WriterRole::Standby => PbWriterRole::Standby,
        WriterRole::Reader => PbWriterRole::Reader,
    };
    pb::get_server_info_response::WriterStatus {
        role: role as i32,
        epoch: status.epoch.get(),
        lease_holder: status.lease_holder,
    }
}

#[tonic::async_trait]
impl pb::atlas_service_server::AtlasService for AtlasServiceImpl {
    async fn create_source_registration(
        &self,
        req: Request<pb::CreateSourceRegistrationRequest>,
    ) -> Result<Response<pb::CreateSourceRegistrationResponse>, Status> {
        source_integration::create_source_registration(self, req).await
    }

    async fn update_source_registration(
        &self,
        req: Request<pb::UpdateSourceRegistrationRequest>,
    ) -> Result<Response<pb::UpdateSourceRegistrationResponse>, Status> {
        source_integration::update_source_registration(self, req).await
    }

    async fn get_source_registration(
        &self,
        req: Request<pb::GetSourceRegistrationRequest>,
    ) -> Result<Response<pb::GetSourceRegistrationResponse>, Status> {
        source_integration::get_source_registration(self, req).await
    }

    async fn list_source_registrations(
        &self,
        req: Request<pb::ListSourceRegistrationsRequest>,
    ) -> Result<Response<pb::ListSourceRegistrationsResponse>, Status> {
        source_integration::list_source_registrations(self, req).await
    }

    async fn delete_source_registration(
        &self,
        req: Request<pb::DeleteSourceRegistrationRequest>,
    ) -> Result<Response<pb::DeleteSourceRegistrationResponse>, Status> {
        source_integration::delete_source_registration(self, req).await
    }

    async fn accept_source_snapshot(
        &self,
        req: Request<pb::AcceptSourceSnapshotRequest>,
    ) -> Result<Response<pb::AcceptSourceSnapshotResponse>, Status> {
        source_integration::accept_source_snapshot(self, req).await
    }

    async fn get_source_snapshot(
        &self,
        req: Request<pb::GetSourceSnapshotRequest>,
    ) -> Result<Response<pb::GetSourceSnapshotResponse>, Status> {
        source_integration::get_source_snapshot(self, req).await
    }

    async fn list_source_snapshots(
        &self,
        req: Request<pb::ListSourceSnapshotsRequest>,
    ) -> Result<Response<pb::ListSourceSnapshotsResponse>, Status> {
        source_integration::list_source_snapshots(self, req).await
    }

    async fn create_source_mapping(
        &self,
        req: Request<pb::CreateSourceMappingRequest>,
    ) -> Result<Response<pb::CreateSourceMappingResponse>, Status> {
        source_integration::create_source_mapping(self, req).await
    }

    async fn update_source_mapping(
        &self,
        req: Request<pb::UpdateSourceMappingRequest>,
    ) -> Result<Response<pb::UpdateSourceMappingResponse>, Status> {
        source_integration::update_source_mapping(self, req).await
    }

    async fn get_source_mapping(
        &self,
        req: Request<pb::GetSourceMappingRequest>,
    ) -> Result<Response<pb::GetSourceMappingResponse>, Status> {
        source_integration::get_source_mapping(self, req).await
    }

    async fn list_source_mappings(
        &self,
        req: Request<pb::ListSourceMappingsRequest>,
    ) -> Result<Response<pb::ListSourceMappingsResponse>, Status> {
        source_integration::list_source_mappings(self, req).await
    }

    async fn delete_source_mapping(
        &self,
        req: Request<pb::DeleteSourceMappingRequest>,
    ) -> Result<Response<pb::DeleteSourceMappingResponse>, Status> {
        source_integration::delete_source_mapping(self, req).await
    }

    async fn get_source_overlay(
        &self,
        req: Request<pb::GetSourceOverlayRequest>,
    ) -> Result<Response<pb::GetSourceOverlayResponse>, Status> {
        source_integration::get_source_overlay(self, req).await
    }

    async fn preview_source_run(
        &self,
        req: Request<pb::PreviewSourceRunRequest>,
    ) -> Result<Response<pb::PreviewSourceRunResponse>, Status> {
        source_integration::preview_source_run(self, req).await
    }

    async fn apply_source_run(
        &self,
        req: Request<pb::ApplySourceRunRequest>,
    ) -> Result<Response<pb::ApplySourceRunResponse>, Status> {
        source_integration::apply_source_run(self, req).await
    }

    async fn cancel_source_run(
        &self,
        req: Request<pb::CancelSourceRunRequest>,
    ) -> Result<Response<pb::CancelSourceRunResponse>, Status> {
        source_integration::cancel_source_run(self, req).await
    }

    async fn get_source_run(
        &self,
        req: Request<pb::GetSourceRunRequest>,
    ) -> Result<Response<pb::GetSourceRunResponse>, Status> {
        source_integration::get_source_run(self, req).await
    }

    async fn list_source_runs(
        &self,
        req: Request<pb::ListSourceRunsRequest>,
    ) -> Result<Response<pb::ListSourceRunsResponse>, Status> {
        source_integration::list_source_runs(self, req).await
    }

    async fn recover_source_run(
        &self,
        req: Request<pb::RecoverSourceRunRequest>,
    ) -> Result<Response<pb::RecoverSourceRunResponse>, Status> {
        source_integration::recover_source_run(self, req).await
    }

    async fn list_source_run_results(
        &self,
        req: Request<pb::ListSourceRunResultsRequest>,
    ) -> Result<Response<pb::ListSourceRunResultsResponse>, Status> {
        source_integration::list_source_run_results(self, req).await
    }

    async fn list_source_run_operations(
        &self,
        req: Request<pb::ListSourceRunOperationsRequest>,
    ) -> Result<Response<pb::ListSourceRunOperationsResponse>, Status> {
        source_integration::list_source_run_operations(self, req).await
    }

    async fn get_server_info(
        &self,
        _req: Request<pb::GetServerInfoRequest>,
    ) -> Result<Response<pb::GetServerInfoResponse>, Status> {
        Ok(Response::new(pb::GetServerInfoResponse {
            schema_version: pb::SCHEMA_VERSION.into(),
            server_version: env!("CARGO_PKG_VERSION").into(),
            features: Some(pb::get_server_info_response::Features {
                search: true,
                change_feed: true,
                infer_data_flow: true,
                check_information_completeness: true,
                detect_latent_type_couplings: true,
                diff_entities: true,
                impact_analysis: true,
                extract_subgraph: true,
                supersession_descendants: true,
                mutations: true,
                validate_only: true,
                branch_scoped_requests: true,
                state_preconditions: true,
                operation_receipts: true,
                single_writer_fencing: true,
                namespace_grants: true,
                owned_branches: true,
                who_am_i: true,
                type_libraries: true,
                impact_classification: true,
                entity_protection: true,
                as_of_time: true,
                explore_vocabularies: true,
                landing_approval: true,
            }),
            limits: Some(pb::get_server_info_response::Limits {
                max_page_size: ADVERTISED_MAX_PAGE_SIZE,
                default_page_size: ADVERTISED_DEFAULT_PAGE_SIZE,
                max_impact_depth: ADVERTISED_MAX_IMPACT_DEPTH,
                max_projection_entities: i32::try_from(MAX_PROJECTION_ENTITIES).unwrap_or(i32::MAX),
                max_batch_get_keys: i32::try_from(ADVERTISED_MAX_BATCH_GET_KEYS)
                    .unwrap_or(i32::MAX),
                max_change_feed_page: ADVERTISED_MAX_CHANGE_FEED_PAGE,
                operation_retention_seconds: ADVERTISED_OPERATION_RETENTION_SECONDS,
            }),
            contract_revision: pb::CONTRACT_REVISION,
            min_client_contract_revision: pb::MIN_CLIENT_CONTRACT_REVISION,
            writer_status: Some(writer_status_to_pb(self.store.writer_status())),
        }))
    }

    async fn who_am_i(
        &self,
        req: Request<pb::WhoAmIRequest>,
    ) -> Result<Response<pb::WhoAmIResponse>, Status> {
        let principal = Self::principal_from_metadata(&req);
        let (name, role, kind, is_anonymous, namespaces, parent, approves, bypasses) =
            match principal {
                Some(p) => (
                    p.name,
                    p.role,
                    p.kind,
                    p.is_anonymous,
                    p.namespaces,
                    p.parent,
                    p.approves,
                    p.bypasses_approval,
                ),
                // No auth stack mounted at all: unit tests that build the
                // service directly, or a server run without the BearerAuth
                // interceptor. Treated the same as the synthetic principal
                // `--insecure-allow-anonymous` authenticates every caller as,
                // since neither case has a real identity to report.
                None => (
                    Arc::from(UNAUTHENTICATED_PRINCIPAL),
                    crate::auth::Role::Admin,
                    crate::auth::PrincipalKind::User,
                    true,
                    crate::scope::NamespaceScope::unrestricted(),
                    None,
                    ApprovalGrant::default(),
                    ApprovalGrant::default(),
                ),
            };
        Ok(Response::new(pb::WhoAmIResponse {
            name: name.to_string(),
            kind: pb::PrincipalKind::from(kind) as i32,
            role: pb::Role::from(role) as i32,
            namespaces: namespaces.to_strings(),
            owner: parent
                .map(|owner| owner.as_str().to_owned())
                .unwrap_or_default(),
            anonymous: is_anonymous,
            approves: approves.to_strings(),
            bypasses_approval: bypasses.to_strings(),
        }))
    }

    async fn compile_type_library(
        &self,
        req: Request<pb::CompileTypeLibraryRequest>,
    ) -> Result<Response<pb::CompileTypeLibraryResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let library = req
            .into_inner()
            .library
            .ok_or_else(|| Status::invalid_argument("library is required"))?;
        let id = require_id(library.id.as_ref(), "library")?;
        self.require_visible(&vis, &id.namespace).await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let response = self
            .type_libraries
            .dry_run(&*self.store, &library, branch.as_deref())
            .await?;
        Ok(Response::new(response))
    }

    async fn resolve_type(
        &self,
        req: Request<pb::ResolveTypeRequest>,
    ) -> Result<Response<pb::ResolveTypeResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let type_url = trogon_atlas_types::TypeUrl::parse(&req.type_url)
            .map_err(|e| Status::invalid_argument(format!("type_url: {e}")))?;
        self.require_visible(&vis, &req.namespace).await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let response = self
            .type_libraries
            .resolve(&*self.store, &req.namespace, &type_url, branch.as_deref())
            .await?;
        Ok(Response::new(response))
    }

    async fn get_type_library_descriptor_set(
        &self,
        req: Request<pb::GetTypeLibraryDescriptorSetRequest>,
    ) -> Result<Response<pb::GetTypeLibraryDescriptorSetResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        self.require_visible(&vis, &req.namespace).await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let response = self
            .type_libraries
            .descriptor_set(&*self.store, &req.namespace, branch.as_deref())
            .await?;
        Ok(Response::new(response))
    }

    async fn list_channel_messages(
        &self,
        req: Request<pb::ListChannelMessagesRequest>,
    ) -> Result<Response<pb::ListChannelMessagesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req).map_err(|status| {
            if status.code() == tonic::Code::NotFound {
                Status::not_found("resource unavailable")
            } else {
                status
            }
        })?;
        let principal = Self::principal_from_metadata(&req);
        let request = req.into_inner();
        let response = self
            .query_channel_messages(principal.as_ref(), branch.as_deref(), &vis, request)
            .await?;
        Ok(Response::new(response))
    }

    async fn list_namespaces(
        &self,
        req: Request<pb::ListNamespacesRequest>,
    ) -> Result<Response<pb::ListNamespacesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        // Route through `snapshot_for()` so this read shares the cached
        // baseline scan with the other read RPCs instead of issuing its
        // own full list on every call, and so a branch that introduces a
        // namespace lists it. The registry half below is deliberately not
        // branched: ownership is not copy-on-write.
        let all = self.snapshot_for(branch.as_deref(), &vis).await?;
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        for se in all.iter() {
            let id = entity_id(&se.entity)?;
            *counts.entry(id.namespace.clone()).or_default() += 1;
        }

        // Join the entity counts onto the registry. The two sources disagree
        // in both directions and both disagreements are legitimate: a
        // registered namespace with nothing in it yet has a row and no
        // entities, and a namespace whose entities predate the registry has
        // entities and no row. Listing the union keeps this RPC usable
        // before, during, and after the backfill.
        let view = self.directory_view().await?;
        let lens = self.lens(&vis).await?;
        let mut namespaces: Vec<pb::list_namespaces_response::Namespace> = Vec::new();
        for record in view.records() {
            if !lens.admits(record.id.as_str()) {
                continue;
            }
            namespaces.push(pb::list_namespaces_response::Namespace {
                id: record.id.to_string(),
                name: record.name.to_string(),
                parent: record.parent.to_string(),
                entity_count: counts.remove(record.id.as_str()).unwrap_or(0),
            });
        }
        // Whatever the snapshot still holds has no registry row. `snapshot`
        // already dropped these for a scoped caller, so anything left here
        // belongs to an unscoped one.
        for (namespace, entity_count) in counts {
            namespaces.push(pb::list_namespaces_response::Namespace {
                id: namespace.clone(),
                name: namespace,
                parent: String::new(),
                entity_count,
            });
        }
        namespaces.sort_by(|a, b| (&a.parent, &a.name).cmp(&(&b.parent, &b.name)));
        Ok(Response::new(pb::ListNamespacesResponse { namespaces }))
    }

    async fn register_namespace(
        &self,
        req: Request<pb::RegisterNamespaceRequest>,
    ) -> Result<Response<pb::RegisterNamespaceResponse>, Status> {
        let _guard = self.lock_mutations().await;
        let vis = Self::visibility_of(&req);
        let principal = Self::principal_from_metadata(&req);
        let msg = req.into_inner();

        let name = NamespaceName::parse(msg.name.trim())
            .map_err(|e| Status::invalid_argument(format!("invalid namespace name: {e}")))?;
        let parent = Self::resolve_write_parent(&vis, &msg.parent)?;

        let claim = self
            .store
            .register_namespace(
                &name,
                &parent,
                principal.as_ref().map_or("anonymous", |p| p.name.as_ref()),
            )
            .await
            .map_err(store_err)?;
        if claim.created {
            self.invalidate_directory().await;
        }
        // Told on every call, not only on creation. A retry after a failed
        // grant is the only way back from a namespace whose row exists but
        // whose grant did not land, and `RegisterNamespace` is idempotent
        // precisely so that retry is available.
        self.authorizer.on_registered(&claim.record).await?;
        Ok(Response::new(pb::RegisterNamespaceResponse {
            namespace: Some(namespace_record_to_proto(&claim.record)),
            created: claim.created,
        }))
    }

    async fn move_namespace(
        &self,
        req: Request<pb::MoveNamespaceRequest>,
    ) -> Result<Response<pb::MoveNamespaceResponse>, Status> {
        let _guard = self.lock_mutations().await;
        // Deliberately no `visibility_of` gate on the source: a move is the
        // one operation that crosses an ownership boundary, so a caller who
        // could only act inside their own could never complete one. It is
        // restricted to Admin by `required_role` instead, and a caller bound
        // to an owner -- however it got that role, since the token registry
        // is only one way to produce a `Principal` -- is refused outright:
        // binding and boundary-crossing are mutually exclusive by
        // definition, so this cannot rely on the registry alone having
        // refused the combination at load time.
        if let Some(principal) = Self::principal_from_metadata(&req) {
            if principal.parent.is_some() {
                return Err(Status::permission_denied(
                    "a principal bound to an owner may not move a namespace between owners",
                ));
            }
        }
        let msg = req.into_inner();
        let id = NamespaceId::parse(msg.id.trim())
            .map_err(|e| Status::invalid_argument(format!("invalid namespace id: {e}")))?;
        let parent = OwnerId::parse(msg.parent.trim())
            .map_err(|e| Status::invalid_argument(format!("invalid parent: {e}")))?;

        let previous = self
            .directory_view()
            .await?
            .get(&id)
            .map(|record| record.parent.clone());
        let record = self
            .store
            .move_namespace(&id, &parent)
            .await
            .map_err(store_err)?;
        self.invalidate_directory().await;
        if let Some(previous) = previous {
            self.authorizer.on_moved(&record, &previous).await?;
        }
        Ok(Response::new(pb::MoveNamespaceResponse {
            namespace: Some(namespace_record_to_proto(&record)),
        }))
    }

    async fn delete_namespace(
        &self,
        req: Request<pb::DeleteNamespaceRequest>,
    ) -> Result<Response<pb::DeleteNamespaceResponse>, Status> {
        let _guard = self.lock_mutations().await;
        if !self.store.is_writer() {
            let writer = self.store.writer_status();
            return Err(store_err(trogon_atlas_store::StoreError::NotWriter {
                role: writer.role,
                epoch: writer.epoch,
            }));
        }
        let vis = Self::visibility_of(&req);
        let principal = Self::principal_from_metadata(&req);
        let id = NamespaceId::parse(req.into_inner().id.trim())
            .map_err(|e| Status::invalid_argument(format!("invalid namespace id: {e}")))?;
        let not_registered = || Status::not_found(format!("namespace {id} is not registered"));
        // Reads the registry, not the cached directory view, because this
        // decides what to delete.
        let record = self
            .store
            .get_namespace(&id)
            .await
            .map_err(store_err)?
            .ok_or_else(not_registered)?;
        // A caller bound to an owner may only delete inside its own subtree.
        // Answers like a missing row, so the id of another tenant's
        // namespace is not confirmed.
        if vis.owner().is_some_and(|owner| owner != &record.parent)
            || !self.lens(&vis).await?.admits(id.as_str())
        {
            return Err(not_registered());
        }
        if let Some(principal) =
            principal.filter(|principal| !principal.namespaces.admits(id.as_str()))
        {
            return Err(Status::permission_denied(format!(
                "principal {} may not write namespace {:?}; its scope is {}",
                principal.name,
                id.as_str(),
                principal.namespaces,
            )));
        }
        if record.id == NamespaceId::adopt_legacy(&record.name) {
            return Err(Status::failed_precondition(format!(
                "namespace {id} is a legacy namespace whose id is its name: entity history \
                 is keyed by that name, so a later write under it would re-adopt the history \
                 under another owner",
            )));
        }
        // The caller's view is deliberately not used below: a namespace
        // another owner filled is not empty because this caller cannot see it.
        let baseline = self.attestation_baseline().await?;
        Self::refuse_unless_empty(&id, &baseline.entities, baseline.truncated, "baseline")?;
        for branch in self.store.list_branches().await.map_err(store_err)? {
            let view = graph::load_all(&self.store, Some(&branch.name)).await?;
            Self::refuse_unless_empty(&id, &view.entities, view.truncated, &branch.name)?;
        }
        if let Some(registration) =
            source_integration::registration_naming(self, id.as_str()).await?
        {
            return Err(Status::failed_precondition(format!(
                "source registration {registration} names namespace {id}: delete the \
                 registration first, or a later source run could recreate the namespace",
            )));
        }
        // Revoked before the row goes, because the row is what a retry finds:
        // a failed revoke keeps it, and the retry revokes again. A failed
        // delete after it leaves a row nobody holds a grant for, which fails
        // closed.
        self.authorizer.on_released(&record).await?;
        let record = self.store.delete_namespace(&id).await.map_err(store_err)?;
        self.invalidate_directory().await;
        Ok(Response::new(pb::DeleteNamespaceResponse {
            namespace: Some(namespace_record_to_proto(&record)),
        }))
    }

    async fn protect_entity(
        &self,
        req: Request<pb::ProtectEntityRequest>,
    ) -> Result<Response<pb::ProtectEntityResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        let principal = Self::require_protection_admin(principal.as_ref(), branch.as_deref())?;
        let msg = req.into_inner();
        let identity = identity_from_request(msg.kind, &msg.namespace, &msg.slug)?;
        let reason = ProtectionReason::parse(&msg.reason).map_err(store_err)?;
        self.require_visible(&vis, identity.namespace()).await?;
        self.authorize_write_as(
            Some(principal),
            None,
            &WriteTargets::of(identity.namespace()),
            WriteEffect::of(msg.validate_only),
        )
        .await?;
        let lens = self.lens(&vis).await?;
        let found = self
            .latest_of(&lens, &identity)
            .await?
            .ok_or_else(|| Status::not_found(format!("{identity} has no stored version")))?;

        let _guard = self.lock_mutations().await;
        // A delete may have landed between the lookup and the lock; re-read
        // this one identity so protection never lands on nothing stored.
        let latest = match self.store.get(identity.kind(), &found, None).await {
            Ok(_) => found,
            Err(trogon_atlas_store::error::StoreError::NotFound) => self
                .latest_of(&lens, &identity)
                .await?
                .ok_or_else(|| Status::not_found(format!("{identity} has no stored version")))?,
            Err(e) => return Err(store_err(e)),
        };
        match self.protection_state(&identity).await {
            ProtectionState::Unprotected => {}
            ProtectionState::Protected(existing) => {
                return Ok(Response::new(pb::ProtectEntityResponse {
                    protection: Some(existing.to_proto()),
                    changed: false,
                }));
            }
            ProtectionState::Unknown(unknown) => {
                return Err(crate::conv::protection_state_unknown(&[unknown]));
            }
        }
        let mut changeset = PendingChangeset::mint("ProtectEntity", &author, None);
        if msg.validate_only {
            return Ok(Response::new(pb::ProtectEntityResponse {
                protection: Some(
                    ProtectionRecord {
                        identity,
                        reason,
                        protected_by: changeset.author,
                        protected_at: String::new(),
                        changeset_id: String::new(),
                    }
                    .to_proto(),
                ),
                changed: true,
            }));
        }
        let message = format!("protect {identity}: {reason}");
        let Some(stored) = self
            .protect_identity(identity.clone(), reason, latest.version, &mut changeset)
            .await?
        else {
            return match self.protection_state(&identity).await {
                ProtectionState::Protected(existing) => {
                    Ok(Response::new(pb::ProtectEntityResponse {
                        protection: Some(existing.to_proto()),
                        changed: false,
                    }))
                }
                ProtectionState::Unknown(unknown) => {
                    Err(crate::conv::protection_state_unknown(&[unknown]))
                }
                ProtectionState::Unprotected => Err(Status::aborted(format!(
                    "protection of {identity} changed concurrently; retry"
                ))),
            };
        };
        self.record_changeset(changeset, message).await;
        Ok(Response::new(pb::ProtectEntityResponse {
            protection: Some(stored.to_proto()),
            changed: true,
        }))
    }

    async fn unprotect_entity(
        &self,
        req: Request<pb::UnprotectEntityRequest>,
    ) -> Result<Response<pb::UnprotectEntityResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        let principal = Self::require_protection_admin(principal.as_ref(), branch.as_deref())?;
        let msg = req.into_inner();
        let identity = identity_from_request(msg.kind, &msg.namespace, &msg.slug)?;
        let if_match = (msg.if_match != 0).then(|| ProtectionRevision::new(msg.if_match));
        self.require_visible(&vis, identity.namespace()).await?;
        self.authorize_write_as(
            Some(principal),
            None,
            &WriteTargets::of(identity.namespace()),
            WriteEffect::of(msg.validate_only),
        )
        .await?;
        let lens = self.lens(&vis).await?;
        let version = self
            .latest_of(&lens, &identity)
            .await?
            .map_or(0, |id| id.version);

        let _guard = self.lock_mutations().await;
        let (revision, was) = match self.protection_state(&identity).await {
            ProtectionState::Unprotected => {
                if let Some(expected) = if_match {
                    return Err(crate::conv::stale_precondition(expected.to_string(), ""));
                }
                return Ok(Response::new(pb::UnprotectEntityResponse {
                    changed: false,
                    changeset_id: String::new(),
                }));
            }
            ProtectionState::Protected(existing) => {
                (existing.revision, existing.record.reason.to_string())
            }
            ProtectionState::Unknown(unknown) => match unknown.revision {
                Some(revision) => (revision, unknown.cause.to_string()),
                None => return Err(crate::conv::protection_state_unknown(&[unknown])),
            },
        };
        if let Some(expected) = if_match.filter(|expected| *expected != revision) {
            return Err(crate::conv::stale_precondition(
                expected.to_string(),
                revision.to_string(),
            ));
        }
        if msg.validate_only {
            return Ok(Response::new(pb::UnprotectEntityResponse {
                changed: true,
                changeset_id: String::new(),
            }));
        }
        match self.store.delete_protection(&identity, revision).await {
            Ok(()) => {}
            Err(e) => return Err(store_err(e)),
        }
        let mut changeset = PendingChangeset::mint("UnprotectEntity", &author, None);
        changeset.record_protection(ChangeKind::Unprotect, &identity, version);
        let changeset_id = changeset.id.clone();
        self.record_changeset(changeset, format!("unprotect {identity} (was: {was})"))
            .await;
        Ok(Response::new(pb::UnprotectEntityResponse {
            changed: true,
            changeset_id,
        }))
    }

    async fn get_entity_protection(
        &self,
        req: Request<pb::GetEntityProtectionRequest>,
    ) -> Result<Response<pb::GetEntityProtectionResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let msg = req.into_inner();
        let identity = identity_from_request(msg.kind, &msg.namespace, &msg.slug)?;
        self.require_visible(&vis, identity.namespace()).await?;
        let response = match self.protection_state(&identity).await {
            ProtectionState::Unprotected => pb::GetEntityProtectionResponse {
                state: pb::ProtectionState::Unprotected as i32,
                ..Default::default()
            },
            ProtectionState::Protected(stored) => pb::GetEntityProtectionResponse {
                protection: Some(stored.to_proto()),
                state: pb::ProtectionState::Protected as i32,
                unknown: None,
            },
            ProtectionState::Unknown(unknown) => pb::GetEntityProtectionResponse {
                protection: None,
                state: pb::ProtectionState::Unknown as i32,
                unknown: Some(unknown.to_proto()),
            },
        };
        Ok(Response::new(response))
    }

    async fn list_entity_protections(
        &self,
        req: Request<pb::ListEntityProtectionsRequest>,
    ) -> Result<Response<pb::ListEntityProtectionsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let msg = req.into_inner();
        let lens = self.lens(&vis).await?;
        let wanted = |identity: &EntityIdentity| {
            lens.admits(identity.namespace())
                && (msg.namespace.is_empty() || identity.namespace() == msg.namespace)
        };
        let listing = self.store.list_protections().await.map_err(store_err)?;
        let mut protected: Vec<StoredProtection> = listing
            .protected
            .into_iter()
            .filter(|stored| wanted(&stored.record.identity))
            .collect();
        protected.sort_by(|a, b| a.record.identity.cmp(&b.record.identity));
        let mut unknown: Vec<ProtectionUnknown> = listing
            .unknown
            .into_iter()
            .filter(|u| wanted(&u.identity))
            .collect();
        unknown.sort_by(|a, b| a.identity.cmp(&b.identity));
        Ok(Response::new(pb::ListEntityProtectionsResponse {
            protections: protected.iter().map(StoredProtection::to_proto).collect(),
            unknown: unknown.iter().map(ProtectionUnknown::to_proto).collect(),
            complete: listing.complete,
        }))
    }

    async fn get_snapshot_id(
        &self,
        req: Request<pb::GetSnapshotIdRequest>,
    ) -> Result<Response<pb::GetSnapshotIdResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let selection = trogon_atlas_core::NamespaceSelection::from_requested(&req.namespaces)
            .map_err(|e| Status::invalid_argument(format!("namespaces: {e}")))?;
        let reader = vis.owner().cloned().map_or(
            trogon_atlas_core::SnapshotReader::Everything,
            trogon_atlas_core::SnapshotReader::Owner,
        );
        let scope = trogon_atlas_core::SnapshotScope::new(reader, selection);
        let (all, truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;

        let digest = snapshot_digest(&all, &scope, req.include_entries)?;
        Ok(Response::new(pb::GetSnapshotIdResponse {
            snapshot_id: digest.snapshot_id,
            entity_count: digest.entity_count,
            truncated,
            entries: digest.entries,
            scope: Some(pb::SnapshotIdScope {
                owner: vis
                    .owner()
                    .map(|o| o.as_str().to_owned())
                    .unwrap_or_default(),
                namespaces: scope.namespaces().names(),
                branch: branch.unwrap_or_default(),
            }),
            identity_version: trogon_atlas_core::SNAPSHOT_IDENTITY_VERSION,
        }))
    }

    async fn get_backing_report(
        &self,
        req: Request<pb::GetBackingReportRequest>,
    ) -> Result<Response<pb::GetBackingReportResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.backing_report(req.into_inner(), branch, &vis)
            .await
            .map(Response::new)
    }

    async fn list_subject_decisions(
        &self,
        req: Request<pb::ListSubjectDecisionsRequest>,
    ) -> Result<Response<pb::ListSubjectDecisionsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.subject_decisions(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_subject_documents(
        &self,
        req: Request<pb::ListSubjectDocumentsRequest>,
    ) -> Result<Response<pb::ListSubjectDocumentsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.subject_documents(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_decision_amendments(
        &self,
        req: Request<pb::ListDecisionAmendmentsRequest>,
    ) -> Result<Response<pb::ListDecisionAmendmentsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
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
        self.decision_amendments(req.into_inner(), branch.as_deref(), &vis, &caller)
            .await
            .map(Response::new)
    }

    async fn get_decision_detail(
        &self,
        req: Request<pb::GetDecisionDetailRequest>,
    ) -> Result<Response<pb::GetDecisionDetailResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.decision_detail(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn get_document_detail(
        &self,
        req: Request<pb::GetDocumentDetailRequest>,
    ) -> Result<Response<pb::GetDocumentDetailResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.document_detail(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_term_domain_declarations(
        &self,
        req: Request<pb::ListTermDomainDeclarationsRequest>,
    ) -> Result<Response<pb::ListTermDomainDeclarationsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.term_domains(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_glossary_pointers(
        &self,
        req: Request<pb::ListGlossaryEntriesRequest>,
    ) -> Result<Response<pb::ListGlossaryPointersResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_pointers(input, context.branch.as_deref(), &context.visibility)
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn get_glossary_definition(
        &self,
        req: Request<pb::GetGlossaryTermRequest>,
    ) -> Result<Response<pb::GetGlossaryDefinitionResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_definition(input, context.branch.as_deref(), &context.visibility)
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn check_glossary_code_usage(
        &self,
        req: Request<pb::CheckGlossaryUsageRequest>,
    ) -> Result<Response<pb::CheckGlossaryUsageResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_check(
                input,
                context.branch.as_deref(),
                &context.visibility,
                trogon_atlas_core::glossary::UsageTextKind::Code,
            )
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn list_glossary_entries(
        &self,
        req: Request<pb::ListGlossaryEntriesRequest>,
    ) -> Result<Response<pb::ListGlossaryEntriesResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_list(input, context.branch.as_deref(), &context.visibility)
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn get_glossary_term(
        &self,
        req: Request<pb::GetGlossaryTermRequest>,
    ) -> Result<Response<pb::GetGlossaryTermResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_detail(input, context.branch.as_deref(), &context.visibility)
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn inspect_glossary_sources(
        &self,
        req: Request<pb::InspectGlossarySourcesRequest>,
    ) -> Result<Response<pb::InspectGlossarySourcesResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_sources(input, context.branch.as_deref(), &context.visibility)
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn review_glossary_term(
        &self,
        req: Request<pb::ReviewGlossaryTermRequest>,
    ) -> Result<Response<pb::GetGlossaryTermResponse>, Status> {
        self.glossary_review(req).await
    }

    async fn compare_glossaries(
        &self,
        req: Request<pb::CompareGlossariesRequest>,
    ) -> Result<Response<pb::CompareGlossariesResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_compare(input, context.branch.as_deref(), &context.visibility)
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn check_glossary_usage(
        &self,
        req: Request<pb::CheckGlossaryUsageRequest>,
    ) -> Result<Response<pb::CheckGlossaryUsageResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_check(
                input,
                context.branch.as_deref(),
                &context.visibility,
                trogon_atlas_core::glossary::UsageTextKind::Prose,
            )
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn inspect_glossary_refresh(
        &self,
        req: Request<pb::InspectGlossaryRefreshRequest>,
    ) -> Result<Response<pb::InspectGlossaryRefreshResponse>, Status> {
        let context = self.begin_glossary_read(&req).await?;
        let input = req.into_inner();
        let result = self
            .glossary_refresh(input, context.branch.as_deref(), &context.visibility)
            .await;
        self.finish_glossary_read(&context, result)
            .await
            .map(Response::new)
    }

    async fn list_incoming_decision_declarations(
        &self,
        req: Request<pb::ListIncomingDecisionDeclarationsRequest>,
    ) -> Result<Response<pb::ListIncomingDecisionDeclarationsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.incoming_decisions(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn inspect_human_interaction(
        &self,
        req: Request<pb::InspectHumanInteractionRequest>,
    ) -> Result<Response<pb::InspectHumanInteractionResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.human_interaction(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn get_artifact_storage_info(
        &self,
        _request: Request<pb::GetArtifactStorageInfoRequest>,
    ) -> Result<Response<pb::GetArtifactStorageInfoResponse>, Status> {
        Ok(Response::new(self.artifacts.as_ref().map_or_else(
            || pb::GetArtifactStorageInfoResponse {
                backend: "disabled".into(),
                ..Default::default()
            },
            |artifacts| artifacts.info(),
        )))
    }

    async fn begin_artifact_upload(
        &self,
        request: Request<pb::BeginArtifactUploadRequest>,
    ) -> Result<Response<pb::BeginArtifactUploadResponse>, Status> {
        let principal = self
            .artifact_authorize(&request, &request.get_ref().namespace, true)
            .await?;
        self.artifact_service()?
            .begin(request.into_inner(), &principal)
            .await
            .map(Response::new)
    }

    async fn upload_artifact_content(
        &self,
        request: Request<pb::UploadArtifactContentRequest>,
    ) -> Result<Response<pb::UploadArtifactContentResponse>, Status> {
        let principal = self
            .artifact_authorize(&request, &request.get_ref().namespace, true)
            .await?;
        let request = request.into_inner();
        self.artifact_service()?
            .upload(
                &request.namespace,
                &request.upload_id,
                &principal,
                request.content.into(),
            )
            .await?;
        Ok(Response::new(pb::UploadArtifactContentResponse {}))
    }

    async fn complete_artifact_upload(
        &self,
        request: Request<pb::CompleteArtifactUploadRequest>,
    ) -> Result<Response<pb::CompleteArtifactUploadResponse>, Status> {
        let principal = self
            .artifact_authorize(&request, &request.get_ref().namespace, true)
            .await?;
        let request = request.into_inner();
        let artifact = self
            .artifact_service()?
            .complete(&request.namespace, &request.upload_id, &principal)
            .await?;
        Ok(Response::new(pb::CompleteArtifactUploadResponse {
            artifact: Some(artifact),
        }))
    }

    async fn get_artifact(
        &self,
        request: Request<pb::GetArtifactRequest>,
    ) -> Result<Response<pb::GetArtifactResponse>, Status> {
        self.artifact_authorize(&request, &request.get_ref().namespace, false)
            .await?;
        let request = request.into_inner();
        let artifact = self
            .artifact_service()?
            .get(&request.namespace, &request.artifact_id)
            .await?;
        Ok(Response::new(pb::GetArtifactResponse {
            artifact: Some(artifact),
        }))
    }

    async fn get_artifact_download(
        &self,
        request: Request<pb::GetArtifactDownloadRequest>,
    ) -> Result<Response<pb::GetArtifactDownloadResponse>, Status> {
        self.artifact_authorize(&request, &request.get_ref().namespace, false)
            .await?;
        let request = request.into_inner();
        self.artifact_service()?
            .download(&request.namespace, &request.artifact_id)
            .await
            .map(Response::new)
    }

    async fn get_artifact_content(
        &self,
        request: Request<pb::GetArtifactContentRequest>,
    ) -> Result<Response<pb::GetArtifactContentResponse>, Status> {
        self.artifact_authorize(&request, &request.get_ref().namespace, false)
            .await?;
        let request = request.into_inner();
        self.artifact_service()?
            .content(&request.namespace, &request.artifact_id)
            .await
            .map(crate::artifacts::download_budget::BudgetedContent::into_response)
    }

    async fn get_design_graph_detail(
        &self,
        req: Request<pb::GetDesignGraphDetailRequest>,
    ) -> Result<Response<pb::GetDesignGraphDetailResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.design_graph_detail(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_subject_design_graphs(
        &self,
        req: Request<pb::ListSubjectDesignGraphsRequest>,
    ) -> Result<Response<pb::ListSubjectDesignGraphsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.subject_design_graphs(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn traverse_design_graph_topology(
        &self,
        req: Request<pb::TraverseDesignGraphTopologyRequest>,
    ) -> Result<Response<pb::TraverseDesignGraphTopologyResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.traverse_topology(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_incoming_design_graph_subflows(
        &self,
        req: Request<pb::ListIncomingDesignGraphSubflowsRequest>,
    ) -> Result<Response<pb::ListIncomingDesignGraphSubflowsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.incoming_subflows(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_incoming_document_declarations(
        &self,
        req: Request<pb::ListIncomingDocumentDeclarationsRequest>,
    ) -> Result<Response<pb::ListIncomingDocumentDeclarationsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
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
        self.incoming_documents(req.into_inner(), branch.as_deref(), &vis, &caller)
            .await
            .map(Response::new)
    }

    async fn list_subject_assignments(
        &self,
        req: Request<pb::ListSubjectAssignmentsRequest>,
    ) -> Result<Response<pb::ListSubjectAssignmentsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.subject_assignments(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_assignee_responsibilities(
        &self,
        req: Request<pb::ListAssigneeResponsibilitiesRequest>,
    ) -> Result<Response<pb::ListAssigneeResponsibilitiesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.assignee_responsibilities(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn list_team_members(
        &self,
        req: Request<pb::ListTeamMembersRequest>,
    ) -> Result<Response<pb::ListTeamMembersResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.team_members(
            req.into_inner()
                .team
                .ok_or_else(|| Status::invalid_argument("team is required"))?,
            branch.as_deref(),
            &vis,
        )
        .await
        .map(Response::new)
    }

    async fn list_person_teams(
        &self,
        req: Request<pb::ListPersonTeamsRequest>,
    ) -> Result<Response<pb::ListPersonTeamsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.person_teams(
            req.into_inner()
                .person
                .ok_or_else(|| Status::invalid_argument("person is required"))?,
            branch.as_deref(),
            &vis,
        )
        .await
        .map(Response::new)
    }

    async fn get_team_contacts(
        &self,
        req: Request<pb::GetTeamContactsRequest>,
    ) -> Result<Response<pb::GetTeamContactsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.team_contacts(req.into_inner(), branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn inspect_data_product(
        &self,
        req: Request<pb::InspectDataProductRequest>,
    ) -> Result<Response<pb::InspectDataProductResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        let product = req
            .into_inner()
            .product
            .ok_or_else(|| Status::invalid_argument("product is required"))?;
        self.inspect_product(&product, branch.as_deref(), &vis)
            .await
            .map(Response::new)
    }

    async fn get_entity(
        &self,
        req: Request<pb::GetEntityRequest>,
    ) -> Result<Response<pb::GetEntityResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        let id = require_id(req.id.as_ref(), "")?;
        // Direct-by-key reads never touch the snapshot, so the visibility
        // filter that covers every other read path does not reach them.
        self.require_visible(&vis, &id.namespace).await?;
        // `store.get` falls through to baseline when the branch has no delta
        // for this key. That is right for a real branch and wrong for a name
        // that was never created.
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let stored = match self.store.get(kind, id, branch.as_deref()).await {
            Ok(stored) => stored,
            Err(err) => return Err(self.read_err(err, &vis, branch.as_deref(), kind, id).await),
        };
        Ok(Response::new(pb::GetEntityResponse {
            entity: Some(stored.entity),
            etag: stored.etag,
        }))
    }

    async fn batch_get_entities(
        &self,
        req: Request<pb::BatchGetEntitiesRequest>,
    ) -> Result<Response<pb::BatchGetEntitiesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        if req.keys.len() > ADVERTISED_MAX_BATCH_GET_KEYS {
            return Err(Status::invalid_argument("keys exceeds max_batch_get_keys"));
        }
        let mut parsed: Vec<(pb::EntityKind, pb::Id)> = Vec::with_capacity(req.keys.len());
        // Which requested keys the caller may see. An invisible key reads as
        // absent rather than as an error, so one out-of-scope key in a batch
        // of 500 does not fail the other 499, and dense mode reports it the
        // same way it reports a key that genuinely does not exist.
        let mut visible: Vec<bool> = Vec::with_capacity(req.keys.len());
        let lens = self.lens(&vis).await?;
        for er in &req.keys {
            let kind = kind_from_i32(er.kind, "keys[].kind")?;
            let id = require_id(er.id.as_ref(), "keys[]")?;
            let admitted = lens.admits(&id.namespace);
            visible.push(admitted);
            if admitted {
                parsed.push((kind, id.clone()));
            }
        }
        let fetched = self
            .store
            .batch_get(&parsed, branch.as_deref())
            .await
            .map_err(store_err)?;
        // Re-expand to the caller's key order, filling the skipped positions
        // with `None`. Dense mode's `found` array is positional, so dropping
        // keys silently would misalign every entry after the first skip.
        let result: Vec<Option<StoredEntity>> = if lens.is_unrestricted() {
            fetched
        } else {
            let mut fetched = fetched.into_iter();
            visible
                .iter()
                .map(|admitted| {
                    if *admitted {
                        fetched.next().flatten()
                    } else {
                        None
                    }
                })
                .collect()
        };
        let (entities, found, etags) = if req.dense {
            let mut entities = Vec::with_capacity(result.len());
            let mut found = Vec::with_capacity(result.len());
            let mut etags = Vec::with_capacity(result.len());
            for opt in result {
                found.push(opt.is_some());
                let (entity, etag) = opt.map(|s| (s.entity, s.etag)).unwrap_or_default();
                entities.push(entity);
                etags.push(etag);
            }
            (entities, found, etags)
        } else {
            // found is only meaningful in dense mode; leave it empty in sparse mode
            let (entities, etags) = result
                .into_iter()
                .flatten()
                .map(|s| (s.entity, s.etag))
                .unzip();
            (entities, Vec::new(), etags)
        };
        Ok(Response::new(pb::BatchGetEntitiesResponse {
            entities,
            found,
            etags,
        }))
    }

    async fn list_entities(
        &self,
        req: Request<pb::ListEntitiesRequest>,
    ) -> Result<Response<pb::ListEntitiesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;

        let mut kinds: Vec<pb::EntityKind> = Vec::with_capacity(req.kinds.len());
        for k in &req.kinds {
            kinds.push(kind_from_i32(*k, "kinds[]")?);
        }
        for ns in &req.namespaces {
            crate::conv::validate_id_component("namespaces[]", ns)?;
        }
        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        // Apply kind/namespace filters and latest_versions_only in-process
        // rather than issuing a full store scan on every call. The snapshot
        // is sorted (kind, namespace, slug, version asc) by graph::load_all,
        // which matches the ordering the store would return.
        let mut filtered: Vec<&trogon_atlas_store::StoredEntity> = all
            .iter()
            .filter(|s| {
                if !kinds.is_empty() {
                    match entity_kind(&s.entity) {
                        Ok(k) => {
                            if !kinds.contains(&k) {
                                return false;
                            }
                        }
                        Err(_) => return false,
                    }
                }
                if !req.namespaces.is_empty() {
                    match entity_id(&s.entity) {
                        Ok(id) => {
                            if !req.namespaces.iter().any(|ns| ns == &id.namespace) {
                                return false;
                            }
                        }
                        Err(_) => return false,
                    }
                }
                true
            })
            .collect();
        if req.latest_versions_only {
            use std::collections::BTreeMap;
            let mut latest: BTreeMap<(i32, String, String), &trogon_atlas_store::StoredEntity> =
                BTreeMap::new();
            for s in filtered {
                let (Ok(k), Ok(id)) = (entity_kind(&s.entity), entity_id(&s.entity)) else {
                    continue;
                };
                let group = (k as i32, id.namespace.clone(), id.slug.clone());
                let keep = latest
                    .get(&group)
                    .and_then(|cur| {
                        entity_id(&cur.entity)
                            .ok()
                            .map(|cid| cid.version < id.version)
                    })
                    .unwrap_or(true);
                if keep {
                    latest.insert(group, s);
                }
            }
            filtered = latest.into_values().collect();
        }
        // Apply lifecycle_status_in / lifecycle_status_not_in filters before
        // pagination so page offsets remain stable for the same filter params.
        // "" in either list matches entities with no LifecycleAnnotation.
        if !req.lifecycle_status_in.is_empty() || !req.lifecycle_status_not_in.is_empty() {
            filtered.retain(|s| {
                let status = entity_lifecycle_status(&s.entity);
                let status_key: &str = status.as_deref().unwrap_or("");
                passes_lifecycle_filter(
                    status_key,
                    &req.lifecycle_status_in,
                    &req.lifecycle_status_not_in,
                )
            });
        }
        let total = filtered.len();
        let slice: Vec<pb::Entity> = filtered
            .into_iter()
            .skip(offset)
            .take(page_size)
            .map(|s| s.entity.clone())
            .collect();
        let next_offset = offset + slice.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::ListEntitiesResponse {
            entities: slice,
            next_page_token,
            snapshot_truncated,
        }))
    }

    async fn search_entities(
        &self,
        req: Request<pb::SearchEntitiesRequest>,
    ) -> Result<Response<pb::SearchEntitiesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let q = req.query.trim();
        if q.is_empty() {
            return Ok(Response::new(pb::SearchEntitiesResponse {
                results: Vec::new(),
            }));
        }
        const MAX_QUERY_BYTES: usize = 2048;
        if q.len() > MAX_QUERY_BYTES {
            return Err(Status::invalid_argument(format!(
                "query exceeds maximum length of {MAX_QUERY_BYTES} bytes"
            )));
        }
        let mut kinds: Vec<pb::EntityKind> = Vec::with_capacity(req.kinds.len());
        for k in &req.kinds {
            kinds.push(kind_from_i32(*k, "kinds[]")?);
        }
        for ns in &req.namespaces {
            crate::conv::validate_id_component("namespaces[]", ns)?;
        }
        #[allow(clippy::cast_sign_loss)] // guarded: <= 0 branch returns 50, else branch is positive
        let limit = if req.limit <= 0 {
            50_usize
        } else {
            req.limit.min(ADVERTISED_MAX_PAGE_SIZE) as usize
        };
        let kind_labels: Vec<String> = kinds
            .iter()
            .map(|k| crate::search::kind_label_for(*k).to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let query = q.to_string();
        let namespaces = req.namespaces.clone();

        // Every other read path narrows through `snapshot`/`snapshot_for`.
        // This one queries a tantivy index that spans all namespaces, so the
        // lens has to be folded into the namespace filter by hand or a bound
        // caller sees other owners' titles and excerpts. The filter is
        // applied before the limit is taken, so a bound caller still gets a
        // full page of its own hits rather than a page trimmed after the
        // fact. An empty allow-list means "no namespaces", never "all", so
        // it returns early instead of falling through to an unfiltered
        // search.
        let namespaces = if vis.is_unrestricted() {
            namespaces
        } else {
            match self.lens(&vis).await? {
                Lens::Everything => namespaces,
                Lens::Only(visible) => {
                    let allowed: Vec<String> = if namespaces.is_empty() {
                        visible.iter().map(|id| id.as_str().to_owned()).collect()
                    } else {
                        namespaces
                            .into_iter()
                            .filter(|ns| {
                                NamespaceId::parse(ns).is_ok_and(|id| visible.contains(&id))
                            })
                            .collect()
                    };
                    if allowed.is_empty() {
                        return Ok(Response::new(pb::SearchEntitiesResponse {
                            results: Vec::new(),
                        }));
                    }
                    allowed
                }
            }
        };

        // Branch writes are not indexed (see branching.md). When a branch
        // header is present, search an index over the merged view instead of
        // the baseline tantivy index. That index is cached per branch and
        // keyed by a hash of the view it was built from, so a branch that
        // has not moved is searched, not re-indexed. Hash, build, and query
        // all run off the async runtime so a large snapshot cannot stall
        // other RPCs (and so a tantivy panic surfaces as Internal via
        // JoinError, matching the baseline path).
        let hits = if let Some(branch_name) = branch.clone() {
            let all = self.snapshot_for(Some(branch_name.as_str()), &vis).await?;
            let query = query.clone();
            let kind_labels = kind_labels.clone();
            let namespaces = namespaces.clone();
            let cache = self.branch_search_cache.clone();
            let metrics = self.metrics.clone();
            tokio::task::spawn_blocking(move || -> Result<Vec<_>, Status> {
                let _span = tracing::info_span!("search_query_branch").entered();
                let version = crate::search::ViewVersion::of(all.as_ref());
                let index = if let Some(cached) = cache.get(&branch_name, &version) {
                    metrics.record_branch_search_index_hit();
                    cached
                } else {
                    metrics.record_branch_search_index_miss();
                    let built = Arc::new(crate::search::SearchIndex::new().map_err(|e| {
                        Status::internal(format!("branch search index init failed: {e}"))
                    })?);
                    built.replace_all(all.as_ref()).map_err(|e| {
                        Status::internal(format!("branch search index build failed: {e}"))
                    })?;
                    cache.insert(branch_name, version, built.clone());
                    built
                };
                index
                    .search(&query, &kind_labels, &namespaces, limit)
                    .map_err(|e| match e {
                        tantivy::TantivyError::InvalidArgument(msg) => {
                            Status::invalid_argument(msg)
                        }
                        other => Status::internal(format!("search failed: {other}")),
                    })
            })
            .await
            .map_err(|e| Status::internal(format!("branch search task panicked: {e}")))??
        } else if let Some(owner) = vis.owner() {
            // `self.search_index` spans every namespace, so its BM25
            // statistics are shaped by every tenant's content. Searching an
            // index built fresh from this caller's own (already cached)
            // `snapshot` instead keeps scoring confined to what it can see,
            // the same way the branch path above is confined to one branch's
            // merged view.
            let all = self.snapshot(&vis).await?;
            let owner_key = owner.as_str().to_string();
            let query = query.clone();
            let kind_labels = kind_labels.clone();
            let namespaces = namespaces.clone();
            let cache = self.owner_search_cache.clone();
            tokio::task::spawn_blocking(move || -> Result<Vec<_>, Status> {
                let _span = tracing::info_span!("search_query_owner").entered();
                let version = crate::search::ViewVersion::of(all.as_ref());
                let index = if let Some(cached) = cache.get(&owner_key, &version) {
                    cached
                } else {
                    let built = Arc::new(crate::search::SearchIndex::new().map_err(|e| {
                        Status::internal(format!("owner search index init failed: {e}"))
                    })?);
                    built.replace_all(all.as_ref()).map_err(|e| {
                        Status::internal(format!("owner search index build failed: {e}"))
                    })?;
                    cache.insert(owner_key, version, built.clone());
                    built
                };
                index
                    .search(&query, &kind_labels, &namespaces, limit)
                    .map_err(|e| match e {
                        tantivy::TantivyError::InvalidArgument(msg) => {
                            Status::invalid_argument(msg)
                        }
                        other => Status::internal(format!("search failed: {other}")),
                    })
            })
            .await
            .map_err(|e| Status::internal(format!("owner search task panicked: {e}")))??
        } else {
            self.ensure_search_index().await?;
            let search_index = self.search_index.clone();
            tokio::task::spawn_blocking(move || {
                let _span = tracing::info_span!("search_query").entered();
                search_index.search(&query, &kind_labels, &namespaces, limit)
            })
            .await
            .map_err(|e| Status::internal(format!("search task panicked: {e}")))?
            .map_err(|e| match e {
                tantivy::TantivyError::InvalidArgument(msg) => Status::invalid_argument(msg),
                other => Status::internal(format!("search failed: {other}")),
            })?
        };
        let results = hits
            .into_iter()
            .map(|(entity, score, excerpt)| pb::SearchResult {
                entity: Some(entity),
                score,
                excerpt,
            })
            .collect();
        Ok(Response::new(pb::SearchEntitiesResponse { results }))
    }

    async fn list_versions(
        &self,
        req: Request<pb::ListVersionsRequest>,
    ) -> Result<Response<pb::ListVersionsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        if req.slug.is_empty() {
            return Err(Status::invalid_argument("slug is required"));
        }
        if !req.namespace.is_empty() {
            crate::conv::validate_id_component("namespace", &req.namespace)?;
        }
        crate::conv::validate_id_component("slug", &req.slug)?;
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;
        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let mut all_versions: Vec<pb::Entity> = all
            .iter()
            .filter_map(|s| {
                let Ok(k) = entity_kind(&s.entity) else {
                    return None;
                };
                if k != kind {
                    return None;
                }
                let Ok(id) = entity_id(&s.entity) else {
                    return None;
                };
                if !req.namespace.is_empty() && id.namespace != req.namespace {
                    return None;
                }
                if id.slug != req.slug {
                    return None;
                }
                Some(s.entity.clone())
            })
            .collect();
        all_versions.sort_by_key(|e| entity_id(e).map_or(0, |id| id.version));
        let total = all_versions.len();
        let versions: Vec<pb::Entity> = all_versions
            .into_iter()
            .skip(offset)
            .take(page_size)
            .collect();
        let next_offset = offset + versions.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::ListVersionsResponse {
            versions,
            next_page_token,
            snapshot_truncated,
        }))
    }

    async fn get_latest_version(
        &self,
        req: Request<pb::GetLatestVersionRequest>,
    ) -> Result<Response<pb::GetLatestVersionResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        if req.slug.is_empty() {
            return Err(Status::invalid_argument("slug is required"));
        }
        if !req.namespace.is_empty() {
            crate::conv::validate_id_component("namespace", &req.namespace)?;
        }
        crate::conv::validate_id_component("slug", &req.slug)?;
        let lens = self.lens(&vis).await?;
        let entity = get_latest_version_with_cap(
            &self.store,
            &lens,
            kind,
            &req.namespace,
            &req.slug,
            MAX_PROJECTION_ENTITIES,
            branch.as_deref(),
        )
        .await?;
        Ok(Response::new(pb::GetLatestVersionResponse { entity }))
    }

    async fn get_supersession_chain(
        &self,
        req: Request<pb::GetSupersessionChainRequest>,
    ) -> Result<Response<pb::GetSupersessionChainResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        let id = require_id(req.id.as_ref(), "")?.clone();
        let direction = pb::get_supersession_chain_request::Direction::try_from(req.direction)
            .unwrap_or(pb::get_supersession_chain_request::Direction::Both);
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;
        let all = self.snapshot_for(branch.as_deref(), &vis).await?;

        let mut ancestors = graph::supersession_history(&all, kind, &id); // newest..oldest, incl. self
        let descendants = graph::supersession_descendants(&all, kind, &id);

        let want_anc = matches!(
            direction,
            pb::get_supersession_chain_request::Direction::Ancestors
                | pb::get_supersession_chain_request::Direction::Both
                | pb::get_supersession_chain_request::Direction::Unspecified
        );
        let want_desc = matches!(
            direction,
            pb::get_supersession_chain_request::Direction::Descendants
                | pb::get_supersession_chain_request::Direction::Both
                | pb::get_supersession_chain_request::Direction::Unspecified
        );

        let mut refs: Vec<pb::EntityRef> = Vec::new();
        if want_anc {
            ancestors.reverse(); // now oldest..self
            refs.extend(ancestors);
        } else {
            refs.push(pb::EntityRef {
                kind: kind as i32,
                id: Some(id.clone()),
            });
        }
        if want_desc {
            refs.extend(descendants);
        }

        let all_chain = graph::resolve_entities(&all, &refs);
        let total = all_chain.len();
        let chain: Vec<pb::Entity> = all_chain.into_iter().skip(offset).take(page_size).collect();
        let next_offset = offset + chain.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::GetSupersessionChainResponse {
            chain,
            next_page_token,
        }))
    }

    async fn get_incoming_references(
        &self,
        req: Request<pb::GetReferencesRequest>,
    ) -> Result<Response<pb::GetReferencesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        let id = require_id(req.id.as_ref(), "")?.clone();
        self.require_visible(&vis, &id.namespace).await?;
        let mut filter_kinds: Vec<pb::EntityKind> = Vec::with_capacity(req.filter_kinds.len());
        for k in &req.filter_kinds {
            filter_kinds.push(kind_from_i32(*k, "filter_kinds[]")?);
        }
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;
        // One snapshot stamps the reference and checks its occurrence. Row and
        // occurrence accounting covers every schema that snapshot examined.
        // Status and the output charge apply only to the page returned here,
        // and a later read must not supply the path.
        if let Some(branch_name) = branch.as_deref() {
            self.require_branch(branch_name).await?;
        }
        let (snapshot, truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let discovered = self
            .architecture_reference_snapshot(&snapshot, branch.as_deref(), &vis)
            .await?;
        self.refuse_omitted_schema_referrers(
            &snapshot,
            branch.as_deref(),
            &vis,
            &filter_kinds,
            truncated,
        )
        .await?;
        let mut budget = trogon_atlas_core::business_data::ReferenceBudget::default();
        Self::account_examined_schemas(
            &mut budget,
            discovered.iter().map(|stored| &stored.entity),
        )?;
        let index = ReferenceIndexPurpose::Discovery.build(&discovered)?;
        let owners: HashMap<pb::EntityKey, pb::Entity> = discovered
            .iter()
            .filter_map(|stored| {
                let kind = trogon_atlas_store::refs::entity_kind(&stored.entity)?;
                let id = trogon_atlas_store::refs::entity_id(&stored.entity)?;
                Some((pb::EntityKey::new(kind, id), stored.entity.clone()))
            })
            .collect();
        let refs = index.incoming(kind, &id).to_vec();
        // Incoming refs have the queried entity in `to`; the referrer kind
        // lives in `from`.
        let all_references = graph::filter_refs_by_kinds(refs, &filter_kinds, graph::RefSide::From);
        let total = all_references.len();
        let mut references: Vec<pb::Reference> = all_references
            .into_iter()
            .skip(offset)
            .take(page_size)
            .collect();
        self.decorate_business_property_status(
            &mut references,
            None,
            branch.as_deref(),
            &vis,
            Some(&owners),
            &mut budget,
        )
        .await?;
        let next_offset = offset + references.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::GetReferencesResponse {
            references,
            next_page_token,
        }))
    }

    async fn get_outgoing_references(
        &self,
        req: Request<pb::GetReferencesRequest>,
    ) -> Result<Response<pb::GetReferencesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        let id = require_id(req.id.as_ref(), "")?;
        // The root is fetched by key, so the lensed snapshot below
        // narrows the neighbourhood but never the root itself.
        self.require_visible(&vis, &id.namespace).await?;
        let mut filter_kinds: Vec<pb::EntityKind> = Vec::with_capacity(req.filter_kinds.len());
        for k in &req.filter_kinds {
            filter_kinds.push(kind_from_i32(*k, "filter_kinds[]")?);
        }
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;
        let stored = self
            .store
            .get(kind, id, branch.as_deref())
            .await
            .map_err(store_err)?;
        graph::validate_responsibility_discovery_budget(std::slice::from_ref(&stored))?;
        let snap = self.snapshot_for(branch.as_deref(), &vis).await?;
        let known: std::collections::HashSet<_> = snap
            .iter()
            .filter_map(|se| {
                let k = trogon_atlas_store::refs::entity_kind(&se.entity)?;
                let i = trogon_atlas_store::refs::entity_id(&se.entity)?;
                Some(pb::EntityKey::new(k, i))
            })
            .collect();
        let mut refs = graph::outgoing_of_resolved(&stored.entity, &known)?;
        refs.extend(graph::TypeOwners::build(&snap).schema_ref(&stored.entity));
        // Outgoing refs have the queried entity in `from`; the target kind
        // lives in `to`. The owner's inventory is scan work. Status and the
        // output charge stay on the page.
        let mut budget = trogon_atlas_core::business_data::ReferenceBudget::default();
        Self::account_examined_schemas(&mut budget, std::slice::from_ref(&stored.entity))?;
        let all_references = graph::filter_refs_by_kinds(refs, &filter_kinds, graph::RefSide::To);
        let total = all_references.len();
        let mut references: Vec<pb::Reference> = all_references
            .into_iter()
            .skip(offset)
            .take(page_size)
            .collect();
        self.decorate_business_property_status(
            &mut references,
            Some(&stored.entity),
            branch.as_deref(),
            &vis,
            None,
            &mut budget,
        )
        .await?;
        let next_offset = offset + references.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::GetReferencesResponse {
            references,
            next_page_token,
        }))
    }

    async fn get_impact(
        &self,
        req: Request<pb::GetImpactRequest>,
    ) -> Result<Response<pb::GetImpactResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let root = req
            .root
            .ok_or_else(|| Status::invalid_argument("root is required"))?;
        let kind = kind_from_i32(root.kind, "root.kind")?;
        let id = require_id(root.id.as_ref(), "root")?.clone();
        self.require_visible(&vis, &id.namespace).await?;
        let depth_clamped = req.max_depth == 0 || req.max_depth > ADVERTISED_MAX_IMPACT_DEPTH;
        let max_depth = if depth_clamped {
            ADVERTISED_MAX_IMPACT_DEPTH
        } else {
            req.max_depth
        };
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;

        let (snapshot, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let all = self
            .architecture_reference_snapshot(&snapshot, branch.as_deref(), &vis)
            .await?;
        graph::validate_responsibility_discovery_budget(&all)?;
        let graph::Impact {
            nodes: mut all_nodes,
            depth_limited,
        } = graph::impact(&all, kind, &id, max_depth, true, req.include_containers)?;

        if !req.filter_kinds.is_empty() {
            let allowed: std::collections::HashSet<i32> =
                req.filter_kinds.iter().copied().collect();
            all_nodes.retain(|n| {
                n.depth == 0 || n.entity.as_ref().is_some_and(|e| allowed.contains(&e.kind))
            });
        }

        all_nodes.sort_by_cached_key(|node| {
            (
                node.depth,
                node.entity.as_ref().map(|entity| {
                    (
                        entity.kind,
                        entity
                            .id
                            .as_ref()
                            .map(|id| (id.namespace.clone(), id.slug.clone(), id.version)),
                    )
                }),
            )
        });
        let total = all_nodes.len();
        let nodes: Vec<pb::ImpactNode> =
            all_nodes.into_iter().skip(offset).take(page_size).collect();
        let next_offset = offset + nodes.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::GetImpactResponse {
            nodes,
            next_page_token,
            snapshot_truncated,
            effective_max_depth: max_depth,
            depth_clamped,
            depth_limited,
        }))
    }

    async fn classify_impact(
        &self,
        req: Request<pb::ClassifyImpactRequest>,
    ) -> Result<Response<pb::ClassifyImpactResponse>, Status> {
        use crate::impact_classification::{self as ic, Incompleteness};
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let current = req
            .current
            .ok_or_else(|| Status::invalid_argument("current is required"))?;
        let candidate = req
            .candidate
            .ok_or_else(|| Status::invalid_argument("candidate is required"))?;
        let kind = kind_from_i32(current.kind, "current.kind")?;
        if kind_from_i32(candidate.kind, "candidate.kind")? != kind {
            return Err(Status::invalid_argument(
                "candidate must be the same kind as current",
            ));
        }
        let current_id = require_id(current.id.as_ref(), "current")?;
        let candidate_id = require_id(candidate.id.as_ref(), "candidate")?;
        if current_id == candidate_id {
            return Err(Status::invalid_argument(
                "candidate must be a different version from current",
            ));
        }
        self.require_visible(&vis, &current_id.namespace).await?;
        self.require_visible(&vis, &candidate_id.namespace).await?;
        let max_depth = if req.max_depth == 0 {
            ADVERTISED_MAX_IMPACT_DEPTH
        } else {
            req.max_depth.min(ADVERTISED_MAX_IMPACT_DEPTH)
        };
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;

        let (everything, truncated) = match branch.as_deref() {
            None => {
                let snap = self.baseline_snapshot_with_truncation().await?;
                (snap.entities, snap.truncated)
            }
            Some(name) => {
                let loaded = graph::load_all(&self.store, Some(name)).await?;
                (Arc::new(loaded.entities), loaded.truncated)
            }
        };
        let all = match branch.as_deref() {
            None => self.narrow_baseline(everything.clone(), &vis).await?,
            Some(_) => self.narrow(everything.clone(), &vis).await?,
        };
        let snapshot_id = snapshot_id_of(&all, &readable_scope(&vis))?;
        let current_entity = self
            .impact_input(&all, truncated, kind, current_id, branch.as_deref())
            .await?;
        let candidate_entity = self
            .impact_input(&all, truncated, kind, candidate_id, branch.as_deref())
            .await?;
        let ops = diff::diff_entities(&current_entity, &candidate_entity);
        graph::validate_responsibility_discovery_budget(&all)?;
        let index = graph::ReverseIndex::build(&all)?;
        let root = pb::EntityKey::new(kind, current_id);
        let excluded = pb::EntityKey::new(kind, candidate_id);
        let dependents = ic::Dependents::walk(&index, &root, &excluded, max_depth);

        let mut incompleteness = std::collections::BTreeSet::new();
        if truncated {
            incompleteness.insert(Incompleteness::SnapshotTruncated);
        }
        if dependents.depth_limited() {
            incompleteness.insert(Incompleteness::DepthLimited);
        }
        if dependents.has_unresolved_referrers() {
            incompleteness.insert(Incompleteness::UnresolvedReferrers);
        }
        if !vis.is_unrestricted() {
            // A hidden entity the index cannot be built over is a dependent
            // that cannot be checked, so it reads as hidden dependents
            // rather than surfacing an error about data the caller cannot see.
            match graph::ReverseIndex::build(&everything) {
                Ok(full_index) => {
                    let unseen = ic::Dependents::walk(&full_index, &root, &excluded, max_depth);
                    if !unseen.is_subset_of(&dependents)
                        || (unseen.depth_limited() && !dependents.depth_limited())
                    {
                        incompleteness.insert(Incompleteness::HiddenDependents);
                    }
                }
                Err(_) => {
                    incompleteness.insert(Incompleteness::HiddenDependents);
                }
            }
        }

        let report = ic::classify(&ic::Comparison {
            current: &current_entity,
            candidate: &candidate_entity,
            ops: &ops,
            snapshot: &all,
            index: &index,
            dependents: &dependents,
            incompleteness,
        });
        let total = report.dependents.len();
        let verdict = report.verdict_proto() as i32;
        let page: Vec<pb::DependentImpact> = report
            .dependents
            .into_iter()
            .skip(offset)
            .take(page_size)
            .collect();
        let next_offset = offset + page.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::ClassifyImpactResponse {
            ops,
            verdict,
            incompleteness: report
                .incompleteness
                .into_iter()
                .map(|reason| reason as i32)
                .collect(),
            uncovered_changes: report.uncovered_changes,
            counts: Some(report.counts),
            dependents: page,
            next_page_token,
            snapshot_id,
        }))
    }

    async fn retarget_references(
        &self,
        req: Request<pb::RetargetReferencesRequest>,
    ) -> Result<Response<pb::RetargetReferencesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        // Under a branch header the sweep runs over the merged view and every
        // rewrite lands as a branch delta, so a version migration -- mint
        // `@2`, retarget every referrer, drain the stale references -- is
        // stageable as one reviewable change set. That is the change set
        // branches exist for.
        //
        // A referrer visible only on baseline is still a referrer this branch
        // sees, so rewriting it copies it into the branch (copy-on-write, the
        // same thing an ordinary branch put does). Skipping those instead
        // would leave the branch's own merged view holding references to the
        // entity being migrated away from, which is the state the migration
        // exists to remove.
        let branch = Self::branch_from_metadata(&req)?;
        // Every referrer of `from` is rewritten, wherever it lives, and which
        // entities those are is only known after scanning the reverse index.
        // `Unbounded` is the honest description: a namespace-scoped principal
        // cannot use this RPC at all. Under baseline protection it requires
        // Admin unless it carries a branch, which is the ordinary way in.
        self.authorize_write(
            Self::principal_from_metadata(&req).as_ref(),
            branch.as_deref(),
            &WriteTargets::Unbounded,
        )
        .await?;
        let preview = invariant_admission::preview_request(
            &req,
            pb::RetargetReferencesRequest {
                dry_run: true,
                ..req.get_ref().clone()
            },
        );
        let req = req.into_inner();
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }

        let from = req
            .from
            .ok_or_else(|| Status::invalid_argument("from is required"))?;
        let to = req
            .to
            .ok_or_else(|| Status::invalid_argument("to is required"))?;

        let from_kind = kind_from_i32(from.kind, "from.kind")?;
        let to_kind = kind_from_i32(to.kind, "to.kind")?;

        if from_kind != to_kind {
            return Err(Status::invalid_argument(
                "from and to must be the same EntityKind",
            ));
        }

        let from_id = require_id(from.id.as_ref(), "from")?.clone();
        let to_id = require_id(to.id.as_ref(), "to")?.clone();

        let mut filter_kinds: Vec<pb::EntityKind> = Vec::with_capacity(req.filter_kinds.len());
        for k in &req.filter_kinds {
            filter_kinds.push(kind_from_i32(*k, "filter_kinds[]")?);
        }

        // Verify `to` exists before touching any referrer. NOT_FOUND here
        // means the caller is pointing to a nonexistent entity. Resolved
        // through the branch, since the migration target is usually minted on
        // the branch and does not exist on baseline yet.
        self.store
            .get(to_kind, &to_id, branch.as_deref())
            .await
            .map_err(store_err)?;

        let invariant_scope = InvariantScope::of(branch.as_deref());
        let invariant_ticket = if req.dry_run {
            None
        } else {
            Some(
                self.ticket_by_preview(
                    invariant_scope,
                    preview,
                    |preview| self.retarget_references(preview),
                    |response: &pb::RetargetReferencesResponse| {
                        Some(response.invariant_check.clone())
                    },
                )
                .await?,
            )
        };

        // Acquire the mutation lock; concurrent batches must not interleave.
        let guard = self.lock_mutations().await;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let target = self
            .store
            .get(to_kind, &to_id, branch.as_deref())
            .await
            .map_err(store_err)?;
        if branch.is_none() {
            self.invalidate_snapshot().await;
        }

        let index = self
            .reference_index_for(
                branch.as_deref(),
                &vis,
                ReferenceIndexPurpose::CompleteReferrers,
            )
            .await?;
        let referrers: Vec<pb::Reference> = index.incoming(from_kind, &from_id).to_vec();

        let referrers: Vec<pb::Reference> = if filter_kinds.is_empty() {
            referrers
        } else {
            referrers
                .into_iter()
                .filter(|r| {
                    r.from
                        .as_ref()
                        .and_then(|f| pb::EntityKind::try_from(f.kind).ok())
                        .is_some_and(|k| filter_kinds.contains(&k))
                })
                .collect()
        };

        let mut result_owners = std::collections::HashSet::new();
        for reference in &referrers {
            let owner = reference
                .from
                .as_ref()
                .ok_or_else(|| Status::internal("reverse index entry missing from"))?;
            let kind = kind_from_i32(owner.kind, "referrer.kind")?;
            let id = require_id(owner.id.as_ref(), "referrer")?;
            if result_owners.insert(pb::EntityKey::new(kind, id)) && result_owners.len() > 4_096 {
                return Err(Status::resource_exhausted(
                    "retarget output budget exceeded",
                ));
            }
        }

        // Load every referrer, apply the in-memory rewrite, and stage the
        // rewritten entity for a batch write. Per-referrer load errors are
        // captured in results and do not abort the rest of the referrers.
        let mut results: Vec<pb::retarget_references_response::Result> =
            Vec::with_capacity(referrers.len());
        let mut staged: Vec<(pb::EntityKind, pb::Entity)> = Vec::new();
        let mut load_fail_count: u32 = 0;
        let mut rewritten_owners = std::collections::HashSet::new();

        for referrer_ref in &referrers {
            let referrer_from = referrer_ref
                .from
                .as_ref()
                .ok_or_else(|| Status::internal("reverse index entry missing from"))?;
            let r_kind = kind_from_i32(referrer_from.kind, "referrer.kind")?;
            let r_id = require_id(referrer_from.id.as_ref(), "referrer")?.clone();
            if !rewritten_owners.insert(pb::EntityKey::new(r_kind, &r_id)) {
                continue;
            }

            let stored = match self.store.get(r_kind, &r_id, branch.as_deref()).await {
                Ok(s) => s,
                Err(e) => {
                    results.push(pb::retarget_references_response::Result {
                        referrer: Some(referrer_from.clone()),
                        fields: Vec::new(),
                        error: format!("load failed: {e}"),
                    });
                    load_fail_count += 1;
                    continue;
                }
            };

            if crate::responsibility_resources::assignments(&stored.entity)
                .iter()
                .any(|assignment| {
                    assignment.subject.as_ref().is_some_and(|subject| {
                        !matches!(
                            subject.selection,
                            Some(pb::responsibility_subject::Selection::Entity(_))
                        ) && crate::responsibility_resources::subject_owner(subject).is_some_and(
                            |owner| {
                                owner.kind == from_kind as i32
                                    && owner.id.as_ref() == Some(&from_id)
                            },
                        )
                    })
                })
            {
                return Err(Status::failed_precondition(
                    "Responsibility local selectors require an explicit guarded replacement using returned owner and local identities",
                ));
            }
            if crate::decision_document_resources::catalog_subjects(&stored.entity)
                .iter()
                .any(|subject| {
                    !matches!(
                        subject.selection,
                        Some(pb::catalog_subject::Selection::Entity(_))
                    ) && trogon_atlas_core::decision_document::subject_owner(subject).is_ok_and(
                        |owner| {
                            owner.kind == from_kind as i32 && owner.id.as_ref() == Some(&from_id)
                        },
                    )
                })
                || crate::decision_document_resources::documents(&stored.entity)
                    .iter()
                    .any(|selection| {
                        matches!(
                            selection.selection,
                            Some(pb::document_selection::Selection::Anchor(_))
                        ) && trogon_atlas_core::decision_document::document_owner(selection)
                            .is_ok_and(|owner| {
                                owner.kind == from_kind as i32
                                    && owner.id.as_ref() == Some(&from_id)
                            })
                    })
            {
                return Err(Status::failed_precondition("Catalog local selectors require an explicit guarded replacement using returned owner and local identities"));
            }
            let mut entity = stored.entity.clone();
            let mut fields = if from_kind == pb::EntityKind::Document {
                if let Some(pb::entity::Kind::Term(value)) = &mut entity.kind {
                    trogon_atlas_core::glossary::retarget_evidence(value, &from_id, &target.entity)
                        .map_err(|error| Status::failed_precondition(error.to_string()))?
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            if let Some(pb::entity::Kind::Term(value)) = &mut entity.kind {
                let moves = value.properties.iter().any(|binding| {
                    trogon_atlas_core::term_properties::owner(binding)
                        == Some((from_kind, Some(&from_id)))
                });
                // Re-pinning moves the incarnation and shape with the id,
                // which plain id rewriting would leave pointing at the source.
                let pool = if moves
                    && trogon_atlas_core::term_properties::owner_fields(&target.entity, None)
                        .is_none()
                {
                    Some(
                        self.transcode_pool(&to_id.namespace, branch.as_deref())
                            .await?,
                    )
                } else {
                    None
                };
                fields.extend(
                    trogon_atlas_core::term_properties::retarget_properties(
                        value,
                        from_kind,
                        &from_id,
                        &target.entity,
                        pool.as_ref(),
                    )
                    .map_err(|error| Status::failed_precondition(error.to_string()))?,
                );
            }
            fields.extend(
                trogon_atlas_core::refs::try_retarget_refs(
                    &mut entity,
                    from_kind,
                    &from_id,
                    &to_id,
                )
                .map_err(|_| graph::malformed_metadata())?,
            );
            trogon_atlas_core::connections::renew_retargeted_connection_ids(
                &stored.entity,
                &mut entity,
            )
            .map_err(|error| Status::invalid_argument(error.to_string()))?;

            results.push(pb::retarget_references_response::Result {
                referrer: Some(referrer_from.clone()),
                fields: fields.clone(),
                error: String::new(),
            });

            if !fields.is_empty() {
                staged.push((r_kind, entity));
            }
        }

        let metas: Vec<OpMetaLike> = staged
            .iter()
            .map(|(kind, entity)| {
                let id = entity_id(entity).cloned().unwrap_or_default();
                OpMetaLike {
                    kind: *kind,
                    id,
                    is_put: true,
                    entity: Some(entity.clone()),
                }
            })
            .collect();

        self.refuse_unapproved(branch.as_deref(), metas.iter().map(|m| (m.kind, &m.id)))?;
        self.refuse_protected(metas.iter().map(|m| (m.kind, &m.id)))
            .await?;
        self.validate_architecture_writes(&metas, branch.as_deref(), &vis)
            .await?;
        self.validate_business_writes(&metas, branch.as_deref(), &vis)
            .await?;

        let staged_count = u32::try_from(staged.len()).unwrap_or(u32::MAX);

        if req.dry_run {
            let (before, truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            let overlay: Vec<(pb::EntityKind, &pb::Id, Option<&pb::Entity>)> = staged
                .iter()
                .filter_map(|(kind, entity)| {
                    Some((
                        *kind,
                        trogon_atlas_store::refs::entity_id(entity)?,
                        Some(entity),
                    ))
                })
                .collect();
            let retired: &[pb::EntityRef] = if from == to {
                &[]
            } else {
                std::slice::from_ref(&from)
            };
            let report = graph::unbridged_removals(&world_after(&before, &overlay), retired)
                .unwrap_or(graph::UnbridgedReport {
                    removals: Vec::new(),
                    incomplete: true,
                });
            drop(guard);
            let changes: Vec<invariant_admission::Change> = metas
                .iter()
                .map(|m| (m.kind, m.id.clone(), m.entity.clone()))
                .collect();
            let invariant_check = self
                .check_invariants(invariant_scope, &changes, &vis)
                .await?;
            return Ok(Response::new(pb::RetargetReferencesResponse {
                invariant_check,
                rewritten: staged_count,
                failed: load_fail_count,
                results,
                unbridged_removals: report.removals,
                unbridged_removals_incomplete: report.incomplete
                    || truncated
                    || !vis.is_unrestricted(),
            }));
        }
        if staged.is_empty() {
            // Nothing applies, so there is nothing for the verdict to go
            // stale against; report it as the dry run does.
            let invariant_check = invariant_ticket
                .as_ref()
                .map_or(Ok(None), invariant_admission::InvariantTicket::preview)?;
            return Ok(Response::new(pb::RetargetReferencesResponse {
                invariant_check,
                rewritten: staged_count,
                failed: load_fail_count,
                results,
                ..Default::default()
            }));
        }

        let invariant_check = match invariant_ticket.as_ref() {
            Some(ticket) => self.invariant_gate(invariant_scope, ticket)?,
            None => None,
        };

        // Apply staged writes through the existing batch machinery.
        use trogon_atlas_store::store::MutationOp;
        let ops: Vec<MutationOp> = staged
            .iter()
            .map(|(kind, entity)| MutationOp::Put {
                kind: *kind,
                entity: entity.clone(),
                if_match: None,
                force: false,
            })
            .collect();

        let mut changeset =
            PendingChangeset::mint("RetargetReferences", &author, branch.as_deref());
        match self.store.batch_apply(&ops, changeset.write_ctx()).await {
            Ok(outcomes) => {
                changeset.record_batch(&metas, &outcomes);
                self.record_changeset(changeset, git_mirror::batch_commit_message(outcomes.len()))
                    .await;
                // A branch rewrite touched no baseline row and no baseline
                // cache, so it skips every baseline side effect (git mirror,
                // search index, snapshot invalidation) exactly as an ordinary
                // branch put does.
                if branch.is_none() {
                    self.apply_batch_side_effects(&metas, &outcomes, author)
                        .await;
                    self.invalidate_snapshot().await;
                }
                Ok(Response::new(pb::RetargetReferencesResponse {
                    invariant_check,
                    rewritten: u32::try_from(outcomes.len()).unwrap_or(u32::MAX),
                    failed: load_fail_count,
                    results,
                    ..Default::default()
                }))
            }
            Err(e) => {
                if e.is_partial_apply() {
                    self.note_entity_write(branch.as_deref(), true).await;
                }
                tracing::warn!(error = %e, "retarget_references batch_apply failed");
                for r in &mut results {
                    if r.error.is_empty() && !r.fields.is_empty() {
                        r.error = format!("write failed: {e}");
                    }
                }
                Ok(Response::new(pb::RetargetReferencesResponse {
                    invariant_check: None,
                    rewritten: 0,
                    failed: load_fail_count + staged_count,
                    results,
                    ..Default::default()
                }))
            }
        }
    }

    async fn get_slice_projection(
        &self,
        req: Request<pb::GetSliceProjectionRequest>,
    ) -> Result<Response<pb::GetSliceProjectionResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        if !matches!(
            kind,
            pb::EntityKind::CommandSlice
                | pb::EntityKind::ReadModelSlice
                | pb::EntityKind::AutomationSlice
                | pb::EntityKind::UiSlice
        ) {
            return Err(Status::invalid_argument("kind must be a *_SLICE kind"));
        }
        let id = require_id(req.id.as_ref(), "")?;
        // The root is fetched by key, so the lensed snapshot below
        // narrows the neighbourhood but never the root itself.
        self.require_visible(&vis, &id.namespace).await?;
        let stored = match self.store.get(kind, id, branch.as_deref()).await {
            Ok(stored) => stored,
            Err(err) => return Err(self.read_err(err, &vis, branch.as_deref(), kind, id).await),
        };
        let slice = slice_from_entity(&stored.entity)
            .ok_or_else(|| Status::internal("slice entity kind mismatch"))?;

        let root = pb::EntityRef {
            kind: kind as i32,
            id: Some(id.clone()),
        };
        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let graph::Closure {
            mut entities,
            truncated,
            ..
        } = graph::closure(&all, &[root], MAX_PROJECTION_ENTITIES, &self.metrics)?;
        // The closure includes the slice itself; the projection ships the
        // slice separately on `slice`.
        entities.remove(&trogon_atlas_proto::canonical::id_string(kind, id));

        Ok(Response::new(pb::GetSliceProjectionResponse {
            projection: Some(pb::SliceProjection {
                slice: Some(slice),
                entities,
            }),
            truncated: truncated || snapshot_truncated,
        }))
    }

    async fn get_storyboard_projection(
        &self,
        req: Request<pb::GetStoryboardProjectionRequest>,
    ) -> Result<Response<pb::GetStoryboardProjectionResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let id = require_id(req.id.as_ref(), "")?;
        // The root is fetched by key, so the lensed snapshot below
        // narrows the neighbourhood but never the root itself.
        self.require_visible(&vis, &id.namespace).await?;
        let kind = pb::EntityKind::Storyboard;
        let stored = match self.store.get(kind, id, branch.as_deref()).await {
            Ok(stored) => stored,
            Err(err) => return Err(self.read_err(err, &vis, branch.as_deref(), kind, id).await),
        };
        let Some(pb::entity::Kind::Storyboard(storyboard)) = stored.entity.kind.clone() else {
            return Err(Status::internal("storyboard entity kind mismatch"));
        };

        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let by_key = graph::entity_lookup(&all);

        // Inline slices that the storyboard names.
        let mut slices: Vec<pb::Slice> = Vec::new();
        for sr in &storyboard.slices {
            let Some(sid) = sr.id.as_ref() else { continue };
            for k in [
                pb::EntityKind::CommandSlice,
                pb::EntityKind::ReadModelSlice,
                pb::EntityKind::AutomationSlice,
                pb::EntityKind::UiSlice,
            ] {
                let key = pb::EntityKey::new(k, sid);
                if let Some(ent) = by_key.get(&key) {
                    if let Some(s) = slice_from_entity(ent) {
                        slices.push(s);
                        break;
                    }
                }
            }
        }

        let root = pb::EntityRef {
            kind: pb::EntityKind::Storyboard as i32,
            id: Some(id.clone()),
        };
        let graph::Closure {
            mut entities,
            truncated,
            ..
        } = graph::closure(&all, &[root], MAX_PROJECTION_ENTITIES, &self.metrics)?;
        entities.remove(&trogon_atlas_proto::canonical::id_string(
            pb::EntityKind::Storyboard,
            id,
        ));

        Ok(Response::new(pb::GetStoryboardProjectionResponse {
            projection: Some(pb::StoryboardProjection {
                storyboard: Some(storyboard),
                slices,
                entities,
            }),
            truncated: truncated || snapshot_truncated,
        }))
    }

    async fn get_event_model_projection(
        &self,
        req: Request<pb::GetEventModelProjectionRequest>,
    ) -> Result<Response<pb::GetEventModelProjectionResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let principal = Self::principal_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let id = require_id(req.id.as_ref(), "")?;
        if !req.as_of_changeset.is_empty() && !req.as_of_time.is_empty() {
            return Err(Status::invalid_argument(
                "as_of_changeset and as_of_time are mutually exclusive; send one",
            ));
        }
        let as_of_time = if req.as_of_time.is_empty() {
            None
        } else {
            Some(
                as_of::AsOfTime::parse(&req.as_of_time, OffsetDateTime::now_utc())
                    .map_err(|e| Status::invalid_argument(e.to_string()))?,
            )
        };
        if (!req.as_of_changeset.is_empty() || as_of_time.is_some()) && branch.is_some() {
            return Err(Status::invalid_argument(
                "as-of reads cover baseline history only; send them without a branch header",
            ));
        }
        // The root is fetched by key, so the lensed snapshot below
        // narrows the neighbourhood but never the root itself.
        self.require_visible(&vis, &id.namespace).await?;
        let as_of_changeset = match as_of_time {
            Some(at) => {
                let lens = self.lens(&vis).await?;
                self.baseline_changeset_at(at, &req.as_of_time, &lens)
                    .await?
            }
            None => req.as_of_changeset.clone(),
        };
        let (em, all, load_incomplete) = if as_of_changeset.is_empty() {
            let kind = pb::EntityKind::EventModel;
            let stored = match self.store.get(kind, id, branch.as_deref()).await {
                Ok(stored) => stored,
                Err(err) => {
                    return Err(self.read_err(err, &vis, branch.as_deref(), kind, id).await)
                }
            };
            let Some(pb::entity::Kind::EventModel(em)) = stored.entity.kind.clone() else {
                return Err(Status::internal("event_model entity kind mismatch"));
            };
            let (all, snapshot_truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            (em, all, snapshot_truncated)
        } else {
            let AsOfView {
                entities: all,
                incomplete,
                ..
            } = self
                .snapshot_as_of(
                    &as_of_changeset,
                    &vis,
                    principal.as_ref(),
                    (pb::EntityKind::EventModel, id),
                    false,
                )
                .await?;
            // The live row may be gone or newer, so the root comes from the
            // rewound set like everything it references.
            let em = all
                .iter()
                .find_map(|se| match se.entity.kind.as_ref() {
                    Some(pb::entity::Kind::EventModel(em)) if em.id.as_ref() == Some(id) => {
                        Some(em.clone())
                    }
                    _ => None,
                })
                .ok_or_else(|| store_err(trogon_atlas_store::error::StoreError::NotFound))?;
            (em, all, incomplete)
        };
        let root_refs: Vec<pb::EntityRef> = em.members.clone();
        let graph::Closure {
            mut entities,
            truncated,
            ..
        } = graph::closure(&all, &root_refs, MAX_PROJECTION_ENTITIES, &self.metrics)?;
        if !req.include_cross_model {
            let own_ns = id.namespace.clone();
            entities.retain(|_, e| {
                trogon_atlas_store::refs::entity_id(e).is_some_and(|i| i.namespace == own_ns)
            });
        }
        Ok(Response::new(pb::GetEventModelProjectionResponse {
            projection: Some(pb::EventModelProjection {
                event_model: Some(em),
                entities,
            }),
            truncated: truncated || load_incomplete,
            as_of_changeset,
        }))
    }

    async fn extract_subgraph(
        &self,
        req: Request<pb::ExtractSubgraphRequest>,
    ) -> Result<Response<pb::ExtractSubgraphResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let scope = req
            .scope
            .ok_or_else(|| Status::invalid_argument("scope is required"))?;
        let Some(
            pb::analysis_scope::Scope::Slice(root_ref)
            | pb::analysis_scope::Scope::Storyboard(root_ref)
            | pb::analysis_scope::Scope::EventModel(root_ref),
        ) = scope.scope
        else {
            return Err(Status::invalid_argument("scope.scope is required"));
        };
        let _ = kind_from_i32(root_ref.kind, "scope")?;
        let _ = require_id(root_ref.id.as_ref(), "scope")?;

        let (all, load_incomplete) = if matches!(
            pb::EntityKind::try_from(root_ref.kind),
            Ok(pb::EntityKind::Team
                | pb::EntityKind::Person
                | pb::EntityKind::Decision
                | pb::EntityKind::Document)
        ) {
            let id = require_id(root_ref.id.as_ref(), "scope")?;
            self.require_visible(&vis, &id.namespace).await?;
            let (rows, incomplete) = self
                .responsibility_closure_rows(&root_ref, branch.as_deref(), &vis)
                .await?;
            (Arc::new(rows), incomplete)
        } else {
            self.snapshot_with_truncation(branch.as_deref(), &vis)
                .await?
        };
        let graph::Closure {
            entities,
            truncated,
            ..
        } = graph::closure(
            &all,
            std::slice::from_ref(&root_ref),
            MAX_PROJECTION_ENTITIES,
            &self.metrics,
        )?;
        let own_ns = root_ref
            .id
            .as_ref()
            .map(|i| i.namespace.clone())
            .unwrap_or_default();

        let filtered: std::collections::HashMap<String, pb::Entity> = if req.include_cross_model {
            entities
        } else {
            entities
                .into_iter()
                .filter(|(_, e)| {
                    trogon_atlas_store::refs::entity_id(e).is_some_and(|i| i.namespace == own_ns)
                })
                .collect()
        };

        let new_id = req.new_event_model_id.unwrap_or_else(|| pb::Id {
            namespace: own_ns.clone(),
            slug: format!(
                "extracted-{}",
                root_ref
                    .id
                    .as_ref()
                    .map_or_else(|| "subgraph".into(), |i| i.slug.clone())
            ),
            version: 1,
        });

        let members: Vec<pb::EntityRef> = filtered
            .values()
            .filter_map(|e| {
                let k = trogon_atlas_store::refs::entity_kind(e)?;
                let i = trogon_atlas_store::refs::entity_id(e)?.clone();
                Some(pb::EntityRef {
                    kind: k as i32,
                    id: Some(i),
                })
            })
            .collect();

        Ok(Response::new(pb::ExtractSubgraphResponse {
            event_model: Some(pb::EventModel {
                id: Some(new_id),
                title: "Extracted subgraph".into(),
                doc: String::new(),
                members,
                metadata: Vec::new(),
                supersedes: None,
            }),
            entities: filtered,
            truncated: truncated || load_incomplete,
        }))
    }

    async fn export_event_model_manifests(
        &self,
        req: Request<pb::ExportEventModelManifestsRequest>,
    ) -> Result<Response<pb::ExportEventModelManifestsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let id = require_id(req.id.as_ref(), "")?;
        // The root is fetched by key, so the lensed snapshot below
        // narrows the neighbourhood but never the root itself.
        self.require_visible(&vis, &id.namespace).await?;
        let stored = self
            .store
            .get(pb::EntityKind::EventModel, id, branch.as_deref())
            .await
            .map_err(store_err)?;
        // A clipped store load means the walk may have missed members, and
        // an apply from the output would silently drop them.
        let (all, load_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let root_types = self
            .transcode_pool(&id.namespace, branch.as_deref())
            .await?;
        let board = graph::board_closure(
            &all,
            &stored.entity,
            MAX_PROJECTION_ENTITIES,
            &self.metrics,
            &root_types,
        )?;
        let namespaces: std::collections::BTreeSet<&str> = board
            .own
            .iter()
            .chain(&board.external)
            .filter_map(|e| trogon_atlas_store::refs::entity_id(e).map(|i| i.namespace.as_str()))
            .collect();
        let mut types = BTreeMap::from([(id.namespace.as_str(), root_types)]);
        for namespace in namespaces {
            if namespace != id.namespace {
                types.insert(
                    namespace,
                    self.transcode_pool(namespace, branch.as_deref()).await?,
                );
            }
        }
        let rendered = trogon_atlas_client::export::render_board_scoped(
            &board.own,
            &board.external,
            |namespace| types.get(namespace),
        )
        .map_err(|e| Status::internal(format!("rendering manifests: {e:#}")))?;
        Ok(Response::new(pb::ExportEventModelManifestsResponse {
            manifests: rendered.manifests,
            external_manifests: rendered.external_manifests,
            skipped: rendered.skipped,
            truncated: board.truncated || load_truncated,
        }))
    }

    async fn export_attested_model(
        &self,
        req: Request<pb::ExportAttestedModelRequest>,
    ) -> Result<Response<pb::ExportAttestedModelResponse>, Status> {
        use pb::attested_completeness::Reason;
        let vis = Self::visibility_of(&req);
        let principal = Self::principal_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let requested_id = require_id(req.id.as_ref(), "id")?.clone();
        let historical = !req.as_of_changeset.is_empty();
        if historical && branch.is_some() {
            return Err(Status::invalid_argument(
                "as_of_changeset reads baseline history only; send it without a branch header",
            ));
        }
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        self.require_visible(&vis, &requested_id.namespace).await?;
        let signer = self.attested_signer()?;

        // Nothing holds writes off: the export reads one snapshot, binds the
        // bundle to it, and marks whatever moved or could not be resolved.
        let lens = self.lens(&vis).await?;
        let mut reasons = BTreeSet::new();
        let mut unresolved = Unresolved::default();
        let branch_before = match branch.as_deref() {
            Some(name) => Some(self.branch_boundary(name).await?),
            None => None,
        };
        let baseline_before = self.newest_changeset(ChangesetScope::Baseline).await?;
        let mut baseline_read = None;

        let (root, all, snapshot_truncated, history_incomplete, baseline_changeset_id) =
            if historical {
                let AsOfView {
                    entities: all,
                    truncated,
                    incomplete,
                    boundary_verified,
                } = self
                    .snapshot_as_of(
                        &req.as_of_changeset,
                        &vis,
                        principal.as_ref(),
                        (pb::EntityKind::EventModel, &requested_id),
                        true,
                    )
                    .await?;
                if !boundary_verified {
                    reasons.insert(Reason::BoundaryUnverified);
                }
                let root = event_model_in(&all, &requested_id)
                    .ok_or_else(|| store_err(trogon_atlas_store::error::StoreError::NotFound))?;
                (
                    root,
                    all,
                    truncated,
                    incomplete,
                    req.as_of_changeset.clone(),
                )
            } else {
                let (all, truncated, boundary_verified) = self
                    .snapshot_for_attestation(branch.as_deref(), &vis)
                    .await?;
                // A mutation commits its entities before it records its
                // changeset, both under the mutation lock. Waiting for the
                // lock lets one the snapshot caught midway record first, so
                // the changeset read next covers everything the snapshot holds.
                drop(self.lock_mutations().await);
                baseline_read = Some(self.newest_changeset(ChangesetScope::Baseline).await?);
                let root = if let Some(root) = event_model_in(&all, &requested_id) {
                    root
                } else {
                    // Not in the snapshot it was read from: carry the live
                    // copy, marked, rather than attest it as part of it.
                    let stored = if requested_id.version == 0 {
                        let lens = self.lens(&vis).await?;
                        get_latest_version_with_cap(
                            &self.store,
                            &lens,
                            pb::EntityKind::EventModel,
                            &requested_id.namespace,
                            &requested_id.slug,
                            MAX_PROJECTION_ENTITIES,
                            branch.as_deref(),
                        )
                        .await?
                        .map(|entity| StoredEntity {
                            entity,
                            etag: String::new(),
                        })
                        .ok_or_else(|| store_err(trogon_atlas_store::error::StoreError::NotFound))?
                    } else {
                        self.store
                            .get(pb::EntityKind::EventModel, &requested_id, branch.as_deref())
                            .await
                            .map_err(store_err)?
                    };
                    let outside_id = entity_id(&stored.entity)?.clone();
                    unresolved.mark(
                        &pb::EntityKey::new(pb::EntityKind::EventModel, &outside_id),
                        UnresolvedCause::OutsideSnapshot,
                    );
                    if !truncated {
                        reasons.insert(Reason::ConcurrentWrite);
                    }
                    stored.entity
                };
                if !boundary_verified {
                    reasons.insert(Reason::BoundaryUnverified);
                }
                // The newest baseline changeset dates every owner's writes,
                // so only an unrestricted caller may learn it.
                let boundary = if vis.is_unrestricted() {
                    baseline_before.clone()
                } else {
                    String::new()
                };
                (root, all, truncated, false, boundary)
            };
        let id = entity_id(&root)?.clone();
        let root_key = pb::EntityKey::new(pb::EntityKind::EventModel, &id);
        let Some(pb::entity::Kind::EventModel(model)) = root.kind.as_ref() else {
            return Err(Status::internal("stored entity is not an EventModel"));
        };

        let root_types = self
            .transcode_pool(&id.namespace, branch.as_deref())
            .await?;
        let board = graph::board_closure(
            &all,
            &root,
            MAX_PROJECTION_ENTITIES,
            &self.metrics,
            &root_types,
        )?;
        let namespaces: std::collections::BTreeSet<&str> = board
            .own
            .iter()
            .chain(&board.external)
            .filter_map(|e| trogon_atlas_store::refs::entity_id(e).map(|i| i.namespace.as_str()))
            .collect();
        let mut types = BTreeMap::from([(id.namespace.as_str(), root_types)]);
        for namespace in namespaces {
            if namespace != id.namespace {
                types.insert(
                    namespace,
                    self.transcode_pool(namespace, branch.as_deref()).await?,
                );
            }
        }
        let rendered = trogon_atlas_client::export::render_board_scoped(
            &board.own,
            &board.external,
            |namespace| types.get(namespace),
        )
        .map_err(|e| Status::internal(format!("rendering manifests: {e:#}")))?;
        let (closure, entries) = snapshot_identity(board.own.iter().chain(&board.external), true)?;
        let (view, _) = snapshot_identity(all.iter().map(|se| &se.entity), false)?;

        for key in &board.missing {
            let cause = if lens.admits(&key.namespace) {
                UnresolvedCause::Missing
            } else {
                UnresolvedCause::Hidden
            };
            unresolved.mark(key, cause);
        }
        let mut read: std::collections::HashSet<pb::EntityKey> =
            board.missing.iter().cloned().collect();
        read.insert(root_key.clone());
        let snapshot_etags: HashMap<pb::EntityKey, &str> = all
            .iter()
            .filter_map(|se| {
                let kind = trogon_atlas_store::refs::entity_kind(&se.entity)?;
                let id = trogon_atlas_store::refs::entity_id(&se.entity)?;
                Some((pb::EntityKey::new(kind, id), se.etag.as_str()))
            })
            .collect();
        let mut checked = Vec::new();
        for entity in board.own.iter().chain(&board.external) {
            let key = pb::EntityKey::new(entity_kind(entity)?, entity_id(entity)?);
            read.insert(key.clone());
            if historical {
                continue;
            }
            // The bundle carries the snapshot's copy; a live etag that
            // differs means a write landed after the snapshot was read.
            let Some(&etag) = snapshot_etags.get(&key) else {
                continue;
            };
            checked.push((key, etag.to_string()));
        }
        for chunk in checked.chunks(ADVERTISED_MAX_BATCH_GET_KEYS) {
            let keys: Vec<_> = chunk.iter().map(|(key, _)| (key.kind, key.id())).collect();
            let live = self
                .store
                .batch_get(&keys, branch.as_deref())
                .await
                .map_err(store_err)?;
            for ((key, etag), live) in chunk.iter().zip(live) {
                match live {
                    Some(live) if live.etag == *etag => {}
                    Some(_) => {
                        unresolved.mark(key, UnresolvedCause::Changed);
                        reasons.insert(Reason::ConcurrentWrite);
                    }
                    None => {
                        unresolved.mark(key, UnresolvedCause::Deleted);
                        reasons.insert(Reason::ConcurrentWrite);
                    }
                }
            }
        }
        let view_truncated = snapshot_truncated || history_incomplete;
        let bindings = self
            .model_binding_issues(model, &all, branch.as_deref(), view_truncated)
            .await?;
        let issues =
            validation::validate_model_with_bindings(model, &all, &Lens::Everything, &bindings);
        let checks = vec![
            validation::ran_against_snapshot(validation::CHECK_MODEL, 1, view_truncated),
            validation::ran_against_snapshot(validation::CHECK_STRATEGIC, 1, view_truncated),
        ];
        let model_scope = pb::ValidationScope {
            branch: branch.clone().unwrap_or_default(),
            project_id: None,
            domain_id: None,
            namespace: id.namespace.clone(),
            event_model_id: Some(id.clone()),
        };
        let coverage = validation::validation_coverage(
            checks,
            model_scope.clone(),
            model_scope,
            view_truncated,
        );
        let rule_catalog = attested_bundle::rule_catalog_digest(&validation::rule_catalog())
            .map_err(|e| Status::internal(format!("digesting the rule catalog: {e}")))?;

        let rendered_namespaces: BTreeSet<&str> = types.keys().copied().collect();
        if historical {
            // A historical view is rewound from history, so later writes do
            // not move it. Only the live type libraries it rendered through
            // can, checked after rendering so a change mid-export counts.
            if self
                .type_libraries_changed_after(&req.as_of_changeset, &lens, &rendered_namespaces)
                .await?
            {
                reasons.insert(Reason::TypeLibrariesChanged);
            }
        } else if self.newest_changeset(ChangesetScope::Baseline).await? != baseline_before {
            let overlaid = match branch.as_deref() {
                Some(name) => self.branch_overlaid_keys(name).await?,
                None => std::collections::HashSet::new(),
            };
            if self
                .baseline_moved_under(
                    &baseline_before,
                    baseline_read
                        .as_deref()
                        .filter(|read| *read != baseline_before),
                    &lens,
                    &read,
                    (requested_id.version == 0).then_some(&root_key),
                    &rendered_namespaces,
                    &overlaid,
                )
                .await
            {
                reasons.insert(Reason::ConcurrentWrite);
            }
        }
        let branch_changeset_id = match (branch.as_deref(), branch_before) {
            (Some(name), Some(before)) => {
                match self.branch_boundary(name).await {
                    Ok(after) if after == before => {}
                    Ok(_) => {
                        reasons.insert(Reason::ConcurrentWrite);
                    }
                    Err(status) if status.code() == tonic::Code::NotFound => {
                        reasons.insert(Reason::ConcurrentWrite);
                    }
                    Err(status) => return Err(status),
                }
                before.newest_changeset
            }
            _ => String::new(),
        };
        if self.lens(&vis).await? != lens {
            reasons.insert(Reason::ConcurrentWrite);
        }
        if !unresolved.is_empty() {
            reasons.insert(Reason::UnresolvedEntities);
        }

        if snapshot_truncated {
            reasons.insert(Reason::SnapshotTruncated);
        }
        if history_incomplete {
            reasons.insert(Reason::HistoryIncomplete);
        }
        if board.truncated {
            reasons.insert(Reason::ClosureTruncated);
        }
        if !rendered.skipped.is_empty() {
            reasons.insert(Reason::EntitiesSkipped);
        }
        if coverage
            .checks
            .iter()
            .any(|c| c.state() != pb::validation_check_result::State::Completed)
        {
            reasons.insert(Reason::ValidationIncomplete);
        }
        if !reasons.is_empty() && !req.allow_incomplete {
            let names: Vec<&str> = reasons
                .iter()
                .map(pb::attested_completeness::Reason::as_str_name)
                .collect();
            return Err(crate::conv::export_incomplete(
                format!(
                    "the export does not cover its whole scope ({}); pass allow_incomplete to \
                     receive a bundle marked incomplete",
                    names.join(", ")
                ),
                names.join(","),
            ));
        }

        let mode = if historical {
            pb::attested_state::Mode::Historical
        } else {
            pb::attested_state::Mode::Current
        };
        let mut bundle = pb::AttestedModelBundle {
            format: attested_bundle::BUNDLE_FORMAT.to_string(),
            scope: Some(pb::AttestedScope {
                event_model_id: Some(id.clone()),
                branch: branch.unwrap_or_default(),
                lens: Some(attested_lens(&lens)),
            }),
            state: Some(pb::AttestedState {
                mode: mode as i32,
                snapshot_id: view.finish(&readable_scope(&vis)).to_hex(),
                snapshot_entity_count: u32::try_from(view.len()).unwrap_or(u32::MAX),
                closure_id: closure.finish_closure().to_hex(),
                baseline_changeset_id,
                branch_changeset_id,
                closure_truncated: board.truncated,
            }),
            manifests: rendered.manifests,
            external_manifests: rendered.external_manifests,
            entries,
            skipped: rendered.skipped,
            validation: Some(pb::AttestedValidation {
                issues,
                coverage: Some(coverage),
                rule_catalog: Some(pb::RuleCatalogIdentity {
                    digest: rule_catalog.to_hex(),
                    server_version: env!("CARGO_PKG_VERSION").to_string(),
                }),
            }),
            completeness: Some(attested_bundle::Completeness::from_reasons(reasons).to_proto()),
            bundle_digest: String::new(),
            unresolved: unresolved.into_rows(),
            signature: None,
        };
        match signer.as_ref() {
            Some(key) => attested_bundle::seal_signed(&mut bundle, key),
            None => attested_bundle::seal(&mut bundle),
        }
        .map_err(|e| Status::internal(format!("sealing the bundle: {e}")))?;
        Ok(Response::new(pb::ExportAttestedModelResponse {
            bundle: Some(bundle),
        }))
    }

    async fn diff_entities(
        &self,
        req: Request<pb::DiffEntitiesRequest>,
    ) -> Result<Response<pb::DiffEntitiesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let a = req
            .a
            .ok_or_else(|| Status::invalid_argument("a is required"))?;
        let b = req
            .b
            .ok_or_else(|| Status::invalid_argument("b is required"))?;
        let a_kind = kind_from_i32(a.kind, "a.kind")?;
        let b_kind = kind_from_i32(b.kind, "b.kind")?;
        let a_id = require_id(a.id.as_ref(), "a")?;
        let b_id = require_id(b.id.as_ref(), "b")?;
        // Two direct-by-key reads wearing a diff for a hat.
        self.require_visible(&vis, &a_id.namespace).await?;
        self.require_visible(&vis, &b_id.namespace).await?;
        let a_stored = self
            .store
            .get(a_kind, a_id, branch.as_deref())
            .await
            .map_err(store_err)?;
        let b_stored = self
            .store
            .get(b_kind, b_id, branch.as_deref())
            .await
            .map_err(store_err)?;
        let ops = diff::diff_entities(&a_stored.entity, &b_stored.entity);
        Ok(Response::new(pb::DiffEntitiesResponse { ops }))
    }

    async fn put_entity(
        &self,
        req: Request<pb::PutEntityRequest>,
    ) -> Result<Response<pb::PutEntityResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req);
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        operation_receipts::reject_operation_id_with_dry_run(&req.operation_id, req.validate_only)?;
        let mut entity = req
            .entity
            .ok_or_else(|| Status::invalid_argument("entity is required"))?;
        let requested_entity = entity.clone();
        let kind = entity_kind(&entity)?;
        let id = entity_id(&entity)?.clone();
        // A hidden branch must not override a namespace denial or claim a new namespace.
        if branch
            .as_ref()
            .is_err_and(|status| status.code() == tonic::Code::NotFound)
            && principal
                .as_ref()
                .is_some_and(|principal| principal.parent.is_some())
        {
            let namespace = NamespaceId::parse(&id.namespace)
                .map_err(|error| Status::invalid_argument(error.to_string()))?;
            if matches!(
                self.authorizer.may_write(&vis, &namespace).await?,
                WriteVerdict::Denied { .. }
            ) {
                return Err(Status::permission_denied("namespace is not writable"));
            }
        }
        let branch = branch?;
        let protect_reason =
            Self::honored_protection(&mut entity, principal.as_ref(), branch.as_deref())?;
        self.authorize_write_as(
            principal.as_ref(),
            branch.as_deref(),
            &WriteTargets::of(&id.namespace),
            WriteEffect::of(req.validate_only),
        )
        .await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let invariant_scope = InvariantScope::of(branch.as_deref());
        let invariant_pins = self.invariant_pins(invariant_scope);
        validate_entity_content(&entity)?;
        check_project_namespace_conflict(&entity)?;
        check_context_slug(&entity)?;
        let type_library = self
            .type_libraries
            .admit(&*self.store, &entity, branch.as_deref())
            .await?;
        let schema_types = self
            .type_libraries
            .check_schema(&*self.store, &entity, &[], branch.as_deref())
            .await?;
        let annotation_issues = validation::unknown_annotation_type_issues(
            &pb::EntityRef {
                kind: kind as i32,
                id: Some(id.clone()),
            },
            &self
                .type_libraries
                .unknown_annotation_types(&*self.store, &entity, &[], branch.as_deref())
                .await?,
        );

        let ran_scenarios = validation::runs_scenarios(kind);
        let ran_strategic = is_strategic_kind(kind);
        let mut snapshot_truncated = false;
        let mut scenario_issues = if ran_scenarios {
            let (all, truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            snapshot_truncated = truncated;
            validation::validate_scenarios(&entity, &all)
        } else {
            Vec::new()
        };
        if scenario_issues
            .iter()
            .any(|i| i.severity == pb::validation_issue::Severity::Error as i32)
        {
            return Err(Status::invalid_argument(format_scenario_issues(
                &scenario_issues,
            )));
        }
        scenario_issues.extend(annotation_issues);
        // Strategic findings never block: sequential puts of one problem
        // space are order dependent, so a context put before its subdomains
        // is transiently dangling and rejecting it would make the model
        // impossible to build one call at a time. They ride the response.
        if ran_strategic {
            if branch.is_none() {
                self.invalidate_snapshot().await;
            }
            let (all, truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            snapshot_truncated |= truncated;
            let world = world_after(&all, &[(kind, &id, Some(&entity))]);
            scenario_issues.extend(
                validation::strategic_issues_by_change(&[(kind, id.clone())], &all, &world)
                    .into_iter()
                    .flatten(),
            );
        }
        let put_coverage = validation::write_validation_coverage(
            branch.as_deref(),
            1,
            validation::WriteSuites {
                architecture: validation::SuiteRun::over(usize::from(
                    architecture_admission::is_architecture_kind(kind),
                )),
                scenarios: validation::SuiteRun::over(usize::from(ran_scenarios)),
                strategic: validation::SuiteRun::over(usize::from(ran_strategic)),
                snapshot_truncated,
            },
        );

        let invariant_ticket = if let Some(ticket) = self
            .unguarded(
                invariant_scope,
                invariant_pins,
                crate::invariants::declares_invariants(&entity),
            )
            .await?
        {
            ticket
        } else {
            let previous = match self.store.get(kind, &id, branch.as_deref()).await {
                Ok(stored) => Some(stored.entity),
                Err(trogon_atlas_store::error::StoreError::NotFound) => None,
                Err(error) => return Err(store_err(error)),
            };
            let prepared = trogon_atlas_core::connection_persistence::prepare_entity(
                previous.as_ref(),
                &entity,
            )
            .map_err(|error| Status::invalid_argument(error.to_string()))?;
            self.ticket_for_changes(
                invariant_scope,
                invariant_pins,
                &[(kind, id.clone(), Some(prepared))],
                &vis,
            )
            .await?
        };

        // Dry runs share the mutation lock with apply so `create_only` /
        // `if_match` see a stable view and report the same typed refusal as a
        // real write. The lock is released when this call returns; a preview
        // is never a reservation.
        let attempt = if req.operation_id.is_empty() {
            None
        } else {
            let principal_name = principal
                .as_ref()
                .map_or(UNAUTHENTICATED_PRINCIPAL, |p| p.name.as_ref());
            let digest_req = pb::PutEntityRequest {
                entity: Some(requested_entity),
                create_only: req.create_only,
                if_match: req.if_match.clone(),
                validate_only: false,
                force: req.force,
                operation_id: String::new(),
            };
            let pool = self
                .digest_pool(digest_req.entity.iter(), branch.as_deref())
                .await?;
            Some(operation_receipts::OperationAttempt::in_pool(
                &pool,
                principal_name,
                &req.operation_id,
                "PutEntity",
                branch.as_deref(),
                "trogonatlas.api.v1alpha1.PutEntityRequest",
                &digest_req,
            )?)
        };

        let guard = self.lock_mutations().await;
        self.require_targets_still_registered(
            principal.as_ref(),
            &WriteTargets::of(&id.namespace),
            WriteEffect::of(req.validate_only),
        )
        .await?;
        let settled = operation_receipts::settled(&*self.store, attempt.as_ref()).await;
        if settled.is_none() {
            self.refuse_unapproved(branch.as_deref(), [(kind, &id)])?;
        }
        let resumed = match (&protect_reason, EntityIdentity::of(kind, &id)) {
            (Some(_), Some(identity)) => self
                .protections_resumed_by(
                    attempt.as_ref(),
                    "PutEntity",
                    &req.operation_id,
                    &author.name,
                    &[&identity],
                )
                .await
                .into_values()
                .next(),
            _ => None,
        };
        if resumed.is_none() {
            self.refuse_protected([(kind, &id)]).await?;
        }
        if let Some(record) = settled {
            return self
                .put_replay(kind, &id, branch.as_deref(), &req.operation_id, &record)
                .await;
        }
        // An earlier attempt landed this content and then failed to protect
        // it. Writing again would only trip its own `create_only` or
        // `if_match`, so a retry finds that content still current and
        // resumes at the protection step.
        let landed = match (&protect_reason, &resumed) {
            (Some(_), None) => {
                self.put_landed_by(attempt.as_ref(), &req.operation_id, &author.name, kind, &id)
                    .await
            }
            _ => None,
        };

        if req.validate_only {
            self.validate_architecture_write(&entity, branch.as_deref(), &vis)
                .await?;
            self.validate_business_writes(
                &[OpMetaLike {
                    kind,
                    id: id.clone(),
                    is_put: true,
                    entity: Some(entity.clone()),
                }],
                branch.as_deref(),
                &vis,
            )
            .await?;
            let invariant_check = invariant_ticket.preview()?;
            let stored = match self.store.get(kind, &id, branch.as_deref()).await {
                Ok(stored) => Some(stored),
                Err(trogon_atlas_store::error::StoreError::NotFound) => None,
                Err(error) => return Err(store_err(error)),
            };
            if req.create_only {
                if let Some(current) = &stored {
                    return Err(crate::conv::already_exists_at(current.etag.clone()));
                }
            } else if !req.if_match.is_empty() {
                match &stored {
                    Some(current)
                        if put_if_match_holds(branch.as_deref(), &current.etag, &req.if_match) => {}
                    Some(current) => {
                        return Err(crate::conv::stale_precondition(
                            req.if_match.clone(),
                            current.etag.clone(),
                        ));
                    }
                    None => {
                        return Err(crate::conv::not_found_for_if_match(req.if_match.clone()));
                    }
                }
            }
            let previous = stored.as_ref().map(|s| &s.entity);
            let prepared =
                trogon_atlas_core::connection_persistence::prepare_entity(previous, &entity)
                    .map_err(|error| Status::invalid_argument(error.to_string()))?;
            if branch.is_none() {
                self.invalidate_snapshot().await;
            }
            let (before, truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            let after = world_after(&before, &[(kind, &id, Some(&prepared))]);
            drop(guard);
            let consequence_delta = self
                .consequence_delta(&before, &after, truncated, branch.as_deref(), &vis)
                .await;
            return Ok(Response::new(pb::PutEntityResponse {
                invariant_check,
                entity: Some(prepared),
                etag: String::new(),
                validation: scenario_issues,
                no_op: false,
                operation_receipt: None,
                coverage: Some(put_coverage),
                consequence_delta,
            }));
        }

        for admission in type_library.iter().chain(&schema_types) {
            self.type_libraries
                .confirm(&*self.store, admission, branch.as_deref())
                .await?;
        }

        let claim_key = match &attempt {
            None => None,
            Some(attempt) => {
                match operation_receipts::claim(
                    &*self.store,
                    attempt,
                    "PutEntity",
                    branch.as_deref(),
                )
                .await?
                {
                    operation_receipts::Claim::Proceed => Some(attempt.claim_key.clone()),
                    operation_receipts::Claim::Replay(record) => {
                        return self
                            .put_replay(kind, &id, branch.as_deref(), &req.operation_id, &record)
                            .await;
                    }
                }
            }
        };

        // An earlier attempt of this operation wrote the content and
        // protected the identity, then could not confirm the protection and
        // settled not-applied. Writing again would only trip its own
        // `create_only` or `if_match`, so finish by settling what landed.
        if let (Some(key), Some(changeset_id)) = (&claim_key, &resumed) {
            operation_receipts::settle_applied(&*self.store, key, changeset_id).await;
            let current = self
                .store
                .get(kind, &id, branch.as_deref())
                .await
                .map_err(store_err)?;
            return Ok(Response::new(pb::PutEntityResponse {
                no_op: false,
                etag: current.etag,
                entity: Some(current.entity),
                validation: scenario_issues,
                operation_receipt: Some(operation_receipts::fresh_receipt(
                    &req.operation_id,
                    changeset_id,
                )),
                invariant_check: None,
                coverage: Some(put_coverage),
                consequence_delta: None,
            }));
        }

        if landed.is_none() {
            if let Err(status) = self
                .validate_architecture_write(&entity, branch.as_deref(), &vis)
                .await
            {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        }
        if landed.is_none() {
            if let Err(status) = self
                .validate_business_writes(
                    &[OpMetaLike {
                        kind,
                        id: id.clone(),
                        is_put: true,
                        entity: Some(entity.clone()),
                    }],
                    branch.as_deref(),
                    &vis,
                )
                .await
            {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        }
        let invariant_check = match self.invariant_gate(invariant_scope, &invariant_ticket) {
            Ok(check) => check,
            Err(status) => {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };

        let mut changeset = PendingChangeset::mint("PutEntity", &author, branch.as_deref())
            .with_operation_id(claim_key.as_deref().map(|_| req.operation_id.as_str()))
            .with_operation_key(claim_key.as_deref());
        let create_only = req.create_only;
        let (landed_changeset_id, landed) = landed.unzip();
        let write_result = if let Some(current) = landed {
            Ok(trogon_atlas_store::store::Written {
                etag: current.etag,
                wrote: false,
                entity: current.entity,
            })
        } else if create_only {
            self.store
                .create(kind, &entity, changeset.write_ctx())
                .await
        } else if !req.if_match.is_empty() {
            self.store
                .update(
                    kind,
                    &entity,
                    &req.if_match,
                    req.force,
                    changeset.write_ctx(),
                )
                .await
        } else {
            self.store
                .put(kind, &entity, req.force, changeset.write_ctx())
                .await
        };
        let written = match write_result {
            Ok(w) => w,
            Err(e) => {
                let status = match &e {
                    trogon_atlas_store::error::StoreError::AlreadyExists if create_only => {
                        match self.store.get(kind, &id, branch.as_deref()).await {
                            Ok(current) => crate::conv::already_exists_at(current.etag),
                            Err(_) => store_err(e),
                        }
                    }
                    trogon_atlas_store::error::StoreError::NotFound
                        if !create_only && !req.if_match.is_empty() =>
                    {
                        crate::conv::not_found_for_if_match(req.if_match.clone())
                    }
                    trogon_atlas_store::error::StoreError::EtagMismatch { expected, found }
                        if !create_only && !req.if_match.is_empty() =>
                    {
                        // Match dry-run: name the live revision when present.
                        // An empty `found` must re-read; NotFound → the same
                        // NOT_FOUND shape as dry-run. Other get errors must
                        // not look like absence (they would settle an
                        // operation_id as rejected).
                        let re_read = if found.is_empty() {
                            match self.store.get(kind, &id, branch.as_deref()).await {
                                Ok(current) => Ok(current.etag),
                                Err(trogon_atlas_store::error::StoreError::NotFound) => {
                                    Ok(String::new())
                                }
                                Err(error) => Err(error),
                            }
                        } else {
                            Ok(found.clone())
                        };
                        match re_read {
                            Ok(actual) if actual.is_empty() => {
                                crate::conv::not_found_for_if_match(expected.clone())
                            }
                            Ok(actual) => crate::conv::stale_precondition(expected.clone(), actual),
                            Err(error) => store_err(error),
                        }
                    }
                    _ => store_err(e),
                };
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };
        // A skipped write changed nothing: no side effects, no mirror
        // commit. When it did write, every side effect sees the entity AS
        // STORED (system stamp included) so the git mirror stays
        // byte-faithful to the store.
        //
        // Branch writes (branch.is_some()) never reach here with side
        // effects: they never touch the search index, the git mirror, or
        // the baseline snapshot cache. A branch is a small, short-lived
        // server-side overlay (see docs/explanation/branching.md); none of
        // those baseline-only projections are meant to observe it in
        // Phase 1.
        let verb = if create_only { "create" } else { "update" };
        // A branch write gets a changeset too. It never reaches the change
        // feed, the search index, or the mirror, but "who changed what on
        // this branch" is exactly the question the changeset log answers,
        // and the record's `branch` field keeps it distinguishable.
        if written.wrote {
            changeset.record_put(kind, &id);
            changeset.validated_by(&put_coverage, &scenario_issues);
        }
        // The operation settles only once protection has landed too, so a
        // registry failure leaves the id free for a retry to finish the job.
        let protected = match (protect_reason, EntityIdentity::of(kind, &id)) {
            (Some(reason), Some(identity)) => self
                .protect_identity(identity, reason, id.version, &mut changeset)
                .await
                .map(|stored| stored.is_some()),
            _ => Ok(false),
        };
        let content_changeset_id = if written.wrote {
            Some(changeset.id.clone())
        } else {
            landed_changeset_id
        };
        let changed = written.wrote || matches!(protected, Ok(true));
        // A no-op write (e.g. `put` with content identical to what is
        // already stored, and no new protection) never gets recorded as a
        // changeset, so a receipt for it must not point at a changeset id
        // nothing ever persisted.
        let receipt_changeset_id = if changed {
            changeset.id.clone()
        } else {
            String::new()
        };
        if !changeset.ops.is_empty() {
            self.record_changeset(
                changeset,
                git_mirror::commit_message(kind, &id.namespace, &id.slug, id.version, verb),
            )
            .await;
        }

        if written.wrote && branch.is_none() {
            self.search_apply_put(&written.entity);
            self.invalidate_snapshot().await;

            self.mirror_apply(MirrorBatch {
                changes: vec![MirrorChange::Put(written.entity.clone())],
                author,
                message: git_mirror::commit_message(
                    kind,
                    &id.namespace,
                    &id.slug,
                    id.version,
                    verb,
                ),
            })
            .await;
        }

        if let Err(status) = protected {
            if let Some(key) = &claim_key {
                match &content_changeset_id {
                    Some(changeset_id) => {
                        operation_receipts::settle_unfinished_for_status(
                            &*self.store,
                            key,
                            &status,
                            changeset_id,
                        )
                        .await;
                    }
                    None => {
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                }
            }
            return Err(status);
        }
        if let Some(key) = &claim_key {
            operation_receipts::settle_applied(&*self.store, key, &receipt_changeset_id).await;
        }

        Ok(Response::new(pb::PutEntityResponse {
            invariant_check,
            no_op: !changed,
            etag: written.etag,
            entity: Some(written.entity),
            validation: scenario_issues,
            operation_receipt: claim_key.as_ref().map(|_| {
                operation_receipts::fresh_receipt(&req.operation_id, &receipt_changeset_id)
            }),
            coverage: Some(put_coverage),
            consequence_delta: None,
        }))
    }

    async fn delete_entity(
        &self,
        req: Request<pb::DeleteEntityRequest>,
    ) -> Result<Response<pb::DeleteEntityResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        let kind = kind_from_i32(req.kind, "kind")?;
        let id = require_id(req.id.as_ref(), "")?.clone();
        self.authorize_write_as(
            principal.as_ref(),
            branch.as_deref(),
            &WriteTargets::of(&id.namespace),
            WriteEffect::of(
                pb::delete_entity_request::Mode::try_from(req.mode)
                    == Ok(pb::delete_entity_request::Mode::DryRun),
            ),
        )
        .await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let mode = pb::delete_entity_request::Mode::try_from(req.mode)
            .unwrap_or(pb::delete_entity_request::Mode::FailIfReferenced);
        let mode = if matches!(mode, pb::delete_entity_request::Mode::Unspecified) {
            pb::delete_entity_request::Mode::FailIfReferenced
        } else {
            mode
        };
        operation_receipts::reject_operation_id_with_dry_run(
            &req.operation_id,
            matches!(mode, pb::delete_entity_request::Mode::DryRun),
        )?;

        let if_match = if req.if_match.is_empty() {
            None
        } else {
            Some(req.if_match.as_str())
        };

        let invariant_scope = InvariantScope::of(branch.as_deref());
        let invariant_ticket = self
            .ticket_for_changes(
                invariant_scope,
                self.invariant_pins(invariant_scope),
                &[(kind, id.clone(), None)],
                &vis,
            )
            .await?;

        let _guard = self.lock_mutations().await;
        // Drop any snapshot cached from before we acquired the mutation lock:
        // that snapshot may not reflect a mutation that landed elsewhere
        // (other process, or another tokio task that beat us into the
        // lock). FailIfReferenced is only safe if the referrer scan happens
        // against a post-lock view of the store. Branch deletes never
        // touch the baseline snapshot cache in the first place, so this is
        // a no-op for them.
        if branch.is_none() {
            self.invalidate_snapshot().await;
        }

        // Claimed before the existence check, not after: a successful
        // delete removes the very thing a retry would otherwise need to
        // confirm still exists, so checking existence first would turn
        // every replay of an already-applied delete into a spurious
        // NOT_FOUND instead of the receipt it is entitled to. Every
        // deterministic rejection below this point must settle the claim
        // it just consumed rather than leave it stuck Pending.
        let attempt = if req.operation_id.is_empty() {
            None
        } else {
            let principal_name = principal
                .as_ref()
                .map_or(UNAUTHENTICATED_PRINCIPAL, |p| p.name.as_ref());
            let digest_req = pb::DeleteEntityRequest {
                kind: req.kind,
                id: req.id.clone(),
                mode: req.mode,
                if_match: req.if_match.clone(),
                operation_id: String::new(),
            };
            Some(operation_receipts::OperationAttempt::new(
                principal_name,
                &req.operation_id,
                "DeleteEntity",
                branch.as_deref(),
                "trogonatlas.api.v1alpha1.DeleteEntityRequest",
                &digest_req,
            )?)
        };

        let claim_key = match &attempt {
            None => None,
            Some(attempt) => {
                match operation_receipts::claim(
                    &*self.store,
                    attempt,
                    "DeleteEntity",
                    branch.as_deref(),
                )
                .await?
                {
                    operation_receipts::Claim::Proceed => Some(attempt.claim_key.clone()),
                    operation_receipts::Claim::Replay(record) => {
                        if record.status == OperationStatus::Rejected {
                            return Err(operation_receipts::replay_rejected_status(&record));
                        }
                        // Applied: the write already landed, most likely
                        // removing the entity this call would otherwise
                        // scan referrers against, so there is nothing
                        // current to report; an empty list is the honest
                        // answer, not a stale one.
                        return Ok(Response::new(pb::DeleteEntityResponse {
                            invariant_check: None,
                            referrers_incomplete: true,
                            referrers: Vec::new(),
                            operation_receipt: Some(operation_receipts::replay_receipt(
                                &req.operation_id,
                                &record,
                            )),
                            validation: Vec::new(),
                        }));
                    }
                }
            }
        };

        // Confirm existence (and etag) up front so we can return NOT_FOUND
        // before considering referrers.
        let _stored = match self.store.get(kind, &id, branch.as_deref()).await {
            Ok(s) => s,
            Err(e) => {
                let status = store_err(e);
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };
        if let Some(exp) = if_match {
            if _stored.etag != exp {
                let status = crate::conv::stale_precondition(exp, _stored.etag.clone());
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        }
        // Protection can be lifted, so refusing on it is not a final answer
        // for this id: release the claim, as `PutEntity` and `BatchMutate`
        // refuse before they claim.
        if let Err(status) = self
            .validate_glossary_writes(
                &[OpMetaLike {
                    kind,
                    id: id.clone(),
                    is_put: false,
                    entity: None,
                }],
                branch.as_deref(),
                &vis,
                None,
            )
            .await
        {
            if let Some(key) = &claim_key {
                operation_receipts::settle_for_status(&*self.store, key, &status).await;
            }
            return Err(status);
        }
        let refusal = match self.refuse_unapproved(branch.as_deref(), [(kind, &id)]) {
            Ok(()) => self.refuse_protected([(kind, &id)]).await,
            refused => refused,
        };
        if let Err(status) = refusal {
            if let Some(key) = &claim_key {
                operation_receipts::settle_not_applied(&*self.store, key).await;
            }
            return Err(status);
        }

        if kind == pb::EntityKind::TypeLibrary
            && !matches!(mode, pb::delete_entity_request::Mode::DryRun)
        {
            let mut changes = crate::type_libraries::TypeLibraryChanges::default();
            changes.delete(kind, &id);
            if let Err(status) = self
                .type_libraries
                .verify(&*self.store, &changes, branch.as_deref())
                .await
            {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
            let removal = [OpMetaLike {
                kind,
                id: id.clone(),
                is_put: false,
                entity: None,
            }];
            if let Err(status) = self
                .reject_type_library_users(branch.as_deref(), &vis, &removal)
                .await
            {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        }

        let is_referenced = matches!(mode, pb::delete_entity_request::Mode::FailIfReferenced)
            && self
                .store
                .has_incoming_reference(kind, &id, branch.as_deref())
                .await
                .map_err(store_err)?;
        if is_referenced {
            let status = Status::failed_precondition(
                "entity is referenced; pass mode=FORCE or repair referrers first",
            );
            if let Some(key) = &claim_key {
                operation_receipts::settle_for_status(&*self.store, key, &status).await;
            }
            return Err(status);
        }
        let report = async {
            let mut report = self.delete_reporting_index(branch.as_deref(), &vis).await?;
            let references = report.take_referrers(kind, &id)?;
            Ok::<_, Status>((references, report.incomplete()))
        }
        .await;
        let (referrers, referrers_incomplete) = match report {
            Ok(report) => report,
            Err(status) => {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };

        match mode {
            pb::delete_entity_request::Mode::DryRun => {
                // operation_id and dry-run never coexist (rejected above),
                // so claim_key is always None here.
                let invariant_check = invariant_ticket.preview()?;
                let validation = self
                    .delete_strategic_findings(kind, &id, branch.as_deref(), &vis)
                    .await?;
                return Ok(Response::new(pb::DeleteEntityResponse {
                    invariant_check,
                    referrers_incomplete,
                    referrers,
                    operation_receipt: None,
                    validation,
                }));
            }
            pb::delete_entity_request::Mode::Unspecified => {
                let status = Status::invalid_argument(
                    "delete mode must not be Unspecified (server defaults to FAIL_IF_REFERENCED)",
                );
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
            pb::delete_entity_request::Mode::FailIfReferenced
            | pb::delete_entity_request::Mode::Force => {}
        }

        // From here, mode is FailIfReferenced-with-no-referrers or Force:
        // exactly one real write either way, settled the same way
        // regardless of which mode asked for it.
        let validation = match self
            .delete_strategic_findings(kind, &id, branch.as_deref(), &vis)
            .await
        {
            Ok(findings) => findings,
            Err(status) => {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };
        let invariant_check = match self.invariant_gate(invariant_scope, &invariant_ticket) {
            Ok(check) => check,
            Err(status) => {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };
        let mut changeset = PendingChangeset::mint("DeleteEntity", &author, branch.as_deref())
            .with_operation_id(claim_key.as_deref().map(|_| req.operation_id.as_str()))
            .with_operation_key(claim_key.as_deref());
        if let Err(e) = self
            .store
            .delete(kind, &id, if_match, changeset.write_ctx())
            .await
        {
            let status = store_err(e);
            if let Some(key) = &claim_key {
                operation_receipts::settle_for_status(&*self.store, key, &status).await;
            }
            return Err(status);
        }
        let receipt_changeset_id = changeset.id.clone();
        if let Some(key) = &claim_key {
            operation_receipts::settle_applied(&*self.store, key, &receipt_changeset_id).await;
        }
        changeset.record_delete(kind, &id);
        self.record_changeset(
            changeset,
            git_mirror::commit_message(kind, &id.namespace, &id.slug, id.version, "delete"),
        )
        .await;
        if branch.is_none() {
            self.search_apply_delete(kind, &id);
            self.invalidate_snapshot().await;
            self.mirror_apply(MirrorBatch {
                changes: vec![MirrorChange::Delete {
                    kind,
                    id: id.clone(),
                }],
                author,
                message: git_mirror::commit_message(
                    kind,
                    &id.namespace,
                    &id.slug,
                    id.version,
                    "delete",
                ),
            })
            .await;
        }
        Ok(Response::new(pb::DeleteEntityResponse {
            invariant_check,
            referrers_incomplete,
            referrers,
            operation_receipt: claim_key.as_ref().map(|_| {
                operation_receipts::fresh_receipt(&req.operation_id, &receipt_changeset_id)
            }),
            validation,
        }))
    }

    async fn batch_mutate(
        &self,
        req: Request<pb::BatchMutateRequest>,
    ) -> Result<Response<pb::BatchMutateResponse>, Status> {
        let source_execution = req
            .extensions()
            .get::<source_integration::SourceExecution>()
            .cloned();
        // `preview_source_run_attempt` and `apply_source_run_attempt` insert
        // `SourceBusinessBypass`. Shape and local-path checks still run below.
        // Target admission skips only declarations that already match storage.
        let source_business_bypass = source_execution.is_some()
            || req
                .extensions()
                .get::<source_integration::SourceBusinessBypass>()
                .is_some();
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();

        if req.ops.len() > MAX_BATCH_OPS {
            return Err(Status::invalid_argument(format!(
                "batch_mutate.ops length {} exceeds MAX_BATCH_OPS={MAX_BATCH_OPS}",
                req.ops.len(),
            )));
        }

        // Authorize before validating, so an unauthorized caller does not get
        // a free validation pass over the whole batch. Ops that carry no
        // usable id contribute no namespace here; the validation loop below
        // rejects them on their own terms.
        //
        // Any dry-run op makes the whole batch a dry run (`dry_run` below
        // folds the same flags), so the claim decision needs the same fold.
        let mut targets = WriteTargets::none();
        let mut any_dry_run = req.validate_only;
        for op in &req.ops {
            let id = match &op.op {
                Some(pb::batch_mutate_op::Op::Put(p)) => {
                    any_dry_run |= p.validate_only;
                    p.entity.as_ref().and_then(|e| entity_id(e).ok())
                }
                Some(pb::batch_mutate_op::Op::Delete(d)) => {
                    any_dry_run |= pb::delete_entity_request::Mode::try_from(d.mode)
                        == Ok(pb::delete_entity_request::Mode::DryRun);
                    d.id.as_ref()
                }
                None => None,
            };
            if let Some(id) = id {
                targets.insert(&id.namespace);
            }
        }
        self.authorize_write_as(
            principal.as_ref(),
            branch.as_deref(),
            &targets,
            WriteEffect::of(any_dry_run),
        )
        .await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let invariant_scope = InvariantScope::of(branch.as_deref());
        let invariant_pins = self.invariant_pins(invariant_scope);

        // Validate every op up front and translate to store-level mutations.
        // Build per-op metadata so we can map outcomes back to per-op responses.
        //
        // Scenario validation needs the full store as context; we defer it
        // until *after* `lock_mutations()` so an entity referenced by a
        // scenario cannot be deleted between the snapshot we validate
        // against and the lock that admits the apply. The first pass below
        // only does op-level checks (entity_kind, entity_id, slice kind);
        // slice entities are queued for post-lock scenario validation.
        let mut mutations: Vec<MutationOp> = Vec::with_capacity(req.ops.len());
        let mut metas: Vec<OpMetaLike> = Vec::with_capacity(req.ops.len());
        let mut dry_run = req.validate_only;
        let mut has_scenario_puts = false;
        let mut has_strategic_puts = false;
        let mut has_strategic_deletes = false;
        let mut protect_requests: Vec<(EntityIdentity, ProtectionReason, u64)> = Vec::new();

        for (i, op) in req.ops.iter().enumerate() {
            match &op.op {
                Some(pb::batch_mutate_op::Op::Put(p)) => {
                    operation_receipts::reject_nested_operation_id(&p.operation_id, i)?;
                    let mut entity = p.entity.clone().ok_or_else(|| {
                        Status::invalid_argument(format!("ops[{i}].put.entity is required"))
                    })?;
                    let kind = entity_kind(&entity)?;
                    let id = entity_id(&entity)?.clone();
                    if source_execution.is_some()
                        && crate::protection::take_request(&mut entity.clone()).is_some()
                    {
                        return Err(Status::invalid_argument(format!(
                            "ops[{i}]: a source run cannot carry a ProtectionAnnotation; an \
                             admin protects the entity with ProtectEntity after the run lands"
                        )));
                    }
                    if let Some(reason) = Self::honored_protection(
                        &mut entity,
                        principal.as_ref(),
                        branch.as_deref(),
                    )? {
                        if let Some(identity) = EntityIdentity::of(kind, &id) {
                            protect_requests.push((identity, reason, id.version));
                        }
                    }
                    validate_entity_content(&entity)?;
                    check_project_namespace_conflict(&entity)?;
                    check_context_slug(&entity)?;
                    if validation::runs_scenarios(kind) {
                        has_scenario_puts = true;
                    }
                    if is_strategic_kind(kind) {
                        has_strategic_puts = true;
                    }
                    if p.validate_only {
                        dry_run = true;
                    }
                    metas.push(OpMetaLike {
                        kind,
                        id: id.clone(),
                        is_put: true,
                        entity: Some(entity.clone()),
                    });
                    let mut_op = if p.create_only {
                        MutationOp::Create { kind, entity }
                    } else if !p.if_match.is_empty() {
                        MutationOp::Put {
                            kind,
                            entity,
                            if_match: Some(p.if_match.clone()),
                            force: p.force,
                        }
                    } else {
                        MutationOp::Put {
                            kind,
                            entity,
                            if_match: None,
                            force: p.force,
                        }
                    };
                    mutations.push(mut_op);
                }
                Some(pb::batch_mutate_op::Op::Delete(d)) => {
                    operation_receipts::reject_nested_operation_id(&d.operation_id, i)?;
                    let kind = kind_from_i32(d.kind, &format!("ops[{i}].delete.kind"))?;
                    let id = require_id(d.id.as_ref(), &format!("ops[{i}].delete"))?.clone();
                    let mode = pb::delete_entity_request::Mode::try_from(d.mode)
                        .unwrap_or(pb::delete_entity_request::Mode::FailIfReferenced);
                    if matches!(mode, pb::delete_entity_request::Mode::DryRun) {
                        dry_run = true;
                    }
                    if is_strategic_kind(kind) {
                        has_strategic_deletes = true;
                    }
                    metas.push(OpMetaLike {
                        kind,
                        id: id.clone(),
                        is_put: false,
                        entity: None,
                    });
                    let if_match = if d.if_match.is_empty() {
                        None
                    } else {
                        Some(d.if_match.clone())
                    };
                    mutations.push(MutationOp::Delete { kind, id, if_match });
                }
                None => {
                    return Err(Status::invalid_argument(format!("ops[{i}].op is required")));
                }
            }
        }
        // `dry_run` is only fully known once every op's own validate_only /
        // MODE_DRY_RUN flag has been folded in above, so the exclusion check
        // against operation_id has to wait until here.
        operation_receipts::reject_operation_id_with_dry_run(&req.operation_id, dry_run)?;

        let mut type_library_namespaces = std::collections::HashSet::new();
        let mut type_library_admissions = Vec::new();
        for (i, m) in metas.iter().enumerate() {
            let Some(entity) = m.entity.as_ref().filter(|_| m.is_put) else {
                continue;
            };
            if m.kind != pb::EntityKind::TypeLibrary {
                continue;
            }
            if !type_library_namespaces.insert(m.id.namespace.clone()) {
                return Err(Status::invalid_argument(format!(
                    "ops[{i}]: a batch may put at most one type library per namespace"
                )));
            }
            if let Some(admission) = self
                .type_libraries
                .admit(&*self.store, entity, branch.as_deref())
                .await?
            {
                type_library_admissions.push(admission);
            }
        }
        let pending_libraries: Vec<&pb::TypeLibrary> = metas
            .iter()
            .filter(|m| m.is_put)
            .filter_map(|m| match m.entity.as_ref()?.kind.as_ref()? {
                pb::entity::Kind::TypeLibrary(library) => Some(library),
                _ => None,
            })
            .collect();
        let library_changes = library_changes(&metas);
        let mut annotation_issues: Vec<Vec<pb::ValidationIssue>> =
            std::iter::repeat_with(Vec::new).take(metas.len()).collect();
        let mut annotation_types = self
            .type_libraries
            .annotation_lookup(&library_changes, branch.as_deref());
        for (m, issues) in metas.iter().zip(&mut annotation_issues) {
            let Some(entity) = m.entity.as_ref().filter(|_| m.is_put) else {
                continue;
            };
            if let Some(admission) = self
                .type_libraries
                .check_schema(&*self.store, entity, &pending_libraries, branch.as_deref())
                .await?
            {
                if !type_library_admissions.contains(&admission) {
                    type_library_admissions.push(admission);
                }
            }
            *issues = validation::unknown_annotation_type_issues(
                &pb::EntityRef {
                    kind: m.kind as i32,
                    id: Some(m.id.clone()),
                },
                &annotation_types.unknown(&*self.store, entity).await?,
            );
        }

        let invariant_changes: Vec<invariant_admission::Change> = metas
            .iter()
            .map(|m| (m.kind, m.id.clone(), m.entity.clone().filter(|_| m.is_put)))
            .collect();
        let invariant_ticket = self
            .ticket_for_changes(invariant_scope, invariant_pins, &invariant_changes, &vis)
            .await?;

        // Serialize against every other writer: dry-run applies and rolls
        // back, so nothing may interleave with it, and concurrent batches
        // must not interleave with each other.
        let attempt = if req.operation_id.is_empty() {
            None
        } else {
            let principal_name = principal
                .as_ref()
                .map_or(UNAUTHENTICATED_PRINCIPAL, |p| p.name.as_ref());
            let digest_req = pb::BatchMutateRequest {
                ops: req.ops.clone(),
                validate_only: false,
                operation_id: String::new(),
            };
            let pool = self
                .digest_pool(
                    digest_req.ops.iter().filter_map(|op| match &op.op {
                        Some(pb::batch_mutate_op::Op::Put(put)) => put.entity.as_ref(),
                        _ => None,
                    }),
                    branch.as_deref(),
                )
                .await?;
            Some(operation_receipts::OperationAttempt::in_pool(
                &pool,
                principal_name,
                &req.operation_id,
                "BatchMutate",
                branch.as_deref(),
                "trogonatlas.api.v1alpha1.BatchMutateRequest",
                &digest_req,
            )?)
        };

        let guard = self.lock_mutations().await;
        self.require_targets_still_registered(
            principal.as_ref(),
            &targets,
            WriteEffect::of(any_dry_run),
        )
        .await?;
        let settled = operation_receipts::settled(&*self.store, attempt.as_ref()).await;
        let resumed = self
            .protections_resumed_by(
                attempt.as_ref(),
                "BatchMutate",
                &req.operation_id,
                &author.name,
                &protect_requests
                    .iter()
                    .map(|(identity, _, _)| identity)
                    .collect::<Vec<_>>(),
            )
            .await;
        if settled.is_none() {
            self.refuse_unapproved(branch.as_deref(), metas.iter().map(|m| (m.kind, &m.id)))?;
        }
        self.refuse_protected(
            metas
                .iter()
                .filter(|m| {
                    EntityIdentity::of(m.kind, &m.id).is_none_or(|i| !resumed.contains_key(&i))
                })
                .map(|m| (m.kind, &m.id)),
        )
        .await?;
        if let Some(record) = settled {
            return Self::batch_replay(&req.operation_id, &record);
        }
        // See `put_entity`: a retry whose content already landed resumes at
        // the protection step instead of tripping its own preconditions.
        let landed = if protect_requests.is_empty() || dry_run {
            None
        } else {
            self.batch_landed_by(attempt.as_ref(), &req.operation_id, &author.name, &metas)
                .await
        };
        // Falling back to a full rewrite must not create again what the
        // first attempt created, nor change an identity this operation
        // already protected, so those ops face the protection again unless
        // rewriting them leaves the store as it is.
        if landed.is_none() && !protect_requests.is_empty() && !dry_run {
            self.creates_landed_as_puts(
                attempt.as_ref(),
                &req.operation_id,
                &author.name,
                &metas,
                &mut mutations,
            )
            .await;
        }
        if landed.is_none() && !resumed.is_empty() {
            let mut rewritten = Vec::new();
            for (m, op) in metas.iter().zip(&mutations) {
                if EntityIdentity::of(m.kind, &m.id).is_some_and(|i| resumed.contains_key(&i))
                    && !self.rewrite_leaves_unchanged(&m.id, op).await
                {
                    rewritten.push((m.kind, &m.id));
                }
            }
            self.refuse_protected(rewritten).await?;
        }
        let mut invariant_check = None;
        if dry_run {
            self.validate_architecture_writes(&metas, branch.as_deref(), &vis)
                .await?;
            self.validate_batch_business_writes(
                &metas,
                branch.as_deref(),
                &vis,
                source_business_bypass,
            )
            .await?;
            invariant_check = invariant_ticket.preview()?;
        }
        for admission in &type_library_admissions {
            self.type_libraries
                .confirm(&*self.store, admission, branch.as_deref())
                .await?;
        }
        if metas
            .iter()
            .any(|m| !m.is_put && m.kind == pb::EntityKind::TypeLibrary)
        {
            let mut changes = crate::type_libraries::TypeLibraryChanges::default();
            for m in &metas {
                match m.entity.as_ref().filter(|_| m.is_put) {
                    Some(entity) => changes.put(entity),
                    None => changes.delete(m.kind, &m.id),
                }
            }
            self.type_libraries
                .verify(&*self.store, &changes, branch.as_deref())
                .await?;
            self.reject_type_library_users(branch.as_deref(), &vis, &metas)
                .await?;
        }

        // Scenario validation runs against a post-lock snapshot so an
        // entity referenced by a scenario cannot be deleted between the
        // check and the apply. We invalidate first to drop any stale
        // pre-lock view from another process.
        //
        // The batch validates against the world it is about to create: its
        // own puts overlay the snapshot, so a slice may reference entities
        // created (or updated) alongside it in the same atomic request.
        // Appending after the snapshot lets batch versions win in the
        // per-key maps validation builds. The mutation lock is held, so
        // nothing can remove an overlaid entity between check and apply.
        //
        // Per-op issues (warnings/info) are retained for PutEntityResponse
        // on success; errors fail the batch with the first offending index.
        //
        // Strategic findings (contexts, domains, subdomains) are advisory
        // for every severity and judged against the same overlay with
        // replacement semantics, so the order of ops inside a batch never
        // matters. Each finding rides the op whose entity it is about, or
        // the op that caused it when that entity is not in the batch.
        let mut per_op_validation = annotation_issues;
        let has_strategic_ops = has_strategic_puts || has_strategic_deletes;
        let architecture_subjects = metas
            .iter()
            .filter(|m| m.is_put && architecture_admission::is_architecture_kind(m.kind))
            .count();
        let mut suites = validation::WriteSuites {
            architecture: validation::SuiteRun::over(architecture_subjects),
            ..Default::default()
        };
        if branch.is_none() && (has_strategic_ops || has_scenario_puts) {
            self.invalidate_snapshot().await;
        }
        if has_strategic_ops {
            let (base, truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            suites.snapshot_truncated |= truncated;
            suites.strategic = validation::SuiteRun::over(
                metas.iter().filter(|m| is_strategic_kind(m.kind)).count(),
            );
            let world_changes: Vec<(pb::EntityKind, &pb::Id, Option<&pb::Entity>)> = metas
                .iter()
                .map(|m| (m.kind, &m.id, m.entity.as_ref().filter(|_| m.is_put)))
                .collect();
            let world = world_after(&base, &world_changes);
            let strategic_ops: Vec<usize> = metas
                .iter()
                .enumerate()
                .filter(|(_, m)| m.is_put && is_strategic_kind(m.kind))
                .map(|(i, _)| i)
                .collect();
            let changes: Vec<validation::StrategicChange> = strategic_ops
                .iter()
                .map(|i| (metas[*i].kind, metas[*i].id.clone()))
                .collect();
            for (op_index, issues) in
                strategic_ops
                    .iter()
                    .zip(validation::strategic_issues_by_change(
                        &changes, &base, &world,
                    ))
            {
                per_op_validation[*op_index].extend(issues);
            }
            let delete_ops: Vec<usize> = metas
                .iter()
                .enumerate()
                .filter(|(_, m)| !m.is_put && is_strategic_kind(m.kind))
                .map(|(i, _)| i)
                .collect();
            if !delete_ops.is_empty() {
                let deletions: Vec<validation::StrategicChange> = delete_ops
                    .iter()
                    .map(|i| (metas[*i].kind, metas[*i].id.clone()))
                    .collect();
                let reported: Vec<pb::ValidationIssue> =
                    per_op_validation.iter().flatten().cloned().collect();
                let before = world_after(&base, &put_changes(&metas));
                for (op_index, issues) in
                    delete_ops
                        .iter()
                        .zip(validation::strategic_issues_for_deletes(
                            &deletions, &before, &world, &reported,
                        ))
                {
                    per_op_validation[*op_index].extend(issues);
                }
            }
        }
        if has_scenario_puts {
            let (pre_all_for_validation, truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            suites.snapshot_truncated |= truncated;
            suites.scenarios = validation::SuiteRun::over(
                metas
                    .iter()
                    .filter(|m| {
                        m.is_put && validation::runs_scenarios(m.kind) && m.entity.is_some()
                    })
                    .count(),
            );
            let mut validation_ctx: Vec<StoredEntity> = (*pre_all_for_validation).clone();
            validation_ctx.extend(metas.iter().filter(|m| m.is_put).filter_map(|m| {
                m.entity.as_ref().map(|entity| StoredEntity {
                    entity: entity.clone(),
                    etag: String::new(),
                })
            }));
            let scenario_index = validation::ScenarioIndex::new(&validation_ctx);
            let mut scenario_errors: Vec<pb::ValidationIssue> = Vec::new();
            let mut first_error_index: Option<usize> = None;
            for (i, m) in metas.iter().enumerate() {
                if !m.is_put || !validation::runs_scenarios(m.kind) {
                    continue;
                }
                let Some(entity) = m.entity.as_ref() else {
                    continue;
                };
                let issues = validation::validate_scenarios_indexed(
                    entity,
                    &scenario_index,
                    &Lens::Everything,
                );
                let (errors, non_errors): (Vec<_>, Vec<_>) = issues
                    .into_iter()
                    .partition(|iss| iss.severity == pb::validation_issue::Severity::Error as i32);
                if errors.is_empty() {
                    per_op_validation[i].extend(non_errors);
                } else {
                    if first_error_index.is_none() {
                        first_error_index = Some(i);
                    }
                    scenario_errors.extend(errors);
                }
            }
            if let Some(failed_op_index) = first_error_index {
                // A real batch admits architecture only after this gate.
                let mut reached = suites;
                if !dry_run && matches!(reached.architecture, validation::SuiteRun::Ran(_)) {
                    reached.architecture =
                        validation::SuiteRun::NotReached(validation::REASON_BLOCKED_BY_SCENARIOS);
                }
                return Ok(Response::new(pb::BatchMutateResponse {
                    invariant_check: None,
                    status: pb::batch_mutate_response::Status::Failed as i32,
                    results: Vec::new(),
                    failed_op_index: i32::try_from(failed_op_index).unwrap_or(i32::MAX),
                    failure: scenario_errors,
                    precondition_failure: None,
                    operation_receipt: None,
                    coverage: Some(validation::write_validation_coverage(
                        branch.as_deref(),
                        subject_count(metas.len()),
                        reached,
                    )),
                    consequence_delta: None,
                }));
            }
        }
        let batch_coverage = validation::write_validation_coverage(
            branch.as_deref(),
            subject_count(metas.len()),
            suites,
        );

        // Safety includes hidden referrers; response details remain visibility-scoped.
        let delete_modes: Vec<Option<pb::delete_entity_request::Mode>> = req
            .ops
            .iter()
            .map(|op| match &op.op {
                Some(pb::batch_mutate_op::Op::Delete(d)) => Some(
                    pb::delete_entity_request::Mode::try_from(d.mode)
                        .unwrap_or(pb::delete_entity_request::Mode::FailIfReferenced),
                ),
                _ => None,
            })
            .collect();
        let mut per_op_referrers: Vec<Vec<pb::Reference>> =
            std::iter::repeat_with(Vec::new).take(metas.len()).collect();
        let mut referrers_incomplete = false;
        if delete_modes.iter().any(Option::is_some) {
            let guarded_targets: Vec<pb::EntityKey> = delete_modes
                .iter()
                .zip(&metas)
                .filter(|(mode, _)| {
                    matches!(
                        mode,
                        Some(
                            pb::delete_entity_request::Mode::FailIfReferenced
                                | pb::delete_entity_request::Mode::Unspecified
                        )
                    )
                })
                .map(|(_, meta)| pb::EntityKey::new(meta.kind, &meta.id))
                .collect();
            let referenced = if guarded_targets.is_empty() {
                std::collections::HashSet::new()
            } else {
                let overlay: Vec<_> = metas
                    .iter()
                    .map(|meta| {
                        (
                            pb::EntityKey::new(meta.kind, &meta.id),
                            meta.entity.clone().filter(|_| meta.is_put),
                        )
                    })
                    .collect();
                self.store
                    .referenced_targets_with_overlay(&guarded_targets, branch.as_deref(), &overlay)
                    .await
                    .map_err(store_err)?
            };
            for (i, meta) in metas.iter().enumerate() {
                if matches!(
                    delete_modes[i],
                    Some(
                        pb::delete_entity_request::Mode::FailIfReferenced
                            | pb::delete_entity_request::Mode::Unspecified
                    )
                ) && referenced.contains(&pb::EntityKey::new(meta.kind, &meta.id))
                {
                    return Ok(Response::new(Self::batch_referenced_response(&metas, i)));
                }
            }
            let mut report = self.delete_reporting_index(branch.as_deref(), &vis).await?;
            referrers_incomplete = report.incomplete();
            for (i, mode) in delete_modes.iter().enumerate() {
                if mode.is_some() {
                    let meta = &metas[i];
                    per_op_referrers[i] = report.take_referrers(meta.kind, &meta.id)?;
                }
            }
        }

        if dry_run {
            let dry_run_keys: Vec<String> = mutations
                .iter()
                .map(|op| match op {
                    MutationOp::Create { kind, entity } | MutationOp::Put { kind, entity, .. } => {
                        let id = trogon_atlas_store::refs::entity_id(entity).map_or_else(
                            || "<unknown>".into(),
                            |i| format!("{}/{}", i.namespace, i.slug),
                        );
                        format!("{kind:?}:{id}")
                    }
                    MutationOp::Delete { kind, id, .. } => {
                        format!("{kind:?}:{}/{}", id.namespace, id.slug)
                    }
                })
                .collect();
            tracing::debug!(keys = ?dry_run_keys, "dry-run batch_mutate: validating against in-memory overlay");
            // Validate against an in-memory overlay seeded from the current
            // snapshot. The real store is never touched, so concurrent readers
            // can never observe intermediate dry-run state.
            //
            // We take the snapshot under the mutation lock so the overlay
            // starts from a consistent post-lock view.
            if branch.is_none() {
                self.invalidate_snapshot().await;
            }
            let (snapshot, snapshot_truncated) = self
                .snapshot_with_truncation(branch.as_deref(), &vis)
                .await?;
            let mut exact: HashMap<_, _> = snapshot
                .iter()
                .filter_map(|stored| {
                    Some((
                        pb::EntityKey::new(
                            entity_kind(&stored.entity).ok()?,
                            entity_id(&stored.entity).ok()?,
                        ),
                        stored.clone(),
                    ))
                })
                .collect();
            for meta in &metas {
                let key = pb::EntityKey::new(meta.kind, &meta.id);
                match self.store.get(meta.kind, &meta.id, branch.as_deref()).await {
                    Ok(stored) => {
                        exact.insert(key, stored);
                    }
                    Err(trogon_atlas_store::error::StoreError::NotFound) => {
                        exact.remove(&key);
                    }
                    Err(error) => return Err(store_err(error)),
                }
            }
            let pre_all_arc: Vec<_> = exact.into_values().collect();
            // The overlay's etags are not the live store's, so if_match
            // guards must be checked against the snapshot's etags here and
            // stripped before the overlay apply.
            let live_etags: std::collections::HashMap<(i32, pb::IdKey), String> = pre_all_arc
                .iter()
                .filter_map(|se| {
                    let k = trogon_atlas_store::refs::entity_kind(&se.entity)?;
                    let id = trogon_atlas_store::refs::entity_id(&se.entity)?;
                    Some(((k as i32, pb::IdKey::new(id)), se.etag.clone()))
                })
                .collect();
            let mut overlay_mutations: Vec<MutationOp> = Vec::with_capacity(mutations.len());
            for (i, op) in mutations.iter().enumerate() {
                let (kind, id, if_match) = match op {
                    MutationOp::Put {
                        kind,
                        entity,
                        if_match: Some(exp),
                        ..
                    } => {
                        if let Some(id) = trogon_atlas_store::refs::entity_id(entity) {
                            (*kind, id.clone(), exp.clone())
                        } else {
                            overlay_mutations.push(op.clone());
                            continue;
                        }
                    }
                    MutationOp::Delete {
                        kind,
                        id,
                        if_match: Some(exp),
                    } => (*kind, id.clone(), exp.clone()),
                    other => {
                        overlay_mutations.push(other.clone());
                        continue;
                    }
                };
                let found = live_etags.get(&(kind as i32, pb::IdKey::new(&id)));
                match found {
                    Some(etag) if *etag == if_match => {}
                    Some(etag) => {
                        let err = trogon_atlas_store::error::StoreError::BatchFailed {
                            index: i,
                            source: Box::new(trogon_atlas_store::error::StoreError::EtagMismatch {
                                expected: if_match,
                                found: etag.clone(),
                            }),
                        };
                        return Ok(Response::new(
                            self.batch_failure(
                                &metas,
                                &mutations,
                                err,
                                branch.as_deref(),
                                &batch_coverage,
                            )
                            .await?,
                        ));
                    }
                    None => {
                        let err = trogon_atlas_store::error::StoreError::BatchFailed {
                            index: i,
                            source: Box::new(trogon_atlas_store::error::StoreError::NotFound),
                        };
                        return Ok(Response::new(
                            self.batch_failure(
                                &metas,
                                &mutations,
                                err,
                                branch.as_deref(),
                                &batch_coverage,
                            )
                            .await?,
                        ));
                    }
                }
                overlay_mutations.push(match op {
                    MutationOp::Put { kind, entity, .. } => MutationOp::Put {
                        kind: *kind,
                        entity: entity.clone(),
                        if_match: None,
                        force: false,
                    },
                    MutationOp::Delete { kind, id, .. } => MutationOp::Delete {
                        kind: *kind,
                        id: id.clone(),
                        if_match: None,
                    },
                    MutationOp::Create { kind, entity } => MutationOp::Create {
                        kind: *kind,
                        entity: entity.clone(),
                    },
                });
            }
            match dry_run::apply(&pre_all_arc, &overlay_mutations) {
                Ok(outcomes) => {
                    let results = build_op_results(
                        &metas,
                        &outcomes,
                        /*validated=*/ true,
                        &per_op_validation,
                        &per_op_referrers,
                        referrers_incomplete,
                    );
                    let after = world_with_outcomes(
                        &pre_all_arc,
                        metas.iter().map(|meta| (meta.kind, &meta.id)),
                        &outcomes,
                    );
                    drop(guard);
                    let consequence_delta = self
                        .consequence_delta(
                            &pre_all_arc,
                            &after,
                            snapshot_truncated,
                            branch.as_deref(),
                            &vis,
                        )
                        .await;
                    Ok(Response::new(pb::BatchMutateResponse {
                        invariant_check,
                        status: pb::batch_mutate_response::Status::Validated as i32,
                        results,
                        failed_op_index: 0,
                        failure: Vec::new(),
                        precondition_failure: None,
                        operation_receipt: None,
                        coverage: Some(batch_coverage.clone()),
                        consequence_delta,
                    }))
                }
                Err(err) => Ok(Response::new(
                    self.batch_failure(&metas, &mutations, err, branch.as_deref(), &batch_coverage)
                        .await?,
                )),
            }
        } else {
            let claim_key = match &attempt {
                None => None,
                Some(attempt) => {
                    match operation_receipts::claim(
                        &*self.store,
                        attempt,
                        "BatchMutate",
                        branch.as_deref(),
                    )
                    .await?
                    {
                        operation_receipts::Claim::Proceed => Some(attempt.claim_key.clone()),
                        operation_receipts::Claim::Replay(record) => {
                            return Self::batch_replay(&req.operation_id, &record);
                        }
                    }
                }
            };

            if landed.is_none() {
                if let Err(status) = self
                    .validate_architecture_writes(&metas, branch.as_deref(), &vis)
                    .await
                {
                    if let Some(key) = &claim_key {
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                    return Err(status);
                }
            }
            if landed.is_none() {
                if let Err(status) = self
                    .validate_batch_business_writes(
                        &metas,
                        branch.as_deref(),
                        &vis,
                        source_business_bypass,
                    )
                    .await
                {
                    if let Some(key) = &claim_key {
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                    return Err(status);
                }
            }
            let invariant_check = match self.invariant_gate(invariant_scope, &invariant_ticket) {
                Ok(check) => check,
                Err(status) => {
                    if let Some(key) = &claim_key {
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                    return Err(status);
                }
            };

            if let Some(execution) = source_execution {
                let outcome = self
                    .store
                    .source_publish(&execution.publication)
                    .await
                    .map_err(store_err)?;
                let applied = matches!(
                    outcome,
                    trogon_atlas_store::source::SourcePublicationOutcome::Committed(_)
                );
                *execution
                    .outcome
                    .lock()
                    .map_err(|_| Status::internal("source outcome lock unavailable"))? =
                    Some(outcome);
                if applied {
                    self.invalidate_snapshot().await;
                    self.note_write(branch.as_deref(), true);
                    self.search_ready.store(false, Ordering::Release);
                }
                return Ok(Response::new(pb::BatchMutateResponse {
                    status: if applied {
                        pb::batch_mutate_response::Status::Applied as i32
                    } else {
                        pb::batch_mutate_response::Status::Failed as i32
                    },
                    ..Default::default()
                }));
            }

            let mut changeset = PendingChangeset::mint("BatchMutate", &author, branch.as_deref())
                .with_operation_id(claim_key.as_deref().map(|_| req.operation_id.as_str()))
                .with_operation_key(claim_key.as_deref())
                .deferring_settlement(!protect_requests.is_empty());
            let (landed_changeset_id, landed_outcomes) = landed.unzip();
            let resuming = landed_changeset_id.is_some();
            let applied = match landed_outcomes {
                Some(outcomes) => Ok(outcomes),
                None => {
                    self.store
                        .batch_apply(&mutations, changeset.write_ctx())
                        .await
                }
            };
            match applied {
                Ok(outcomes) => {
                    let results = build_op_results(
                        &metas,
                        &outcomes,
                        /*validated=*/ false,
                        &per_op_validation,
                        &per_op_referrers,
                        referrers_incomplete,
                    );
                    let content_changeset_id = landed_changeset_id.or_else(|| {
                        changeset.record_batch(&metas, &outcomes);
                        changeset.validated_by(&batch_coverage, per_op_validation.iter().flatten());
                        (!changeset.ops.is_empty()).then(|| changeset.id.clone())
                    });
                    let mut protected = Ok(());
                    for (identity, reason, version) in protect_requests {
                        if let Err(status) = self
                            .protect_identity(identity, reason, version, &mut changeset)
                            .await
                        {
                            protected = Err(status);
                            break;
                        }
                    }
                    // A resumed retry that only finds its protections already
                    // landed records nothing, so its receipt names the
                    // changeset that landed the content instead.
                    let receipt_changeset_id = match &content_changeset_id {
                        Some(landed) if resuming && changeset.ops.is_empty() => landed.clone(),
                        _ => changeset.id.clone(),
                    };
                    // A batch whose content was all unchanged may still have
                    // set some marks before one failed. The claim must name
                    // the changeset that set them, which a retry needs when
                    // that changeset's append was lost.
                    let unfinished_changeset_id = content_changeset_id
                        .clone()
                        .or_else(|| (!changeset.ops.is_empty()).then(|| changeset.id.clone()));
                    self.record_changeset(
                        changeset,
                        git_mirror::batch_commit_message(outcomes.len()),
                    )
                    .await;
                    // Branch batches skip every baseline side effect (git
                    // mirror, search index, snapshot-cache invalidation):
                    // they never touched the baseline store or its cache in
                    // the first place (see the "Branch overlays" note on
                    // `put_entity`/`delete_entity`).
                    if branch.is_none() {
                        if !resuming {
                            self.apply_batch_side_effects(&metas, &outcomes, author)
                                .await;
                        }
                        self.invalidate_snapshot().await;
                    }
                    // Settled only after every requested protection landed,
                    // so a registry failure leaves the id free for a retry.
                    if let Some(key) = &claim_key {
                        match &protected {
                            Ok(()) => {
                                operation_receipts::settle_applied(
                                    &*self.store,
                                    key,
                                    &receipt_changeset_id,
                                )
                                .await;
                            }
                            Err(status) => match &unfinished_changeset_id {
                                Some(changeset_id) => {
                                    operation_receipts::settle_unfinished_for_status(
                                        &*self.store,
                                        key,
                                        status,
                                        changeset_id,
                                    )
                                    .await;
                                }
                                None => {
                                    operation_receipts::settle_for_status(
                                        &*self.store,
                                        key,
                                        status,
                                    )
                                    .await;
                                }
                            },
                        }
                    }
                    protected?;
                    Ok(Response::new(pb::BatchMutateResponse {
                        invariant_check,
                        status: pb::batch_mutate_response::Status::Applied as i32,
                        results,
                        failed_op_index: 0,
                        failure: Vec::new(),
                        precondition_failure: None,
                        operation_receipt: claim_key.as_ref().map(|_| {
                            operation_receipts::fresh_receipt(
                                &req.operation_id,
                                &receipt_changeset_id,
                            )
                        }),
                        coverage: Some(batch_coverage),
                        consequence_delta: None,
                    }))
                }
                // A partial apply leaves the claim deliberately unsettled:
                // `nats_journal`'s crash-recovery pass re-settles it (via the
                // `operation_key` on this changeset's `WriteContext`) once it
                // resolves what actually landed, which this handler cannot
                // know yet.
                Err(err) if err.is_partial_apply() => {
                    self.note_entity_write(branch.as_deref(), true).await;
                    Err(store_err(err))
                }
                Err(err) => {
                    let resp = self
                        .batch_failure(&metas, &mutations, err, branch.as_deref(), &batch_coverage)
                        .await?;
                    if let Some(key) = &claim_key {
                        let status = Self::batch_failure_status(&resp);
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                    Ok(Response::new(resp))
                }
            }
        }
    }

    /// Poll the change feed starting after `since_token`.
    ///
    /// When `since_token` references a sequence beyond the store's current
    /// maximum (e.g. a token from a future write), the store will find no
    /// records at or after that position and return an empty page. For an
    /// unrestricted caller, or one that supplied that same future sequence
    /// itself as a plain `since_token`, the token comes back unchanged. This
    /// is intentional and not an error: clients that poll ahead of the write
    /// frontier simply receive empty pages until new writes arrive.
    ///
    /// When `scopes` is non-empty, only change events whose entity belongs to
    /// the transitive closure of at least one of the requested scopes are
    /// returned. The closure is the same set computed by `ExtractSubgraph`:
    /// the scope root entity plus everything it transitively references.
    ///
    /// Both branches share one rule for what `next_token` may say. A bound
    /// caller's bounded lookahead (up to `LIST_CHANGES_MAX_LOOKAHEAD` further
    /// store pages) keeps a poll making progress even when an entire page is
    /// records the caller cannot see or that filtering drops, so it never
    /// stalls echoing the same `since_token` forever. But a raw sequence
    /// number is only ever handed back when it is something the caller
    /// already knows: a visible or matched record's own seq that this
    /// response just disclosed, or the exact plain `since_token` the caller
    /// supplied, unchanged. Whenever the lookahead had to advance past
    /// records the caller cannot see or that are outside its requested
    /// scopes to make progress, the token is sealed instead (see
    /// `change_cursor`), so its bytes never tell a bound caller how far other
    /// tenants, or data outside its scopes, have been written. An
    /// unrestricted caller has no tenancy boundary to protect and always
    /// gets a plain sequence. A sealed token that fails to open -- tampered,
    /// minted for a different principal, or sealed under a key this process
    /// does not hold -- is refused with the classified `CURSOR_REJECTED`
    /// error rather than silently restarting the poll from 0 or from the
    /// live tip.
    async fn list_changes(
        &self,
        req: Request<pb::ListChangesRequest>,
    ) -> Result<Response<pb::ListChangesResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let req = req.into_inner();
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_CHANGE_FEED_PAGE,
        );
        let since = if req.since_token.is_empty() {
            self.store.current_change_seq().await.map_err(store_err)?
        } else {
            self.resolve_change_cursor(&vis, &req.since_token, "since_token")?
        };
        // An empty token asks where the feed is now. Reading on from there
        // would return a write that landed in between, which a caller that
        // expects only a cursor would lose.
        let lookahead = if req.since_token.is_empty() {
            0
        } else {
            LIST_CHANGES_MAX_LOOKAHEAD
        };

        if req.scopes.is_empty() {
            // The scoped branch below inherits the owner filter through the
            // snapshot its closure is computed from. This one reads the
            // change log directly, so it has to apply the filter itself.
            //
            // Mirrors the scoped branch's own bounded lookahead: a page that
            // is entirely invisible to this caller must not stall the
            // cursor, so the handler keeps reading further pages (bounded by
            // `LIST_CHANGES_MAX_LOOKAHEAD`) until something visible turns up
            // or the budget runs out.
            let lens = self.lens(&vis).await?;
            let mut cursor = since;
            let mut events: Vec<pb::ChangeEvent> = Vec::new();
            let mut next = since;

            for _ in 0..lookahead {
                let records = self
                    .store
                    .read_changes(cursor, page_size)
                    .await
                    .map_err(store_err)?;
                if records.is_empty() {
                    break;
                }
                next = records.last().map_or(cursor, |r| r.seq);
                for record in records {
                    if change_record_visible(&record, &lens) {
                        next = record.seq;
                        events.push(change_record_to_event(record));
                        if events.len() >= page_size {
                            break;
                        }
                    }
                }
                if events.len() >= page_size || !events.is_empty() {
                    break;
                }
                cursor = next;
            }

            // A raw seq is safe to hand back only when the response already
            // disclosed it, the caller already supplied it, or there is no
            // tenancy boundary to protect; see `list_changes_next_token`.
            let next_token = self.list_changes_next_token(
                &vis,
                &req.since_token,
                since,
                next,
                !events.is_empty(),
            );

            return Ok(Response::new(pb::ListChangesResponse {
                events,
                next_token,
            }));
        }

        // Resolve each scope to its transitive entity closure (same computation
        // as ExtractSubgraph). Done once per RPC call; per-poll staleness is
        // acceptable for long-polling consumers.
        let all = self.snapshot(&vis).await?;
        let closure_keys = resolve_scope_closure(&req.scopes, &all, &self.metrics)?;

        // Fetch up to LIST_CHANGES_MAX_LOOKAHEAD store pages to reduce the
        // probability of returning an empty page when all records in a batch
        // are filtered out. The cursor always advances by the last store-read
        // sequence so the caller never stalls. Mirrors the unscoped branch
        // above: `next` tracks the last *matched* record's own seq whenever a
        // scan turns one up, so a response never advances the cursor past a
        // record it did not actually disclose.
        let mut cursor = since;
        let mut matched: Vec<pb::ChangeEvent> = Vec::new();
        let mut next = since;

        for _ in 0..lookahead {
            let records = self
                .store
                .read_changes(cursor, page_size)
                .await
                .map_err(store_err)?;

            if records.is_empty() {
                break;
            }

            next = records.last().map_or(cursor, |c| c.seq);

            for record in records {
                if record_in_scope_closure(&record, &closure_keys) {
                    next = record.seq;
                    matched.push(change_record_to_event(record));
                    if matched.len() >= page_size {
                        break;
                    }
                }
            }

            if matched.len() >= page_size || !matched.is_empty() {
                break;
            }

            cursor = next;
        }

        let next_token =
            self.list_changes_next_token(&vis, &req.since_token, since, next, !matched.is_empty());

        Ok(Response::new(pb::ListChangesResponse {
            events: matched,
            next_token,
        }))
    }

    type StreamChangesStream =
        Pin<Box<dyn Stream<Item = Result<pb::ChangeEvent, Status>> + Send + 'static>>;

    /// Page the durable changeset log, newest first.
    ///
    /// `page_token` is the id of the oldest changeset already seen; the next
    /// page starts strictly before it. Because changeset ids are UUIDv7 their
    /// lexicographic order is their chronological order, so the cursor needs
    /// no separate timestamp.
    ///
    /// An empty `next_page_token` means the caller reached the end of the log.
    /// Unlike the change feed this log does not expire, so a consumer can walk
    /// it back to the first write the server ever attributed.
    async fn list_changesets(
        &self,
        req: Request<pb::ListChangesetsRequest>,
    ) -> Result<Response<pb::ListChangesetsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        let limit = clamp_page_size(
            req.page_size,
            CHANGESETS_DEFAULT_PAGE_SIZE,
            CHANGESETS_MAX_PAGE_SIZE,
        );
        let scope = if req.branch.is_empty() {
            ChangesetScope::All
        } else {
            ChangesetScope::Branch(req.branch.as_str())
        };
        let namespace = (!req.namespace.is_empty()).then_some(req.namespace.as_str());

        if vis.is_unrestricted() {
            let before = (!req.page_token.is_empty()).then_some(req.page_token.as_str());
            let records = self
                .store
                .list_changesets(ChangesetPage {
                    before,
                    limit,
                    scope,
                    namespace,
                })
                .await
                .map_err(store_err)?;
            // A short page is the end of the log: the store only returns fewer
            // than `limit` when it exhausted the keyspace.
            let next_page_token = if records.len() < limit {
                String::new()
            } else {
                records.last().map(|r| r.id.clone()).unwrap_or_default()
            };
            return Ok(Response::new(pb::ListChangesetsResponse {
                changesets: records.into_iter().map(changeset_to_proto).collect(),
                next_page_token,
            }));
        }

        // A bound caller sees only changesets attributed to an owner it is
        // delegated for (`Self::changeset_visible`); every other changeset
        // stays as unpartitioned as the whole RPC used to be. Mirrors
        // `list_changes`'s own bounded lookahead: a store page that turns out
        // entirely invisible to this caller must not stall the cursor or
        // prematurely report "end of log", so this keeps reading further
        // pages (bounded by `LIST_CHANGESETS_MAX_LOOKAHEAD`) until something
        // visible turns up or the store itself runs out.
        let mut cursor = (!req.page_token.is_empty()).then(|| req.page_token.clone());
        let mut matched = Vec::new();
        let mut next_page_token = String::new();

        for _ in 0..LIST_CHANGESETS_MAX_LOOKAHEAD {
            let records = self
                .store
                .list_changesets(ChangesetPage {
                    before: cursor.as_deref(),
                    limit,
                    scope,
                    namespace,
                })
                .await
                .map_err(store_err)?;

            if records.is_empty() {
                next_page_token = String::new();
                break;
            }

            let store_exhausted = records.len() < limit;
            cursor = records.last().map(|r| r.id.clone());
            next_page_token = if store_exhausted {
                String::new()
            } else {
                cursor.clone().unwrap_or_default()
            };

            for record in records {
                if Self::changeset_visible(principal.as_ref(), &record) {
                    matched.push(changeset_to_proto(record));
                    if matched.len() >= limit {
                        break;
                    }
                }
            }

            if matched.len() >= limit || !matched.is_empty() || store_exhausted {
                break;
            }
        }

        Ok(Response::new(pb::ListChangesetsResponse {
            changesets: matched,
            next_page_token,
        }))
    }

    async fn get_changeset(
        &self,
        req: Request<pb::GetChangesetRequest>,
    ) -> Result<Response<pb::GetChangesetResponse>, Status> {
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        if req.id.is_empty() {
            return Err(Status::invalid_argument("id is required"));
        }
        let record = self.store.get_changeset(&req.id).await.map_err(store_err)?;
        // NOT_FOUND, not PERMISSION_DENIED: a changeset id a bound caller
        // cannot see must not be distinguishable from one that never
        // existed, the same doctrine `require_visible` applies to entities.
        if !Self::changeset_visible(principal.as_ref(), &record) {
            return Err(Status::not_found("entity not found"));
        }
        Ok(Response::new(pb::GetChangesetResponse {
            changeset: Some(changeset_to_proto(record)),
        }))
    }

    /// Page one entity's edit log, newest first: `git log -- <path>`.
    ///
    /// Paged exactly like `ListChangesets` -- `page_token` is the changeset
    /// id of the oldest revision already seen, and an empty
    /// `next_page_token` means the log is exhausted.
    ///
    /// The branch header selects *which* log. A branch keeps its own
    /// revisions, so under `x-trogon-atlas-branch` this answers "what has this
    /// branch done to the entity", not "how did the entity get here"; the
    /// baseline history behind the fork point is one call away without the
    /// header. Writes that carried no changeset (`trogon-atlas-server import-git`,
    /// direct `Store` use) recorded no revision and so are absent from both.
    async fn get_entity_history(
        &self,
        req: Request<pb::GetEntityHistoryRequest>,
    ) -> Result<Response<pb::GetEntityHistoryResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let entity_ref = req
            .r#ref
            .as_ref()
            .ok_or_else(|| Status::invalid_argument("ref is required"))?;
        let kind = kind_from_i32(entity_ref.kind, "ref.kind")?;
        let id = require_id(entity_ref.id.as_ref(), "ref")?.clone();
        // One entity's log, so the entity's own namespace settles it.
        self.require_visible(&vis, &id.namespace).await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let limit = clamp_page_size(
            req.page_size,
            CHANGESETS_DEFAULT_PAGE_SIZE,
            CHANGESETS_MAX_PAGE_SIZE,
        );
        let before = (!req.page_token.is_empty()).then_some(req.page_token.as_str());
        let records = self
            .store
            .list_entity_revisions(
                kind,
                &id,
                RevisionPage {
                    before,
                    limit,
                    branch: branch.as_deref(),
                },
            )
            .await
            .map_err(store_err)?;
        let next_page_token = if records.len() < limit {
            String::new()
        } else {
            records
                .last()
                .map(|r| r.changeset_id.clone())
                .unwrap_or_default()
        };
        Ok(Response::new(pb::GetEntityHistoryResponse {
            revisions: records.into_iter().map(entity_revision_to_proto).collect(),
            next_page_token,
        }))
    }

    /// Usage timeline over the ref graph. See the `reference_history` module.
    async fn get_reference_history(
        &self,
        req: Request<pb::GetReferenceHistoryRequest>,
    ) -> Result<Response<pb::GetReferenceHistoryResponse>, Status> {
        reference_history::get_reference_history(self, req).await
    }

    /// Undo a changeset by writing its inverse.
    ///
    /// Not a rollback: nothing is erased. The inverse lands as an ordinary
    /// batch through the ordinary write path, so it validates, records
    /// change events, and is itself a changeset that can in turn be
    /// reverted. Both the original and its undo stay in the log.
    ///
    /// Refuses rather than guesses, in two cases:
    ///
    /// - **No revision row.** A write that carried no changeset id recorded
    ///   no pre-image, and the entities bucket keeps one revision, so the
    ///   pre-image is genuinely gone. Inventing one would silently write
    ///   fabricated content.
    /// - **The entity moved on.** Reverting means restoring the pre-image,
    ///   which discards everything written after it. This RPC works at
    ///   whole-entity granularity, so *any* later edit to the same entity
    ///   overlaps -- the same condition git reports as a revert conflict.
    ///   Revert the newer changesets first.
    ///
    /// The branch header chooses where the inverse lands, which is not
    /// necessarily where the original did: reverting a baseline changeset
    /// under a branch stages the undo for review and merge, exactly as any
    /// other branch write. The pre-images always come from the original
    /// changeset's own log.
    async fn revert_changeset(
        &self,
        req: Request<pb::RevertChangesetRequest>,
    ) -> Result<Response<pb::RevertChangesetResponse>, Status> {
        // A changeset has no owner, so a revert cannot be bounded to one.
        let vis = Self::visibility_of(&req);
        Self::refuse_unpartitioned(&vis, "reverting a changeset")?;
        let author = Self::author_from_metadata(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        if req.id.is_empty() {
            return Err(Status::invalid_argument("id is required"));
        }
        operation_receipts::reject_operation_id_with_dry_run(&req.operation_id, req.dry_run)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let invariant_scope = InvariantScope::of(branch.as_deref());
        let invariant_pins = self.invariant_pins(invariant_scope);
        let record = self.store.get_changeset(&req.id).await.map_err(store_err)?;
        let origin = record.branch.clone();

        // Newest op first: a changeset's ops landed in order, so its inverse
        // unwinds in reverse. Deduplicated because two ops on one key share
        // a single folded revision, and applying its inverse twice would
        // restore the same pre-image twice.
        let mut seen: std::collections::HashSet<pb::EntityKey> = std::collections::HashSet::new();
        let mut inverse: Vec<(pb::EntityKind, pb::Id, Option<pb::Entity>)> = Vec::new();
        if record.ops.iter().any(|op| !op.kind.is_content()) {
            return Err(Status::failed_precondition(format!(
                "changeset {} changed entity protection, which a revert cannot undo; \
                 an admin calls ProtectEntity or UnprotectEntity instead",
                record.id
            )));
        }
        for op in record.ops.iter().rev() {
            let kind = kind_from_i32(op.entity_ref.kind, "changeset op kind")?;
            let id = require_id(op.entity_ref.id.as_ref(), "changeset op")?.clone();
            if !seen.insert(pb::EntityKey::new(kind, &id)) {
                continue;
            }
            let revision = self
                .store
                .get_entity_revision(kind, &id, &record.id, origin.as_deref())
                .await
                .map_err(|e| match e {
                    trogon_atlas_store::error::StoreError::NotFound => {
                        Status::failed_precondition(format!(
                            "changeset {} recorded no revision for {}/{}: it predates revision \
                             recording or was written without changeset attribution, so its \
                             prior content is not recoverable",
                            record.id, id.namespace, id.slug
                        ))
                    }
                    other => store_err(other),
                })?;
            let current = match self.store.get(kind, &id, branch.as_deref()).await {
                Ok(stored) => Some(stored.entity),
                Err(trogon_atlas_store::error::StoreError::NotFound) => None,
                Err(e) => return Err(store_err(e)),
            };
            let unchanged = match (current.as_ref(), revision.after.as_ref()) {
                (None, None) => true,
                (Some(now), Some(then)) => {
                    trogon_atlas_core::semantic_eq::semantically_equal(now, then)
                }
                _ => false,
            };
            if !unchanged {
                return Err(Status::failed_precondition(format!(
                    "{}/{} changed after changeset {}; revert the newer changesets first",
                    id.namespace, id.slug, record.id
                )));
            }
            inverse.push((kind, id, revision.before));
        }

        let mut targets = WriteTargets::none();
        for (_, id, _) in &inverse {
            targets.insert(&id.namespace);
        }
        self.authorize_write_as(
            principal.as_ref(),
            branch.as_deref(),
            &targets,
            WriteEffect::of(req.dry_run),
        )
        .await?;
        self.refuse_unapproved(
            branch.as_deref(),
            inverse.iter().map(|(kind, id, _)| (*kind, id)),
        )?;
        self.refuse_protected(inverse.iter().map(|(kind, id, _)| (*kind, id)))
            .await?;

        let ops: Vec<MutationOp> = inverse
            .iter()
            .map(|(kind, id, before)| match before {
                Some(entity) => MutationOp::Put {
                    kind: *kind,
                    entity: entity.clone(),
                    if_match: None,
                    force: false,
                },
                None => MutationOp::Delete {
                    kind: *kind,
                    id: id.clone(),
                    if_match: None,
                },
            })
            .collect();
        let metas: Vec<OpMetaLike> = inverse
            .iter()
            .map(|(kind, id, before)| OpMetaLike {
                kind: *kind,
                id: id.clone(),
                is_put: before.is_some(),
                entity: before.clone(),
            })
            .collect();
        let reverted_ops: Vec<pb::ChangesetOp> = metas
            .iter()
            .map(|meta| pb::ChangesetOp {
                kind: if meta.is_put {
                    pb::change_event::Kind::Put as i32
                } else {
                    pb::change_event::Kind::Deleted as i32
                },
                entity: Some(pb::EntityRef {
                    kind: meta.kind as i32,
                    id: Some(meta.id.clone()),
                }),
            })
            .collect();

        let invariant_ticket = self
            .ticket_for_changes(invariant_scope, invariant_pins, &inverse, &vis)
            .await?;
        let mut invariant_check = None;
        if req.dry_run {
            self.validate_architecture_writes(&metas, branch.as_deref(), &vis)
                .await?;
            self.validate_business_writes(&metas, branch.as_deref(), &vis)
                .await?;
            invariant_check = invariant_ticket.preview()?;
        }

        let attempt = if req.operation_id.is_empty() {
            None
        } else {
            let principal_name = principal
                .as_ref()
                .map_or(UNAUTHENTICATED_PRINCIPAL, |p| p.name.as_ref());
            let digest_req = pb::RevertChangesetRequest {
                id: req.id.clone(),
                dry_run: false,
                operation_id: String::new(),
            };
            Some(operation_receipts::OperationAttempt::new(
                principal_name,
                &req.operation_id,
                "RevertChangeset",
                branch.as_deref(),
                "trogonatlas.api.v1alpha1.RevertChangesetRequest",
                &digest_req,
            )?)
        };

        // Claimed here, ahead of the dry-run-or-nothing-to-revert check
        // below: "nothing to revert" is a sibling success outcome to the
        // real write, not a validation failure, so it is settled Applied
        // (with an empty changeset_id) the same as the real write is.
        let claim_key = match &attempt {
            None => None,
            Some(attempt) => {
                match operation_receipts::claim(
                    &*self.store,
                    attempt,
                    "RevertChangeset",
                    branch.as_deref(),
                )
                .await?
                {
                    operation_receipts::Claim::Proceed => Some(attempt.claim_key.clone()),
                    operation_receipts::Claim::Replay(record) => {
                        if record.status == OperationStatus::Rejected {
                            return Err(operation_receipts::replay_rejected_status(&record));
                        }
                        return Ok(Response::new(pb::RevertChangesetResponse {
                            invariant_check: None,
                            ops: reverted_ops,
                            dry_run: record.changeset_id.is_empty(),
                            changeset_id: record.changeset_id.clone(),
                            operation_receipt: Some(operation_receipts::replay_receipt(
                                &req.operation_id,
                                &record,
                            )),
                        }));
                    }
                }
            }
        };

        if req.dry_run || ops.is_empty() {
            if let Some(key) = &claim_key {
                operation_receipts::settle_applied(&*self.store, key, "").await;
            }
            return Ok(Response::new(pb::RevertChangesetResponse {
                invariant_check,
                ops: reverted_ops,
                changeset_id: String::new(),
                dry_run: true,
                operation_receipt: claim_key
                    .as_ref()
                    .map(|_| operation_receipts::fresh_receipt(&req.operation_id, "")),
            }));
        }

        let _guard = self.lock_mutations().await;
        // Claimed before the lock, and nothing landed: release the claim so
        // the retry this refusal asks for can take it.
        if let Err(status) = self
            .require_targets_still_registered(
                principal.as_ref(),
                &targets,
                WriteEffect::of(req.dry_run),
            )
            .await
        {
            if let Some(key) = &claim_key {
                operation_receipts::settle_not_applied(&*self.store, key).await;
            }
            return Err(status);
        }
        // Protection can be lifted, so refusing on it is not a final answer
        // for this id: release the claim, as `DeleteEntity` does.
        if let Err(status) = self
            .refuse_protected(inverse.iter().map(|(kind, id, _)| (*kind, id)))
            .await
        {
            if let Some(key) = &claim_key {
                operation_receipts::settle_not_applied(&*self.store, key).await;
            }
            return Err(status);
        }
        if let Err(status) = self
            .validate_architecture_writes(&metas, branch.as_deref(), &vis)
            .await
        {
            if let Some(key) = &claim_key {
                operation_receipts::settle_for_status(&*self.store, key, &status).await;
            }
            return Err(status);
        }
        if let Err(status) = self
            .validate_business_writes(&metas, branch.as_deref(), &vis)
            .await
        {
            if let Some(key) = &claim_key {
                operation_receipts::settle_for_status(&*self.store, key, &status).await;
            }
            return Err(status);
        }
        let invariant_check = match self.invariant_gate(invariant_scope, &invariant_ticket) {
            Ok(check) => check,
            Err(status) => {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };
        let mut changeset = PendingChangeset::mint("RevertChangeset", &author, branch.as_deref())
            .with_operation_id(claim_key.as_deref().map(|_| req.operation_id.as_str()))
            .with_operation_key(claim_key.as_deref());
        let changeset_id = changeset.id.clone();
        let outcomes = match self.store.batch_apply(&ops, changeset.write_ctx()).await {
            Ok(o) => o,
            // Same partial-apply exception as `batch_mutate`: leave the
            // claim Pending and let `nats_journal`'s crash-recovery pass
            // settle it once it knows what actually landed.
            Err(err) if err.is_partial_apply() => {
                self.note_entity_write(branch.as_deref(), true).await;
                return Err(store_err(err));
            }
            Err(err) => {
                let status = store_err(err);
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };
        if let Some(key) = &claim_key {
            operation_receipts::settle_applied(&*self.store, key, &changeset_id).await;
        }
        changeset.record_batch(&metas, &outcomes);
        self.record_changeset(changeset, format!("revert {}", record.id))
            .await;
        if branch.is_none() {
            self.apply_batch_side_effects(&metas, &outcomes, author)
                .await;
            self.invalidate_snapshot().await;
        }
        Ok(Response::new(pb::RevertChangesetResponse {
            invariant_check,
            ops: reverted_ops,
            changeset_id: changeset_id.clone(),
            dry_run: false,
            operation_receipt: claim_key
                .as_ref()
                .map(|_| operation_receipts::fresh_receipt(&req.operation_id, &changeset_id)),
        }))
    }

    async fn stream_changes(
        &self,
        req: Request<pb::StreamChangesRequest>,
    ) -> Result<Response<Self::StreamChangesStream>, Status> {
        // A subscription outlives the directory view it would be filtered
        // with, so a namespace moved away mid-stream would keep feeding its
        // former owner until the connection dropped. `ListChanges` re-reads
        // the registry on every poll and has no such window; this resolves
        // the lens once at subscribe time instead and accepts that one
        // window of staleness for the life of the connection.
        let vis = Self::visibility_of(&req);
        let lens = self.lens(&vis).await?;
        let req = req.into_inner();
        let after_seq = if req.after_token.is_empty() {
            self.store.current_change_seq().await.map_err(store_err)?
        } else {
            self.resolve_change_cursor(&vis, &req.after_token, "after_token")?
        };
        let namespace_filter = req.namespace.clone();
        // `Unspecified` (0) is the documented "no filter" sentinel; any
        // other integer that does not decode to a known kind is a client
        // typo and must fail loudly rather than silently widen the stream.
        let kind_filter = if req.kind == 0 {
            pb::EntityKind::Unspecified
        } else {
            pb::EntityKind::try_from(req.kind)
                .map_err(|_| Status::invalid_argument(format!("unknown EntityKind {}", req.kind)))?
        };

        // Compare-exchange loop: only admit the subscriber if the current count
        // is strictly below the cap. fetch_add-then-check would let concurrent
        // callers all read N-1 and all increment past the cap simultaneously.
        let mut current = self
            .stream_changes_count
            .load(std::sync::atomic::Ordering::Relaxed);
        loop {
            if current >= MAX_STREAM_CHANGES_SUBSCRIBERS {
                return Err(Status::resource_exhausted(format!(
                    "too many concurrent StreamChanges subscribers (limit {MAX_STREAM_CHANGES_SUBSCRIBERS})"
                )));
            }
            match self.stream_changes_count.compare_exchange_weak(
                current,
                current + 1,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
        let stream_counter = StreamChangesGuard(self.stream_changes_count.clone());

        let subscriber = self.store.subscribe();
        // Bounded backlog page so a long-gap reconnect does not allocate the
        // whole change log in one shot. The spawned task pages through the
        // backlog and pushes each record into the bounded mpsc; the client
        // applies natural backpressure via the channel's capacity.
        const BACKLOG_PAGE: usize = 256;

        let (tx, rx) = tokio::sync::mpsc::channel::<Result<pb::ChangeEvent, Status>>(64);
        let store_for_backlog = self.store.clone();
        let metrics = self.metrics.clone();
        let tx_panic = tx.clone();
        let inner = tokio::spawn(async move {
            let _guard = stream_counter;
            let mut termination = crate::telemetry::StreamTerminationGuard::new(
                metrics.clone(),
                pb::atlas_service_server::SERVICE_NAME,
                "StreamChanges",
            );
            let mut last_sent = after_seq;
            let mut subscriber = subscriber;
            // Drain the backlog one page at a time. A page that returns
            // fewer than BACKLOG_PAGE records is the end of the backlog.
            loop {
                // A page with nothing to send never notices a departed caller.
                if tx.is_closed() {
                    termination.mark(attribute::StreamOutcome::ClientDisconnectedBacklog);
                    return;
                }
                let page = match store_for_backlog
                    .read_changes(last_sent, BACKLOG_PAGE)
                    .await
                {
                    Ok(p) => p,
                    Err(err) => {
                        let _ = tx.send(Err(store_err(err))).await;
                        termination.mark(attribute::StreamOutcome::BacklogError);
                        return;
                    }
                };
                let page_len = page.len();
                for record in page {
                    if record.seq <= last_sent {
                        continue;
                    }
                    let next_seq = record.seq;
                    if change_matches_filter(&record, &namespace_filter, kind_filter)
                        && change_record_visible(&record, &lens)
                        && tx.send(Ok(change_record_to_event(record))).await.is_err()
                    {
                        termination.mark(attribute::StreamOutcome::ClientDisconnectedBacklog);
                        return;
                    }
                    last_sent = next_seq;
                }
                if page_len < BACKLOG_PAGE {
                    break;
                }
            }
            loop {
                // Nothing is sent while no matching change lands, so a failed
                // send alone would keep a departed caller's slot until then.
                let received = tokio::select! {
                    () = tx.closed() => return,
                    received = subscriber.recv() => received,
                };
                match received {
                    Ok(record) => {
                        if record.seq <= last_sent {
                            continue;
                        }
                        // Gap detection: if the first live record's seq is
                        // > last_sent + 1, a record fell out of the
                        // broadcast buffer between the backlog drain and
                        // the live tail (or was skipped by the tailer).
                        // Re-drain via `read_changes` for the gap
                        // [last_sent + 1, record.seq) before emitting this
                        // record so nothing in `(after_seq, record.seq]`
                        // is silently lost.
                        if record.seq > last_sent + 1 {
                            let mut gap_start = last_sent;
                            'gap: loop {
                                let page = match store_for_backlog
                                    .read_changes(gap_start, BACKLOG_PAGE)
                                    .await
                                {
                                    Ok(p) => p,
                                    Err(err) => {
                                        let _ = tx.send(Err(store_err(err))).await;
                                        termination.mark(attribute::StreamOutcome::GapError);
                                        return;
                                    }
                                };
                                let page_len = page.len();
                                // Retention holes / skipped undecodable
                                // records can make the next durable seq
                                // already >= live. The previous loop
                                // `continue`d those rows without advancing
                                // `gap_start`, which spun forever on a full
                                // page. `gap_fill_page_outcome` detects that.
                                match gap_fill_page_outcome(
                                    page.iter().map(|r| r.seq),
                                    gap_start,
                                    record.seq,
                                    BACKLOG_PAGE,
                                    page_len,
                                ) {
                                    GapFillPageOutcome::Done => break 'gap,
                                    GapFillPageOutcome::Emit {
                                        new_gap_start,
                                        page_exhausted,
                                    } => {
                                        for gap_rec in page {
                                            if gap_rec.seq <= gap_start || gap_rec.seq >= record.seq
                                            {
                                                continue;
                                            }
                                            let next_seq = gap_rec.seq;
                                            if change_matches_filter(
                                                &gap_rec,
                                                &namespace_filter,
                                                kind_filter,
                                            ) && change_record_visible(&gap_rec, &lens)
                                                && tx
                                                    .send(Ok(change_record_to_event(gap_rec)))
                                                    .await
                                                    .is_err()
                                            {
                                                termination.mark(
                                                    attribute::StreamOutcome::ClientDisconnectedGap,
                                                );
                                                return;
                                            }
                                            gap_start = next_seq;
                                        }
                                        gap_start = new_gap_start;
                                        if page_exhausted
                                            || gap_start >= record.seq.saturating_sub(1)
                                        {
                                            break 'gap;
                                        }
                                    }
                                }
                            }
                        }
                        if !change_matches_filter(&record, &namespace_filter, kind_filter)
                            || !change_record_visible(&record, &lens)
                        {
                            last_sent = record.seq;
                            continue;
                        }
                        last_sent = record.seq;
                        if tx.send(Ok(change_record_to_event(record))).await.is_err() {
                            return;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(missed)) => {
                        // Broadcast overflow dropped `missed` in-process
                        // copies. Do NOT terminate: the next Ok(record)
                        // arrives with seq > last_sent + 1 and the gap-fill
                        // path above recovers the durable JetStream log via
                        // `read_changes`. Terminating with DataLoss forced
                        // every slow subscriber to reconnect and re-list
                        // even though the store still held the records.
                        metrics.record_broadcast_lag(missed);
                        tracing::warn!(
                            missed,
                            last_sent,
                            "StreamChanges subscriber lagged; will reconcile via read_changes on next record"
                        );
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        termination.mark(attribute::StreamOutcome::SourceClosed);
                        return;
                    }
                }
            }
        });
        // Catch panics in the spawned task and forward an Internal error so
        // the client sees a clean stream termination instead of a silent close.
        tokio::spawn(async move {
            if let Err(join_err) = inner.await {
                if join_err.is_panic() {
                    tracing::error!("StreamChanges task panicked; notifying client");
                    let _ = tx_panic
                        .send(Err(Status::internal("stream processing task panicked")))
                        .await;
                }
            }
        });

        Ok(Response::new(Box::pin(ReceiverStream::new(rx))))
    }

    async fn validate_event_model(
        &self,
        req: Request<pb::ValidateEventModelRequest>,
    ) -> Result<Response<pb::ValidateEventModelResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let model = if let Some(m) = req.event_model {
            m
        } else if let Some(id) = req.event_model_id.as_ref() {
            require_id(Some(id), "event_model_id")?;
            // Loading a model by id is a by-key read; the snapshot the
            // validator runs against is lensed, but this fetch is not.
            self.require_visible(&vis, &id.namespace).await?;
            let stored = self
                .store
                .get(pb::EntityKind::EventModel, id, branch.as_deref())
                .await
                .map_err(store_err)?;
            match stored.entity.kind {
                Some(pb::entity::Kind::EventModel(em)) => em,
                _ => return Err(Status::internal("stored entity is not an EventModel")),
            }
        } else {
            return Err(Status::invalid_argument(
                "either event_model or event_model_id must be set",
            ));
        };

        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let lens = self.lens(&vis).await?;
        let bindings = self
            .model_binding_issues(&model, &all, branch.as_deref(), snapshot_truncated)
            .await?;
        let mut issues = validation::validate_model_with_bindings(&model, &all, &lens, &bindings);
        let (scenario_issues, slices) = validation::validate_model_scenarios_within(
            &model,
            &validation::ScenarioIndex::new(&all),
            &lens,
        );
        issues.extend(scenario_issues);
        let mut checks = vec![
            validation::ran_against_snapshot(validation::CHECK_MODEL, 1, snapshot_truncated),
            validation::ran_against_snapshot(
                validation::CHECK_SCENARIOS,
                subject_count(slices.len()),
                snapshot_truncated,
            ),
        ];
        match model.id.as_ref() {
            Some(_) => checks.push(validation::ran_against_snapshot(
                validation::CHECK_STRATEGIC,
                1,
                snapshot_truncated,
            )),
            None => checks.push(validation::coverage_check(
                validation::CHECK_STRATEGIC,
                pb::validation_check_result::State::Skipped,
                "event_model_id_absent",
                0,
            )),
        }
        let model_scope = pb::ValidationScope {
            branch: branch.clone().unwrap_or_default(),
            project_id: None,
            domain_id: None,
            namespace: model
                .id
                .as_ref()
                .map(|id| id.namespace.clone())
                .unwrap_or_default(),
            event_model_id: model.id.clone(),
        };
        let coverage = validation::validation_coverage(
            checks,
            model_scope.clone(),
            model_scope,
            snapshot_truncated,
        );
        Ok(Response::new(pb::ValidateEventModelResponse {
            issues,
            coverage: Some(coverage),
        }))
    }

    async fn list_validation_rules(
        &self,
        _req: Request<pb::ListValidationRulesRequest>,
    ) -> Result<Response<pb::ListValidationRulesResponse>, Status> {
        // Static catalog, no I/O, no store lookup. The validator owns
        // the source of truth; the response is a snapshot of every code
        // it can emit with its canonical severity and the "why".
        let rules = validation::rule_catalog();
        Ok(Response::new(pb::ListValidationRulesResponse { rules }))
    }

    async fn validate_project(
        &self,
        req: Request<pb::ValidateProjectRequest>,
    ) -> Result<Response<pb::ValidateProjectResponse>, Status> {
        let vis = Self::visibility_of(&req);
        use pb::{validate_project_request::Scope, validate_project_response::ModelReport};
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let scope = req.scope.ok_or_else(|| {
            Status::invalid_argument("scope is required (project_id, domain_id or namespace)")
        })?;
        if matches!(&scope, Scope::Namespace(ns) if ns.is_empty()) {
            return Err(Status::invalid_argument("namespace must not be empty"));
        }

        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let lens = self.lens(&vis).await?;

        let architecture_context = self
            .architecture_validation_context(&all, branch.as_deref(), &vis)
            .await?;
        // Project-level hygiene runs once for the whole call.
        let mut store_issues =
            validation::validate_store_with_architecture_context(&all, &architecture_context);
        store_issues.extend(
            self.specification_type_diagnostics(&all, &architecture_context)
                .await?,
        );

        store_issues.extend(
            self.data_product_event_diagnostics(&all, branch.as_deref(), &vis)
                .await?,
        );

        // Resolve which Domain(s) belong to the scope, then iterate
        // every stored EventModel whose namespace traces back to one of
        // those Domains. Today scoping by project requires walking the
        // Domain.project chain; scoping by domain_id is direct.
        let scoped_domains: std::collections::HashSet<(String, String)> = match &scope {
            Scope::DomainId(id) => {
                let mut s = std::collections::HashSet::new();
                s.insert((id.namespace.clone(), id.slug.clone()));
                s
            }
            Scope::Namespace(_) => std::collections::HashSet::new(),
            Scope::ProjectId(pid) => all
                .iter()
                .filter_map(|se| match se.entity.kind.as_ref()? {
                    pb::entity::Kind::Domain(d) => {
                        let did = d.id.as_ref()?;
                        let proj = d.project.as_ref()?.id.as_ref()?;
                        (proj.namespace == pid.namespace && proj.slug == pid.slug)
                            .then(|| (did.namespace.clone(), did.slug.clone()))
                    }
                    _ => None,
                })
                .collect(),
        };

        let (_subdomain_domain, bc_domain) = build_domain_maps(all.as_ref());

        let mut reports: Vec<ModelReport> = Vec::new();
        let mut slices_examined: std::collections::HashSet<pb::EntityKey> =
            std::collections::HashSet::new();
        // Problem-space namespaces carry no event model, so the scope
        // seeds the namespaces itself instead of waiting for a model to
        // vouch for them: the requested namespace, or the namespaces of the
        // scoped domains and of the contexts realizing their subdomains.
        let mut scoped_namespaces: std::collections::BTreeSet<String> = match &scope {
            Scope::Namespace(ns) => std::iter::once(ns.clone()).collect(),
            _ => strategic_scope_namespaces(all.as_ref(), &scoped_domains),
        };
        let mut curated_terms = HashSet::new();
        let bindings = validation::BindingIssues::for_snapshot(
            &self.type_libraries,
            &all,
            |id| {
                (lens.admits(&id.namespace)
                    && (scoped_namespaces.contains(&id.namespace)
                        || bc_domain
                            .get(&id.namespace)
                            .is_some_and(|domain| scoped_domains.contains(domain))))
                .then_some(crate::type_libraries::CompilerOutage::ReportUnchecked)
            },
            branch.as_deref(),
            snapshot_truncated,
        )
        .await?;
        let scenario_index = validation::ScenarioIndex::new(all.as_ref());
        for se in all.iter() {
            let Some(pb::entity::Kind::EventModel(em)) = se.entity.kind.as_ref() else {
                continue;
            };
            let Some(id) = em.id.as_ref() else { continue };
            let in_scope = match &scope {
                Scope::Namespace(ns) => id.namespace == *ns,
                _ => bc_domain
                    .get(&id.namespace)
                    .is_some_and(|did| scoped_domains.contains(did)),
            };
            if !in_scope {
                continue;
            }
            curated_terms.extend(validation::member_terms(em).map(pb::IdKey::new));
            let mut issues = validation::validate_model_content_with_bindings(
                em,
                all.as_ref(),
                &lens,
                &bindings,
            );
            let (scenario_issues, slices) =
                validation::validate_model_scenarios_within(em, &scenario_index, &lens);
            issues.extend(scenario_issues);
            slices_examined.extend(slices);
            scoped_namespaces.insert(id.namespace.clone());
            reports.push(ModelReport {
                event_model_id: Some(id.clone()),
                issues,
            });
        }

        store_issues.extend(bindings.uncurated(&curated_terms));

        // The strategic chain belongs to the namespaces, not to any one
        // model, so it is reported once beside the store-level issues
        // instead of repeating in every model that shares a domain.
        let chain_issues = validation::strategic_chain_issues_within(
            scoped_namespaces.iter().map(String::as_str),
            all.as_ref(),
            &lens,
        );
        let already_reported: Vec<_> = store_issues.clone();
        store_issues.extend(chain_issues.into_iter().filter(|chain| {
            !already_reported.iter().any(|seen| {
                seen.code == chain.code
                    && seen.subject == chain.subject
                    && seen.subject_field == chain.subject_field
            })
        }));

        // Surface the store-level issues by attaching them to a
        // synthetic "store" report, keeping the response shape uniform
        // without inventing a new field.
        let (mut total_errors, mut total_warnings, mut total_info) = (0i32, 0i32, 0i32);
        for r in &reports {
            for i in &r.issues {
                match pb::validation_issue::Severity::try_from(i.severity) {
                    Ok(pb::validation_issue::Severity::Error) => total_errors += 1,
                    Ok(pb::validation_issue::Severity::Warning) => total_warnings += 1,
                    Ok(pb::validation_issue::Severity::Info) => total_info += 1,
                    _ => {}
                }
            }
        }
        for i in &store_issues {
            match pb::validation_issue::Severity::try_from(i.severity) {
                Ok(pb::validation_issue::Severity::Error) => total_errors += 1,
                Ok(pb::validation_issue::Severity::Warning) => total_warnings += 1,
                Ok(pb::validation_issue::Severity::Info) => total_info += 1,
                _ => {}
            }
        }
        if !store_issues.is_empty() {
            let synthetic = ModelReport {
                event_model_id: None, // store-wide; not tied to a single EM
                issues: std::mem::take(&mut store_issues),
            };
            reports.insert(0, synthetic);
        }

        let models_examined = i32::try_from(
            reports
                .iter()
                .filter(|r| r.event_model_id.is_some())
                .count(),
        )
        .unwrap_or(i32::MAX);
        // Store hygiene / architecture walk the full visible snapshot.
        // Request filters only select which EventModels and strategic
        // namespaces are reported; they must not be written into
        // `effective_scope` or clients will attribute store findings wrongly.
        let branch_name = branch.clone().unwrap_or_default();
        let requested_scope = pb::ValidationScope {
            branch: branch_name.clone(),
            project_id: match &scope {
                Scope::ProjectId(id) => Some(id.clone()),
                _ => None,
            },
            domain_id: match &scope {
                Scope::DomainId(id) => Some(id.clone()),
                _ => None,
            },
            namespace: match &scope {
                Scope::Namespace(ns) => ns.clone(),
                _ => String::new(),
            },
            event_model_id: None,
        };
        let store_wide_scope = pb::ValidationScope {
            branch: branch_name,
            project_id: None,
            domain_id: None,
            namespace: String::new(),
            event_model_id: None,
        };
        let coverage = validation::validation_coverage(
            vec![
                validation::ran_against_snapshot(
                    validation::CHECK_STORE_HYGIENE,
                    1,
                    snapshot_truncated,
                ),
                validation::ran_against_snapshot(
                    validation::CHECK_ARCHITECTURE,
                    1,
                    snapshot_truncated,
                ),
                validation::ran_against_snapshot(
                    validation::CHECK_MODEL,
                    models_examined,
                    snapshot_truncated,
                ),
                validation::ran_against_snapshot(
                    validation::CHECK_SCENARIOS,
                    subject_count(slices_examined.len()),
                    snapshot_truncated,
                ),
                validation::ran_against_snapshot(
                    validation::CHECK_STRATEGIC,
                    i32::try_from(scoped_namespaces.len()).unwrap_or(i32::MAX),
                    snapshot_truncated,
                ),
            ],
            store_wide_scope,
            requested_scope,
            snapshot_truncated,
        );

        Ok(Response::new(pb::ValidateProjectResponse {
            reports,
            total_errors,
            total_warnings,
            total_info,
            coverage: Some(coverage),
        }))
    }

    /// Delete entities matching a query.
    ///
    /// When only `project` is set it is treated as a namespace alias: entities
    /// whose namespace equals the project name pass the filter. Setting both
    /// `project` and `namespace` to different non-empty values is ambiguous and
    /// returns `invalid_argument`.
    async fn delete_by_query(
        &self,
        req: Request<pb::DeleteByQueryRequest>,
    ) -> Result<Response<pb::DeleteByQueryResponse>, Status> {
        let vis = Self::visibility_of(&req);
        use pb::delete_by_query_response::Deleted;
        let author = Self::author_from_metadata(&req);
        // Under a branch header the victim scan and the referrer gate both
        // read the merged view, and each delete lands as a tombstone delta.
        // A victim that exists only on baseline is therefore hidden from the
        // branch and removed from baseline on merge, never before: bulk
        // cleanup becomes a reviewable change set like any other.
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        let preview = invariant_admission::preview_request(
            &req,
            pb::DeleteByQueryRequest {
                mode: pb::delete_entity_request::Mode::DryRun as i32,
                ..req.get_ref().clone()
            },
        );
        let req = req.into_inner();

        if !req.project.is_empty() && !req.namespace.is_empty() && req.project != req.namespace {
            return Err(Status::invalid_argument(
                "project and namespace are both set but differ; \
                 set only one or ensure they are equal",
            ));
        }

        if !req.namespace.is_empty() {
            crate::conv::validate_id_component("namespace", &req.namespace)?;
        }
        if !req.slug.is_empty() {
            crate::conv::validate_id_component("slug", &req.slug)?;
        }
        if !req.project.is_empty() {
            crate::conv::validate_id_component("project", &req.project)?;
        }

        // A namespace filter is the one case where the victims are bounded
        // before the scan: nothing outside it can match. Without one the
        // query selects its own victims from the whole store, which no
        // allow-list can bound.
        let targets = if req.namespace.is_empty() {
            WriteTargets::Unbounded
        } else {
            WriteTargets::of(&req.namespace)
        };
        self.authorize_write_as(
            principal.as_ref(),
            branch.as_deref(),
            &targets,
            WriteEffect::of(
                pb::delete_entity_request::Mode::try_from(req.mode)
                    == Ok(pb::delete_entity_request::Mode::DryRun),
            ),
        )
        .await?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }

        // Reject a fully-unscoped request: kind=Unspecified AND no namespace,
        // slug, or project means "delete everything", which is almost certainly
        // an accidental call.
        let kind_raw = pb::EntityKind::try_from(req.kind).unwrap_or(pb::EntityKind::Unspecified);
        if kind_raw == pb::EntityKind::Unspecified
            && req.namespace.is_empty()
            && req.slug.is_empty()
            && req.project.is_empty()
        {
            return Err(Status::invalid_argument(
                "delete_by_query requires at least one filter (kind, namespace, slug, or project); \
                 an all-default request would delete the entire store",
            ));
        }

        if req.max_deletes < 0 {
            return Err(Status::invalid_argument(
                "max_deletes must be a positive integer; \
                 set it to the maximum number of entities you expect this call to remove",
            ));
        }
        // max_deletes=0 means "refuse to delete anything" -- the caller must
        // provide a positive cap. This prevents silent unlimited deletes when
        // a caller forgets to set the field.
        if req.max_deletes == 0 {
            return Err(Status::failed_precondition(
                "max_deletes must be a positive integer; \
                 set it to the maximum number of entities you expect this call to remove",
            ));
        }

        // Same default as DeleteEntity: MODE_UNSPECIFIED (protobuf 0) means
        // FAIL_IF_REFERENCED. Without this remap, mode=0 skips the referrer
        // gate and force-deletes (DeleteByQueryRequest.mode documents the
        // shared DeleteEntityRequest.Mode semantics).
        let mode = pb::delete_entity_request::Mode::try_from(req.mode)
            .unwrap_or(pb::delete_entity_request::Mode::FailIfReferenced);
        let mode = if matches!(mode, pb::delete_entity_request::Mode::Unspecified) {
            pb::delete_entity_request::Mode::FailIfReferenced
        } else {
            mode
        };
        let dry_run = mode == pb::delete_entity_request::Mode::DryRun;

        let invariant_scope = InvariantScope::of(branch.as_deref());
        let invariant_ticket = if dry_run {
            None
        } else {
            Some(
                self.ticket_by_preview(
                    invariant_scope,
                    preview,
                    |preview| self.delete_by_query(preview),
                    |response: &pb::DeleteByQueryResponse| Some(response.invariant_check.clone()),
                )
                .await?,
            )
        };

        // Hold the mutation lock for the entire query->delete sequence so a
        // concurrent put cannot create entities matching the query mid-loop
        // (which would escape the max_deletes cap) or delete entities that
        // are already on our victim list (which would surface as NotFound).
        // Drop the snapshot first so the victim scan reads post-lock state.
        let guard = self.lock_mutations().await;
        if branch.is_none() {
            self.invalidate_snapshot().await;
        }
        let (all, truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;

        // Refuse to proceed if the snapshot is truncated: we cannot guarantee
        // we have seen every entity matching the filter, so the operation
        // could leave behind entities the caller intended to remove. The
        // branch view answers for itself rather than borrowing the baseline
        // flag, which a branch load never sets.
        if truncated {
            return Err(Status::failed_precondition(format!(
                "delete_by_query refused: the entity snapshot is truncated at {MAX_PROJECTION_ENTITIES} entries; \
                 the operation cannot guarantee completeness: reduce the store size or \
                 contact the administrator",
            )));
        }

        let kind_filter = pb::EntityKind::try_from(req.kind).ok();
        let target_kind = kind_filter.filter(|k| *k != pb::EntityKind::Unspecified);

        let mut victims: Vec<(pb::EntityKind, pb::Id)> = Vec::new();
        for se in all.iter() {
            let Ok(k) = entity_kind(&se.entity) else {
                continue;
            };
            let Ok(id) = entity_id(&se.entity) else {
                continue;
            };
            if let Some(want) = target_kind {
                if k != want {
                    continue;
                }
            }
            if !req.namespace.is_empty() && id.namespace != req.namespace {
                continue;
            }
            if !req.slug.is_empty() && id.slug != req.slug {
                continue;
            }
            // project filter: match if any Domain in id's namespace
            // chain belongs to the requested project. For now we treat
            // project as a namespace-style filter: entities whose
            // namespace equals the project name pass. The Project
            // entity itself adds richer scoping later.
            if !req.project.is_empty() && id.namespace != req.project {
                continue;
            }
            victims.push((k, id.clone()));
        }

        // max_deletes=0 is rejected above; any positive value acts as a cap.
        // max_deletes is validated to be > 0 earlier in this handler, so the
        // try_from conversion always succeeds for well-formed requests.
        let max_deletes_usize = usize::try_from(req.max_deletes).unwrap_or(usize::MAX);
        if victims.len() > max_deletes_usize {
            return Err(Status::failed_precondition(format!(
                "delete_by_query would remove {} entities; limit is max_deletes={}",
                victims.len(),
                req.max_deletes,
            )));
        }
        self.refuse_unapproved(
            branch.as_deref(),
            victims.iter().map(|(kind, id)| (*kind, id)),
        )?;
        self.refuse_protected(victims.iter().map(|(kind, id)| (*kind, id)))
            .await?;

        // For FAIL_IF_REFERENCED mode, find any entities outside the victim
        // set that hold references into it. Intra-set references are
        // intentionally ignored: we are deleting those too.
        if mode == pb::delete_entity_request::Mode::FailIfReferenced {
            let victim_set: std::collections::HashSet<(i32, String, String)> = victims
                .iter()
                .map(|(k, id)| (*k as i32, id.namespace.clone(), id.slug.clone()))
                .collect();
            let index = graph::ReverseIndex::build(&all)?;
            let mut external_referrers: Vec<String> = Vec::new();
            for (k, id) in &victims {
                for r in index.incoming(*k, id) {
                    let Some(from) = r.from.as_ref() else {
                        continue;
                    };
                    let Some(from_id) = from.id.as_ref() else {
                        continue;
                    };
                    let key = (from.kind, from_id.namespace.clone(), from_id.slug.clone());
                    if !victim_set.contains(&key) {
                        external_referrers.push(format!("{}/{}", from_id.namespace, from_id.slug));
                    }
                }
            }
            external_referrers.sort();
            external_referrers.dedup();
            if !external_referrers.is_empty() {
                return Err(Status::failed_precondition(format!(
                    "delete_by_query: {} entities outside the victim set reference victims: {}; \
                     pass mode=FORCE to delete anyway",
                    external_referrers.len(),
                    external_referrers.join(", ")
                )));
            }
        }

        let metas: Vec<OpMetaLike> = victims
            .iter()
            .map(|(kind, id)| OpMetaLike {
                kind: *kind,
                id: id.clone(),
                is_put: false,
                entity: None,
            })
            .collect();
        self.validate_glossary_writes(&metas, branch.as_deref(), &vis, None)
            .await?;

        let deleted: Vec<Deleted> = victims
            .iter()
            .map(|(k, id)| Deleted {
                kind: *k as i32,
                id: Some(id.clone()),
            })
            .collect();

        let mut invariant_check = None;
        if dry_run {
            drop(guard);
            let changes: Vec<invariant_admission::Change> = victims
                .iter()
                .map(|(k, id)| (*k, id.clone(), None))
                .collect();
            invariant_check = self
                .check_invariants(invariant_scope, &changes, &vis)
                .await?;
        } else if let Some(ticket) = invariant_ticket.as_ref() {
            // Nothing applies when nothing matched, so there is nothing for
            // the verdict to go stale against; report it as the dry run does.
            invariant_check = if victims.is_empty() {
                ticket.preview()?
            } else {
                self.invariant_gate(invariant_scope, ticket)?
            };
        }

        if !dry_run && !victims.is_empty() {
            let ops: Vec<MutationOp> = victims
                .iter()
                .map(|(k, id)| MutationOp::Delete {
                    kind: *k,
                    id: id.clone(),
                    if_match: None,
                })
                .collect();
            let mut changeset = PendingChangeset::mint("DeleteByQuery", &author, branch.as_deref());
            if let Err(error) = self.store.batch_apply(&ops, changeset.write_ctx()).await {
                if error.is_partial_apply() {
                    self.note_entity_write(branch.as_deref(), true).await;
                }
                return Err(store_err(error));
            }
            let outcomes: Vec<MutationOutcome> =
                victims.iter().map(|_| MutationOutcome::Deleted).collect();
            changeset.record_batch(&metas, &outcomes);
            self.record_changeset(changeset, git_mirror::batch_commit_message(outcomes.len()))
                .await;
            // Tombstones on a branch touched no baseline row and no baseline
            // cache, so they skip every baseline side effect exactly as an
            // ordinary branch delete does.
            if branch.is_none() {
                self.apply_batch_side_effects(&metas, &outcomes, author)
                    .await;
                self.invalidate_snapshot().await;
            }
        }

        // Saturating cast: deleted.len() is bounded by victims.len() which we
        // checked against `max_deletes: i32` above, but be explicit so the
        // proto count cannot wrap into a negative number.
        let count = i32::try_from(deleted.len()).unwrap_or(i32::MAX);
        Ok(Response::new(pb::DeleteByQueryResponse {
            invariant_check,
            deleted,
            deleted_count: count,
            dry_run,
        }))
    }

    async fn list_entity_kinds(
        &self,
        _req: Request<pb::ListEntityKindsRequest>,
    ) -> Result<Response<pb::ListEntityKindsResponse>, Status> {
        Ok(Response::new(pb::ListEntityKindsResponse {
            kinds: validation::entity_kind_catalog(),
        }))
    }

    async fn explore_vocabularies(
        &self,
        req: Request<pb::ExploreVocabulariesRequest>,
    ) -> Result<Response<pb::ExploreVocabulariesResponse>, Status> {
        crate::ontology_explorer::explore(req.get_ref()).map(Response::new)
    }

    async fn list_entities_by_domain(
        &self,
        req: Request<pb::ListEntitiesByDomainRequest>,
    ) -> Result<Response<pb::ListEntitiesByDomainResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let principal = Self::principal_from_metadata(&req);
        if branch
            .as_deref()
            .is_some_and(|branch| !Self::branch_visible(principal.as_ref(), branch))
        {
            return Err(Status::not_found("branch not found"));
        }
        let req = req.into_inner();
        let dom_id = req
            .domain_id
            .ok_or_else(|| Status::invalid_argument("domain_id is required"))?;
        let kinds: std::collections::HashSet<i32> = req.kinds.iter().copied().collect();
        let page_size = clamp_page_size(
            req.page_size,
            ADVERTISED_DEFAULT_PAGE_SIZE,
            ADVERTISED_MAX_PAGE_SIZE,
        );
        let offset = parse_page_token(&req.page_token)?;

        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;

        let target = pb::IdKey::new(&dom_id);
        let subdomains: std::collections::HashSet<pb::IdKey> = all
            .iter()
            .filter_map(|se| {
                let Some(pb::entity::Kind::Subdomain(subdomain)) = se.entity.kind.as_ref() else {
                    return None;
                };
                let domain_id = subdomain.domain.as_ref()?.id.as_ref()?;
                (pb::IdKey::new(domain_id) == target)
                    .then(|| subdomain.id.as_ref().map(pb::IdKey::new))
                    .flatten()
            })
            .collect();
        let contexts: std::collections::HashSet<pb::IdKey> = all
            .iter()
            .filter_map(|se| {
                let Some(pb::entity::Kind::BoundedContext(context)) = se.entity.kind.as_ref()
                else {
                    return None;
                };
                context
                    .realizes
                    .iter()
                    .filter_map(|reference| reference.id.as_ref())
                    .any(|id| subdomains.contains(&pb::IdKey::new(id)))
                    .then(|| context.id.as_ref().map(pb::IdKey::new))
                    .flatten()
            })
            .collect();
        let namespaces: std::collections::HashSet<&str> =
            contexts.iter().map(|id| id.namespace.as_str()).collect();

        let mut matched: Vec<pb::Entity> = Vec::new();
        for se in all.iter() {
            let Ok(id) = entity_id(&se.entity) else {
                continue;
            };
            let Ok(k) = entity_kind(&se.entity) else {
                continue;
            };
            if !kinds.is_empty() && !kinds.contains(&(k as i32)) {
                continue;
            }
            let belongs = match k {
                pb::EntityKind::Domain => pb::IdKey::new(id) == target,
                pb::EntityKind::Subdomain => subdomains.contains(&pb::IdKey::new(id)),
                pb::EntityKind::BoundedContext => contexts.contains(&pb::IdKey::new(id)),
                _ => namespaces.contains(id.namespace.as_str()),
            };
            if belongs {
                matched.push(se.entity.clone());
            }
        }
        if req.latest_versions_only {
            let mut latest = std::collections::HashMap::new();
            for entity in &matched {
                let (Ok(kind), Ok(id)) = (entity_kind(entity), entity_id(entity)) else {
                    continue;
                };
                let version = latest
                    .entry((kind, id.namespace.clone(), id.slug.clone()))
                    .or_insert(id.version);
                *version = (*version).max(id.version);
            }
            matched.retain(|entity| {
                let (Ok(kind), Ok(id)) = (entity_kind(entity), entity_id(entity)) else {
                    return false;
                };
                latest.get(&(kind, id.namespace.clone(), id.slug.clone())) == Some(&id.version)
            });
        }
        let total = matched.len();
        let entities: Vec<pb::Entity> = matched.into_iter().skip(offset).take(page_size).collect();
        let next_offset = offset + entities.len();
        let next_page_token = if next_offset >= total {
            String::new()
        } else {
            encode_page_token(next_offset)
        };
        Ok(Response::new(pb::ListEntitiesByDomainResponse {
            entities,
            next_page_token,
            snapshot_truncated,
        }))
    }

    async fn infer_data_flow(
        &self,
        req: Request<pb::InferDataFlowRequest>,
    ) -> Result<Response<pb::InferDataFlowResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let scope = req
            .scope
            .ok_or_else(|| Status::invalid_argument("scope is required"))?;
        // Validate the scope's entity reference before loading a snapshot so
        // malformed or hostile ids are rejected at the boundary.
        let Some(
            pb::analysis_scope::Scope::Slice(scope_ref)
            | pb::analysis_scope::Scope::Storyboard(scope_ref)
            | pb::analysis_scope::Scope::EventModel(scope_ref),
        ) = scope.scope.as_ref()
        else {
            return Err(Status::invalid_argument("scope.scope is required"));
        };
        let _ = kind_from_i32(scope_ref.kind, "scope.kind")?;
        let _ = require_id(scope_ref.id.as_ref(), "scope")?;
        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let jev_fallback = if let Some(analyzer) = self.jev_analyzer.as_ref() {
            use tracing::Instrument as _;
            match analyzer
                .infer_data_flow(&scope, all.as_ref())
                .instrument(tracing::info_span!("jev_evaluate", rpc = "infer_data_flow"))
                .await
            {
                Ok(result) => {
                    let provenance = if result.evaluated {
                        pb::AnalysisProvenance::Llm
                    } else {
                        pb::AnalysisProvenance::Deterministic
                    };
                    return Ok(Response::new(pb::InferDataFlowResponse {
                        mappings: result.mappings,
                        provenance: provenance as i32,
                        fallback_reason: String::new(),
                        snapshot_truncated,
                    }));
                }
                Err(error) => {
                    let reason = error.reason();
                    tracing::warn!(reason, "Jev inference unavailable; using analysis fallback");
                    Some(reason)
                }
            }
        } else {
            None
        };
        let (mappings, provenance, mut fallback_reason) = match self.llm_analyzer.as_ref() {
            Some(analyzer) => {
                use tracing::Instrument as _;
                let result = analyzer
                    .infer_data_flow(&scope, all.as_ref())
                    .instrument(tracing::info_span!("llm_call", rpc = "infer_data_flow"))
                    .await;
                match result {
                    Ok(m) => (m, pb::AnalysisProvenance::Llm, String::new()),
                    Err(err) => {
                        let reason = llm_fallback_reason(&err);
                        tracing::warn!(error = %err, reason, "llm infer_data_flow failed, falling back to deterministic");
                        (
                            analysis::infer_data_flow(&scope, all.as_ref()),
                            pb::AnalysisProvenance::Deterministic,
                            reason.to_owned(),
                        )
                    }
                }
            }
            None => (
                analysis::infer_data_flow(&scope, all.as_ref()),
                pb::AnalysisProvenance::Deterministic,
                String::new(),
            ),
        };
        if let Some(reason) = jev_fallback {
            fallback_reason = if fallback_reason.is_empty() {
                reason.to_owned()
            } else {
                format!("{reason},{fallback_reason}")
            };
        }
        Ok(Response::new(pb::InferDataFlowResponse {
            mappings,
            provenance: provenance as i32,
            fallback_reason,
            snapshot_truncated,
        }))
    }

    async fn check_information_completeness(
        &self,
        req: Request<pb::CheckInformationCompletenessRequest>,
    ) -> Result<Response<pb::CheckInformationCompletenessResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        let req = req.into_inner();
        let scope = req
            .scope
            .ok_or_else(|| Status::invalid_argument("scope is required"))?;
        // Validate the scope's entity reference before loading a snapshot.
        let Some(
            pb::analysis_scope::Scope::Slice(scope_ref)
            | pb::analysis_scope::Scope::Storyboard(scope_ref)
            | pb::analysis_scope::Scope::EventModel(scope_ref),
        ) = scope.scope.as_ref()
        else {
            return Err(Status::invalid_argument("scope.scope is required"));
        };
        let _ = kind_from_i32(scope_ref.kind, "scope.kind")?;
        let _ = require_id(scope_ref.id.as_ref(), "scope")?;
        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let ((gaps, overall_score), provenance, fallback_reason) = match self.llm_analyzer.as_ref()
        {
            Some(analyzer) => {
                use tracing::Instrument as _;
                let result = analyzer
                    .check_completeness(&scope, all.as_ref())
                    .instrument(tracing::info_span!("llm_call", rpc = "check_completeness"))
                    .await;
                match result {
                    Ok(out) => (out, pb::AnalysisProvenance::Llm, String::new()),
                    Err(err) => {
                        let reason = llm_fallback_reason(&err);
                        tracing::warn!(error = %err, reason, "llm check_completeness failed, falling back to deterministic");
                        (
                            analysis::check_completeness(&scope, all.as_ref()),
                            pb::AnalysisProvenance::Deterministic,
                            reason.to_owned(),
                        )
                    }
                }
            }
            None => (
                analysis::check_completeness(&scope, all.as_ref()),
                pb::AnalysisProvenance::Deterministic,
                String::new(),
            ),
        };
        Ok(Response::new(pb::CheckInformationCompletenessResponse {
            gaps,
            overall_score,
            provenance: provenance as i32,
            fallback_reason,
            snapshot_truncated,
        }))
    }

    async fn detect_latent_type_couplings(
        &self,
        req: Request<pb::DetectLatentTypeCouplingsRequest>,
    ) -> Result<Response<pb::DetectLatentTypeCouplingsResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let branch = Self::branch_from_metadata(&req)?;
        if let Some(name) = branch.as_deref() {
            self.require_branch(name).await?;
        }
        let req = req.into_inner();
        let scope = req.scope.ok_or_else(|| {
            Status::invalid_argument("scope is required (project_id, domain_id or namespace)")
        })?;
        let coupling_scope = match &scope {
            pb::detect_latent_type_couplings_request::Scope::Namespace(ns) => {
                if ns.is_empty() {
                    return Err(Status::invalid_argument("namespace must not be empty"));
                }
                crate::conv::validate_id_component("namespace", ns)?;
                latent_couplings::CouplingScope::Namespace(ns)
            }
            pb::detect_latent_type_couplings_request::Scope::ProjectId(id) => {
                let _ = require_id(Some(id), "project_id")?;
                latent_couplings::CouplingScope::Project(id)
            }
            pb::detect_latent_type_couplings_request::Scope::DomainId(id) => {
                let _ = require_id(Some(id), "domain_id")?;
                latent_couplings::CouplingScope::Domain(id)
            }
        };
        let min_partial_similarity = if req.min_partial_similarity == 0.0 {
            latent_couplings::DEFAULT_MIN_PARTIAL_SIMILARITY
        } else if req.min_partial_similarity.is_finite()
            && req.min_partial_similarity > 0.0
            && req.min_partial_similarity <= 1.0
        {
            req.min_partial_similarity
        } else {
            return Err(Status::invalid_argument(
                "min_partial_similarity must be 0 (default) or a value in (0, 1]",
            ));
        };
        let (all, snapshot_truncated) = self
            .snapshot_with_truncation(branch.as_deref(), &vis)
            .await?;
        let couplings =
            latent_couplings::detect(all.as_ref(), coupling_scope, min_partial_similarity);
        Ok(Response::new(pb::DetectLatentTypeCouplingsResponse {
            couplings,
            provenance: pb::AnalysisProvenance::Deterministic as i32,
            snapshot_truncated,
        }))
    }

    // ---------- Branching (Phase 1: Isolation) -----------------------------
    //
    // Branch lifecycle only; branch *scope* for every other RPC travels via
    // the `x-trogon-atlas-branch` metadata header (see
    // `branch_from_metadata`), never through these request messages.

    async fn create_branch(
        &self,
        req: Request<pb::CreateBranchRequest>,
    ) -> Result<Response<pb::CreateBranchResponse>, Status> {
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        validate_branch_name(&req.name)?;
        Self::authorize_branch_write(principal.as_ref(), &req.name, "creating a branch")?;
        let info = self
            .store
            .create_branch(&req.name, &req.doc)
            .await
            .map_err(store_err)?;
        self.note_write(Some(&req.name), true);
        Ok(Response::new(pb::CreateBranchResponse {
            branch: Some(branch_info_to_pb(info)),
        }))
    }

    // ---------- Branching (Phase 2: Review and merge) ----------------------

    async fn diff_branch(
        &self,
        req: Request<pb::DiffBranchRequest>,
    ) -> Result<Response<pb::DiffBranchResponse>, Status> {
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        validate_branch_name(&req.name)?;
        if !Self::branch_visible(principal.as_ref(), &req.name) {
            return Err(branch_not_found(&req.name));
        }
        let info = self.require_branch(&req.name).await?;
        let deltas = self
            .store
            .list_branch_deltas(&req.name)
            .await
            .map_err(store_err)?;
        let mut entries = Vec::with_capacity(deltas.len());
        for delta in deltas {
            let (entry, _theirs_etag) = self.classify_branch_delta(delta).await?;
            entries.push(entry);
        }
        let ancestry = self.branch_ancestry(&info).await?;
        Ok(Response::new(pb::DiffBranchResponse {
            entries,
            ancestry: Some(ancestry),
        }))
    }

    async fn merge_branch(
        &self,
        req: Request<pb::MergeBranchRequest>,
    ) -> Result<Response<pb::MergeBranchResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        let principal = Self::principal_from_metadata(&req);
        let preview = invariant_admission::preview_request(
            &req,
            pb::MergeBranchRequest {
                dry_run: true,
                operation_id: String::new(),
                ..req.get_ref().clone()
            },
        );
        let req = req.into_inner();
        validate_branch_name(&req.name)?;
        // Clears only the ownership-delegation gate: every namespace the
        // merge diff touches still has to clear this principal's own write
        // scope below, via `require_namespace_scope` over `targets`.
        Self::authorize_branch_write(principal.as_ref(), &req.name, "merging a branch")?;
        operation_receipts::reject_operation_id_with_dry_run(&req.operation_id, req.dry_run)?;
        let attempt = if req.operation_id.is_empty() {
            None
        } else {
            let principal_name = principal
                .as_ref()
                .map_or(UNAUTHENTICATED_PRINCIPAL, |p| p.name.as_ref());
            let digest_req = pb::MergeBranchRequest {
                name: req.name.clone(),
                dry_run: false,
                auto_merge: req.auto_merge,
                keep_branch: req.keep_branch,
                operation_id: String::new(),
                approval_digest: req.approval_digest.clone(),
                approval_bypass_reason: req.approval_bypass_reason.clone(),
            };
            Some(operation_receipts::OperationAttempt::new(
                principal_name,
                &req.operation_id,
                "MergeBranch",
                None,
                "trogonatlas.api.v1alpha1.MergeBranchRequest",
                &digest_req,
            )?)
        };
        if !self
            .store
            .list_branches()
            .await
            .map_err(store_err)?
            .iter()
            .any(|b| b.name == req.name)
        {
            // A merge deletes its branch, so this may be a retry of one that
            // landed.
            if let Some(record) = operation_receipts::settled(&*self.store, attempt.as_ref()).await
            {
                return merge_replay(&req.operation_id, &record);
            }
            return Err(branch_not_found(&req.name));
        }
        let invariant_scope = InvariantScope::Landing(&req.name);
        let invariant_ticket = if req.dry_run {
            None
        } else {
            Some(
                self.ticket_by_preview(
                    invariant_scope,
                    preview,
                    |preview| self.merge_branch(preview),
                    // Only a validated preview reached the invariant check.
                    |response: &pb::MergeBranchResponse| {
                        (response.status == pb::merge_branch_response::Status::Validated as i32)
                            .then(|| response.invariant_check.clone())
                    },
                )
                .await?,
            )
        };

        let guard = self.lock_mutations().await;
        // An overlapping retry waits here while the first call lands the
        // branch, and what is left of the branch says nothing about it.
        if let Some(record) = operation_receipts::settled(&*self.store, attempt.as_ref()).await {
            return merge_replay(&req.operation_id, &record);
        }

        let deltas = self
            .store
            .list_branch_deltas(&req.name)
            .await
            .map_err(store_err)?;
        let mut classified = Vec::with_capacity(deltas.len());
        let mut fork_bases = std::collections::HashMap::with_capacity(deltas.len());
        // An assessment pins the baseline as classification read it, not the
        // fork-time `base_etag` a conflicting entry still carries.
        let mut baseline_etags = std::collections::HashMap::with_capacity(deltas.len());
        for delta in deltas {
            let key = pb::EntityKey::new(delta.kind, &delta.id);
            fork_bases.insert(key.clone(), delta.base.clone());
            let (mut entry, theirs_etag) = self.classify_branch_delta(delta).await?;
            if req.auto_merge {
                accept_structural_merge(&mut entry, theirs_etag.as_deref());
            }
            baseline_etags.insert(key, theirs_etag.unwrap_or_default());
            classified.push(entry);
        }
        let baseline_etag = |entity_ref: &pb::EntityRef| {
            let kind = pb::EntityKind::try_from(entity_ref.kind).ok()?;
            baseline_etags
                .get(&pb::EntityKey::new(kind, entity_ref.id.as_ref()?))
                .cloned()
        };

        let conflicts: Vec<pb::BranchDiffEntry> = classified
            .iter()
            .filter(|e| is_conflict_status(e.status))
            .cloned()
            .collect();
        if !conflicts.is_empty() {
            let change_assessment = req.dry_run.then(|| {
                crate::assessment::assess(
                    &crate::assessment::Evidence::Conflicts,
                    crate::assessment::binding(&req.name, &classified, baseline_etag, None, &vis),
                )
            });
            return Ok(Response::new(pb::MergeBranchResponse {
                status: pb::merge_branch_response::Status::Conflicts as i32,
                conflicts,
                change_assessment,
                ..Default::default()
            }));
        }

        // CONVERGED entries are dropped silently: nothing to land, and
        // `UpdateBranch`/a future diff will see them collapse once the
        // delta rows are cleaned up. Only ADDED/CHANGED/DELETED land.
        // A DELETED entry whose baseline row is already gone is the same
        // no-op as CONVERGED; landing a delete of that missing key would
        // fail the whole merge with NOT_FOUND.
        let landable: Vec<&pb::BranchDiffEntry> = classified
            .iter()
            .filter(|e| match branch_diff_entry_status(e.status) {
                pb::branch_diff_entry::Status::Added | pb::branch_diff_entry::Status::Changed => {
                    true
                }
                pb::branch_diff_entry::Status::Deleted => e.theirs.is_some(),
                pb::branch_diff_entry::Status::Unspecified
                | pb::branch_diff_entry::Status::Converged
                | pb::branch_diff_entry::Status::ConflictEditEdit
                | pb::branch_diff_entry::Status::ConflictEditDelete
                | pb::branch_diff_entry::Status::ConflictDeleteEdit => false,
            })
            .collect();
        let landed = LandedCounts::of(landable.iter().map(|e| e.status));

        let mut ops: Vec<trogon_atlas_store::store::BranchLandOp> =
            Vec::with_capacity(landable.len());
        let mut op_metas: Vec<OpMetaLike> = Vec::with_capacity(landable.len());
        for entry in &landable {
            let entity_ref = entry
                .r#ref
                .as_ref()
                .ok_or_else(|| Status::internal("branch diff entry missing ref"))?;
            let kind = kind_from_i32(entity_ref.kind, "conflicts[].ref.kind")?;
            let id = require_id(entity_ref.id.as_ref(), "conflicts[].ref")?.clone();
            if branch_diff_entry_status(entry.status) == pb::branch_diff_entry::Status::Deleted {
                ops.push(trogon_atlas_store::store::BranchLandOp::Delete {
                    kind,
                    id: id.clone(),
                    expected_baseline_etag: entry.base_etag.clone(),
                });
                op_metas.push(OpMetaLike {
                    kind,
                    id,
                    is_put: false,
                    entity: None,
                });
            } else {
                let ours = entry
                    .ours
                    .clone()
                    .ok_or_else(|| Status::internal("branch diff entry missing ours"))?;
                let expected_baseline_etag = if entry.base.is_some() {
                    Some(entry.base_etag.clone())
                } else {
                    None
                };
                ops.push(trogon_atlas_store::store::BranchLandOp::Put {
                    kind,
                    ours: Box::new(ours.clone()),
                    base: fork_bases
                        .get(&pb::EntityKey::new(kind, &id))
                        .cloned()
                        .flatten()
                        .map(Box::new),
                    expected_baseline_etag,
                });
                op_metas.push(OpMetaLike {
                    kind,
                    id,
                    is_put: true,
                    entity: Some(ours),
                });
            }
        }

        // Merging is the sanctioned way onto baseline, so it deliberately
        // does not consult baseline protection. The caller's namespace scope
        // still applies: a merge is a baseline write, and a scoped principal
        // must not be able to launder one through a branch.
        let mut targets = WriteTargets::none();
        for meta in &op_metas {
            targets.insert(&meta.id.namespace);
        }
        self.require_namespace_scope_as(
            principal.as_ref(),
            &targets,
            &NamespaceTenure::Permanent,
            WriteEffect::of(req.dry_run),
        )
        .await?;
        self.refuse_protected(op_metas.iter().map(|m| (m.kind, &m.id)))
            .await?;
        let approval = self
            .judge_landing_approval(principal.as_ref(), &op_metas, &req, &vis)
            .await?;

        let mut type_library_changes = crate::type_libraries::TypeLibraryChanges::default();
        for meta in &op_metas {
            match meta.entity.as_ref().filter(|_| meta.is_put) {
                Some(entity) => type_library_changes.put(entity),
                None => type_library_changes.delete(meta.kind, &meta.id),
            }
        }
        self.type_libraries
            .verify(&*self.store, &type_library_changes, None)
            .await?;
        self.reject_type_library_users(None, &vis, &op_metas)
            .await?;
        let merged_libraries: Vec<&pb::TypeLibrary> = op_metas
            .iter()
            .filter(|m| m.is_put)
            .filter_map(|m| match m.entity.as_ref()?.kind.as_ref()? {
                pb::entity::Kind::TypeLibrary(library) => Some(library),
                _ => None,
            })
            .collect();
        for meta in op_metas.iter().filter(|m| m.is_put) {
            if let Some(entity) = meta.entity.as_ref() {
                self.type_libraries
                    .check_schema(&*self.store, entity, &merged_libraries, None)
                    .await?;
            }
        }

        // Accepted anchor edits may leave unchanged resource declarations unresolved.
        self.validate_architecture_landing(&op_metas, &ops, &vis)
            .await?;
        self.validate_business_writes(&op_metas, None, &vis).await?;
        let merge_architecture_subjects = op_metas
            .iter()
            .filter(|m| m.is_put && architecture_admission::is_architecture_kind(m.kind))
            .count();
        let merge_strategic_subjects = op_metas
            .iter()
            .filter(|m| is_strategic_kind(m.kind))
            .count();
        let merge_coverage = |snapshot_truncated: bool, ran_strategic: bool| {
            validation::merge_validation_coverage(
                &req.name,
                validation::MergeSuites {
                    architecture: validation::SuiteRun::over(merge_architecture_subjects),
                    strategic: match validation::SuiteRun::over(merge_strategic_subjects) {
                        validation::SuiteRun::Ran(_) if !ran_strategic => {
                            validation::SuiteRun::NotReached(validation::REASON_BLOCKED_BY_HYGIENE)
                        }
                        run => run,
                    },
                    snapshot_truncated,
                },
            )
        };

        if req.dry_run {
            // Full detection already ran above; validate the post-merge
            // world via an in-memory overlay without persisting anything.
            let (pre_all, snapshot_truncated) = self.snapshot_with_truncation(None, &vis).await?;
            let outcomes = dry_run::apply_landing(&pre_all, &ops)
                .map_err(|err| merge_land_store_err(&ops, err))?;
            let post_world = world_with_outcomes(
                &pre_all,
                op_metas.iter().map(|meta| (meta.kind, &meta.id)),
                &outcomes,
            );
            let unbridged = graph::unbridged_removals(
                &post_world,
                &merge_retired_versions(&op_metas, &pre_all),
            )
            .unwrap_or(graph::UnbridgedReport {
                removals: Vec::new(),
                incomplete: true,
            });
            let unbridged_incomplete =
                unbridged.incomplete || snapshot_truncated || !vis.is_unrestricted();
            let (mut validation_issues, has_error) =
                crate::invariants::merge_hygiene(&pre_all, &post_world);
            drop(guard);
            let consequence_delta = self
                .consequence_delta(&pre_all, &post_world, snapshot_truncated, None, &vis)
                .await;
            let assessment_binding = || {
                crate::assessment::binding(
                    &req.name,
                    landable.iter().copied(),
                    baseline_etag,
                    consequence_delta.as_ref(),
                    &vis,
                )
            };
            if has_error {
                let change_assessment = crate::assessment::assess(
                    &crate::assessment::Evidence::Blocked {
                        delta: consequence_delta.as_ref(),
                    },
                    assessment_binding(),
                );
                return Ok(Response::new(pb::MergeBranchResponse {
                    status: pb::merge_branch_response::Status::Invalid as i32,
                    validation: validation_issues,
                    coverage: Some(merge_coverage(snapshot_truncated, false)),
                    change_assessment: Some(change_assessment),
                    consequence_delta,
                    unbridged_removals: unbridged.removals,
                    unbridged_removals_incomplete: unbridged_incomplete,
                    approval: approval.terms,
                    ..landed.into_response()
                }));
            }
            let landing = invariant_admission::changes_of(
                op_metas.iter().map(|meta| (meta.kind, meta.id.clone())),
                &outcomes,
            );
            let invariant_check = self
                .check_invariants(invariant_scope, &landing, &vis)
                .await?;
            validation_issues.extend(merge_strategic_findings(&op_metas, &pre_all, &post_world));
            let change_assessment = crate::assessment::assess(
                &crate::assessment::Evidence::Admissible {
                    delta: consequence_delta.as_ref(),
                    invariants: invariant_check.as_ref(),
                },
                assessment_binding(),
            );
            return Ok(Response::new(pb::MergeBranchResponse {
                change_assessment: Some(change_assessment),
                invariant_check,
                status: pb::merge_branch_response::Status::Validated as i32,
                validation: validation_issues,
                coverage: Some(merge_coverage(snapshot_truncated, true)),
                consequence_delta,
                unbridged_removals: unbridged.removals,
                unbridged_removals_incomplete: unbridged_incomplete,
                approval: approval.terms,
                ..landed.into_response()
            }));
        }

        // Real merge: land verbatim, then validate the *actual* post-merge
        // world. If invalid, nothing was persisted -- `land_branch_merge`
        // has not been called yet, so there is nothing to roll back.
        let (merge_findings, merge_snapshot_truncated) = {
            let (pre_all, snapshot_truncated) = self.snapshot_with_truncation(None, &vis).await?;
            let mut projected: Vec<StoredEntity> = (*pre_all).clone();
            let mut by_key: std::collections::HashMap<pb::EntityKey, usize> =
                std::collections::HashMap::new();
            for (i, se) in projected.iter().enumerate() {
                if let (Some(k), Some(id)) = (
                    trogon_atlas_store::refs::entity_kind(&se.entity),
                    trogon_atlas_store::refs::entity_id(&se.entity),
                ) {
                    by_key.insert(pb::EntityKey::new(k, id), i);
                }
            }
            for (meta, op) in op_metas.iter().zip(&ops) {
                let key = pb::EntityKey::new(meta.kind, &meta.id);
                let Some(entity) = meta.entity.clone().filter(|_| meta.is_put) else {
                    if let Some(&i) = by_key.get(&key) {
                        projected.remove(i);
                        by_key.remove(&key);
                        for v in by_key.values_mut() {
                            if *v > i {
                                *v -= 1;
                            }
                        }
                    }
                    continue;
                };
                let previous = by_key.get(&key).map(|index| &projected[*index].entity);
                let trogon_atlas_store::store::BranchLandOp::Put { base, .. } = op else {
                    return Err(Status::internal("merge put is paired with a deletion"));
                };
                let entity = trogon_atlas_core::connection_persistence::prepare_landing(
                    base.as_deref(),
                    previous,
                    &entity,
                )
                .map_err(|error| Status::invalid_argument(error.to_string()))?;
                let se = StoredEntity {
                    entity,
                    etag: String::new(),
                };
                if let Some(&i) = by_key.get(&key) {
                    projected[i] = se;
                } else {
                    by_key.insert(key, projected.len());
                    projected.push(se);
                }
            }
            let (mut validation_issues, has_error) =
                crate::invariants::merge_hygiene(&pre_all, &projected);
            if has_error {
                return Ok(Response::new(pb::MergeBranchResponse {
                    status: pb::merge_branch_response::Status::Invalid as i32,
                    conflicts: Vec::new(),
                    validation: validation_issues,
                    applied_count: 0,
                    operation_receipt: None,
                    coverage: Some(merge_coverage(snapshot_truncated, false)),
                    ..landed.into_response()
                }));
            }
            validation_issues.extend(merge_strategic_findings(&op_metas, &pre_all, &projected));
            (validation_issues, snapshot_truncated)
        };

        // Claimed here, past every validation failure above (conflicts,
        // dry-run/real invalid post-merge world) and ahead of the
        // nothing-to-land check below: "nothing to land" is a sibling
        // success outcome to the real merge, not a validation failure, so
        // it is settled Applied (with an empty changeset_id) the same way.
        let claim_key = match &attempt {
            None => None,
            Some(attempt) => {
                match operation_receipts::claim(&*self.store, attempt, "MergeBranch", None).await? {
                    operation_receipts::Claim::Proceed => Some(attempt.claim_key.clone()),
                    operation_receipts::Claim::Replay(record) => {
                        return merge_replay(&req.operation_id, &record);
                    }
                }
            }
        };

        if ops.is_empty() {
            // Nothing to land (everything was CONVERGED). Still a
            // successful merge: clean up the branch per keep_branch.
            // Nothing moves, so there is nothing to be stale against, but
            // the preview's verdict still decides, as it does for a dry run.
            let invariant_check = match invariant_ticket
                .as_ref()
                .map_or(Ok(None), invariant_admission::InvariantTicket::preview)
            {
                Ok(check) => check,
                Err(status) => {
                    if let Some(key) = &claim_key {
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                    return Err(status);
                }
            };
            if req.keep_branch {
                self.catch_up_kept_branch(&req.name, None).await?;
            } else {
                self.store
                    .delete_branch(&req.name)
                    .await
                    .map_err(store_err)?;
            }
            self.note_write(Some(&req.name), true);
            self.settle_provisional_namespaces(&req.name).await?;
            if let Some(key) = &claim_key {
                operation_receipts::settle_applied(&*self.store, key, "").await;
            }
            return Ok(Response::new(pb::MergeBranchResponse {
                invariant_check,
                status: pb::merge_branch_response::Status::Applied as i32,
                operation_receipt: claim_key
                    .as_ref()
                    .map(|_| operation_receipts::fresh_receipt(&req.operation_id, "")),
                coverage: Some(merge_coverage(merge_snapshot_truncated, true)),
                ..Default::default()
            }));
        }

        let invariant_check = match invariant_ticket.as_ref() {
            Some(ticket) => match self.invariant_gate(invariant_scope, ticket) {
                Ok(check) => check,
                Err(status) => {
                    if let Some(key) = &claim_key {
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                    return Err(status);
                }
            },
            None => None,
        };

        // The merge lands on the baseline, so the changeset is a baseline
        // changeset: `branch` stays empty and the ops are the entities that
        // actually moved, not the branch's whole overlay.
        let mut changeset = PendingChangeset::mint("MergeBranch", &author, None)
            .let_through(approval.approval)
            .with_operation_id(claim_key.as_deref().map(|_| req.operation_id.as_str()))
            .with_operation_key(claim_key.as_deref());
        let merge_changeset_id = changeset.id.clone();
        let outcomes = match self
            .store
            .land_branch_merge(&req.name, &ops, changeset.write_ctx())
            .await
        {
            Ok(o) => o,
            // Same partial-apply exception as `batch_mutate`: leave the
            // claim Pending and let `nats_journal`'s crash-recovery pass
            // settle it once it knows what actually landed.
            Err(err) if err.is_partial_apply() => {
                self.note_entity_write(None, true).await;
                return Err(merge_land_store_err(&ops, err));
            }
            Err(err) => {
                let status = merge_land_store_err(&ops, err);
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        };
        if let Some(key) = &claim_key {
            operation_receipts::settle_applied(&*self.store, key, &merge_changeset_id).await;
        }
        changeset.record_batch(&op_metas, &outcomes);
        changeset.validated_by(
            &merge_coverage(merge_snapshot_truncated, true),
            &merge_findings,
        );
        self.record_changeset(
            changeset,
            format!(
                "merge branch {name}: {count} entities",
                name = req.name,
                count = outcomes.len()
            ),
        )
        .await;
        self.apply_batch_side_effects(&op_metas, &outcomes, author)
            .await;
        self.invalidate_snapshot().await;

        if req.keep_branch {
            self.catch_up_kept_branch(&req.name, Some(&merge_changeset_id))
                .await?;
        } else {
            self.store
                .delete_branch(&req.name)
                .await
                .map_err(store_err)?;
        }
        self.note_write(Some(&req.name), true);
        self.settle_provisional_namespaces(&req.name).await?;

        Ok(Response::new(pb::MergeBranchResponse {
            invariant_check,
            status: pb::merge_branch_response::Status::Applied as i32,
            validation: merge_findings,
            operation_receipt: claim_key
                .as_ref()
                .map(|_| operation_receipts::fresh_receipt(&req.operation_id, &merge_changeset_id)),
            coverage: Some(merge_coverage(merge_snapshot_truncated, true)),
            ..landed.into_response()
        }))
    }

    async fn update_branch(
        &self,
        req: Request<pb::UpdateBranchRequest>,
    ) -> Result<Response<pb::UpdateBranchResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        validate_branch_name(&req.name)?;
        Self::authorize_branch_write(principal.as_ref(), &req.name, "rebasing a branch")?;
        let info = self.require_branch(&req.name).await?;

        let _guard = self.lock_mutations().await;

        // Read the target BEFORE rebasing, so the pointer never advances past
        // a baseline write that landed while this call was running.
        let caught_up_to = self
            .store
            .newest_baseline_changeset()
            .await
            .map_err(store_err)?;

        let deltas = self
            .store
            .list_branch_deltas(&req.name)
            .await
            .map_err(store_err)?;
        let mut classified: Vec<(pb::BranchDiffEntry, Option<String>)> =
            Vec::with_capacity(deltas.len());
        for delta in deltas {
            classified.push(self.classify_branch_delta(delta).await?);
        }

        let conflicts: Vec<pb::BranchDiffEntry> = classified
            .iter()
            .map(|(e, _)| e)
            .filter(|e| is_conflict_status(e.status))
            .cloned()
            .collect();

        let mut rebases: Vec<(pb::EntityKind, pb::Id, Option<(pb::Entity, String)>)> = Vec::new();
        for (entry, theirs_etag) in &classified {
            if is_conflict_status(entry.status) {
                continue;
            }
            let entity_ref = entry
                .r#ref
                .as_ref()
                .ok_or_else(|| Status::internal("branch diff entry missing ref"))?;
            let kind = kind_from_i32(entity_ref.kind, "entry.ref.kind")?;
            let id = require_id(entity_ref.id.as_ref(), "entry.ref")?.clone();
            match branch_diff_entry_status(entry.status) {
                pb::branch_diff_entry::Status::Converged => {
                    rebases.push((kind, id, None));
                }
                pb::branch_diff_entry::Status::Added => {
                    // No baseline row yet; nothing to rebase against.
                }
                _ => {
                    // Rebase to the CURRENT baseline etag (read fresh in
                    // `classify_branch_delta`), not the stale one recorded
                    // when the delta was created -- otherwise the delta's
                    // `base_etag` would go out of sync with `theirs` and
                    // corrupt the optimistic-concurrency guard on the next
                    // `MergeBranch`.
                    if let (Some(theirs), Some(etag)) = (entry.theirs.clone(), theirs_etag.clone())
                    {
                        rebases.push((kind, id, Some((theirs, etag))));
                    }
                }
            }
        }

        let business_metas: Vec<OpMetaLike> = classified
            .iter()
            .filter(|(entry, _)| {
                // An added schema has no baseline row to rebase, but its target
                // may have lost the property before this call.
                matches!(
                    branch_diff_entry_status(entry.status),
                    pb::branch_diff_entry::Status::Changed | pb::branch_diff_entry::Status::Added
                )
            })
            .filter_map(|(entry, _)| {
                let ours = entry.ours.clone()?;
                let entity_ref = entry.r#ref.as_ref()?;
                let kind = pb::EntityKind::try_from(entity_ref.kind).ok()?;
                let id = entity_ref.id.clone()?;
                Some(OpMetaLike {
                    kind,
                    id,
                    is_put: true,
                    entity: Some(ours),
                })
            })
            .collect();
        self.validate_broader_terms_on_rebase(&business_metas, &req.name, &vis)
            .await?;
        self.validate_business_writes(&business_metas, Some(req.name.as_str()), &vis)
            .await?;

        let rebased_count = if rebases.is_empty() {
            0
        } else {
            self.store
                .rebase_branch_deltas(&req.name, &rebases)
                .await
                .map_err(store_err)?
        };

        // The fork point describes the branch as a whole, so it advances only
        // when the whole branch caught up. With a conflict still open some
        // baseline write has NOT been reconciled, and moving the pointer past
        // it would erase the evidence.
        let fork_changeset_id = match (&caught_up_to, conflicts.is_empty()) {
            (Some(target), true) => {
                self.store
                    .set_branch_fork_point(&req.name, target)
                    .await
                    .map_err(store_err)?;
                target.clone()
            }
            _ => info.fork_changeset_id.unwrap_or_default(),
        };

        self.note_write(Some(&req.name), true);
        Ok(Response::new(pb::UpdateBranchResponse {
            rebased_count,
            conflicts,
            fork_changeset_id,
        }))
    }

    async fn resolve_branch_entry(
        &self,
        req: Request<pb::ResolveBranchEntryRequest>,
    ) -> Result<Response<pb::ResolveBranchEntryResponse>, Status> {
        let vis = Self::visibility_of(&req);
        let author = Self::author_from_metadata(&req);
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        validate_branch_name(&req.name)?;
        Self::authorize_branch_write(principal.as_ref(), &req.name, "resolving a branch conflict")?;
        if !self
            .store
            .list_branches()
            .await
            .map_err(store_err)?
            .iter()
            .any(|b| b.name == req.name)
        {
            return Err(branch_not_found(&req.name));
        }
        let entity_ref = req
            .r#ref
            .as_ref()
            .ok_or_else(|| Status::invalid_argument("ref is required"))?;
        let kind = kind_from_i32(entity_ref.kind, "ref.kind")?;
        let id = require_id(entity_ref.id.as_ref(), "ref")?.clone();
        self.authorize_write(
            principal.as_ref(),
            Some(&req.name),
            &WriteTargets::of(&id.namespace),
        )
        .await?;
        let resolution = pb::resolve_branch_entry_request::Resolution::try_from(req.resolution)
            .map_err(|_| Status::invalid_argument("unknown resolution"))?;
        if matches!(
            resolution,
            pb::resolve_branch_entry_request::Resolution::Unspecified
        ) {
            return Err(Status::invalid_argument(
                "resolution must not be UNSPECIFIED",
            ));
        }
        let take_theirs = matches!(
            resolution,
            pb::resolve_branch_entry_request::Resolution::TakeTheirs
        );

        let _guard = self.lock_mutations().await;
        self.require_targets_still_registered(
            principal.as_ref(),
            &WriteTargets::of(&id.namespace),
            WriteEffect::Persist,
        )
        .await?;
        if !take_theirs {
            self.refuse_protected([(kind, &id)]).await?;
        }

        if let Some(expected) = req.expected_state.as_ref() {
            self.require_branch_entry_state(&req.name, kind, &id, expected)
                .await?;
        }

        let attempt = if req.operation_id.is_empty() {
            None
        } else {
            let principal_name = principal
                .as_ref()
                .map_or(UNAUTHENTICATED_PRINCIPAL, |p| p.name.as_ref());
            let digest_req = pb::ResolveBranchEntryRequest {
                name: req.name.clone(),
                r#ref: req.r#ref.clone(),
                resolution: req.resolution,
                expected_state: req.expected_state.clone(),
                operation_id: String::new(),
            };
            Some(operation_receipts::OperationAttempt::new(
                principal_name,
                &req.operation_id,
                "ResolveBranchEntry",
                Some(req.name.as_str()),
                "trogonatlas.api.v1alpha1.ResolveBranchEntryRequest",
                &digest_req,
            )?)
        };

        let claim_key = match &attempt {
            None => None,
            Some(attempt) => {
                match operation_receipts::claim(
                    &*self.store,
                    attempt,
                    "ResolveBranchEntry",
                    Some(req.name.as_str()),
                )
                .await?
                {
                    operation_receipts::Claim::Proceed => Some(attempt.claim_key.clone()),
                    operation_receipts::Claim::Replay(record) => {
                        if record.status == OperationStatus::Rejected {
                            return Err(operation_receipts::replay_rejected_status(&record));
                        }
                        return Ok(Response::new(pb::ResolveBranchEntryResponse {
                            operation_receipt: Some(operation_receipts::replay_receipt(
                                &req.operation_id,
                                &record,
                            )),
                        }));
                    }
                }
            }
        };

        if !matches!(
            resolution,
            pb::resolve_branch_entry_request::Resolution::TakeMerged
        ) {
            if let Err(status) = self
                .validate_native_resolution(&req.name, kind, &id, take_theirs, &vis)
                .await
            {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        }

        // Taking the merge is "keep ours" with a different `ours`: write the
        // merged entity onto the branch first, then let the existing rebase
        // carry `base`/`base_etag` forward so the conflict clears. Both steps
        // are branch-local, so nothing here is visible from baseline.
        let mut receipt_changeset_id = String::new();
        if matches!(
            resolution,
            pb::resolve_branch_entry_request::Resolution::TakeMerged
        ) {
            let delta = self
                .store
                .list_branch_deltas(&req.name)
                .await
                .map_err(store_err)?
                .into_iter()
                .find(|d| d.kind == kind && d.id == id)
                .ok_or_else(|| {
                    Status::not_found(format!("branch {:?} has no delta for this key", req.name))
                })?;
            let (entry, _theirs_etag) = self.classify_branch_delta(delta).await?;
            let merged = entry.auto_merged.ok_or_else(|| {
                Status::failed_precondition(
                    "this entry has no structural merge to take: either the two sides changed the \
                     same field paths, or it is not an edit/edit conflict",
                )
            })?;
            let fork = entry.base.as_ref().ok_or_else(|| {
                Status::failed_precondition("structural merge requires a common base")
            })?;
            let merged = trogon_atlas_core::connection_persistence::prepare_landing(
                Some(fork),
                entry.theirs.as_ref(),
                &merged,
            )
            .map_err(|error| Status::invalid_argument(error.to_string()))?;
            if let Err(status) = self
                .validate_architecture_selection(&merged, fork, &req.name, &vis)
                .await
            {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
            if let Err(status) = self
                .validate_business_writes(
                    &[OpMetaLike {
                        kind,
                        id: id.clone(),
                        is_put: true,
                        entity: Some(merged.clone()),
                    }],
                    Some(req.name.as_str()),
                    &vis,
                )
                .await
            {
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
            let changeset =
                PendingChangeset::mint("ResolveBranchEntry", &author, Some(req.name.as_str()))
                    .with_operation_id(claim_key.as_deref().map(|_| req.operation_id.as_str()))
                    .with_operation_key(claim_key.as_deref());
            receipt_changeset_id = changeset.id.clone();
            if let Err(err) = self
                .store
                .put(
                    kind,
                    &merged,
                    true,
                    changeset.write_ctx().with_branch_merge_base(fork),
                )
                .await
            {
                let status = store_err(err);
                if let Some(key) = &claim_key {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                }
                return Err(status);
            }
        } else if !take_theirs {
            let delta = self
                .store
                .list_branch_deltas(&req.name)
                .await
                .map_err(store_err)?
                .into_iter()
                .find(|d| d.kind == kind && d.id == id)
                .ok_or_else(|| {
                    Status::not_found(format!("branch {:?} has no delta for this key", req.name))
                })?;
            let (entry, _) = self.classify_branch_delta(delta).await?;
            if let Some(ours) = entry.ours {
                if let Err(status) = self
                    .validate_business_writes(
                        &[OpMetaLike {
                            kind,
                            id: id.clone(),
                            is_put: true,
                            entity: Some(ours),
                        }],
                        Some(req.name.as_str()),
                        &vis,
                    )
                    .await
                {
                    if let Some(key) = &claim_key {
                        operation_receipts::settle_for_status(&*self.store, key, &status).await;
                    }
                    return Err(status);
                }
            }
        }

        if let Err(err) = self
            .store
            .resolve_branch_entry(&req.name, kind, &id, take_theirs)
            .await
        {
            let status = store_err(err);
            if let Some(key) = &claim_key {
                if receipt_changeset_id.is_empty() {
                    operation_receipts::settle_for_status(&*self.store, key, &status).await;
                } else {
                    // TakeMerged's write already landed; this step only
                    // clears the conflict marker. Settling not-applied
                    // (rather than rejected, which would replay a write
                    // that already happened on every retry) lets a retry
                    // redo the cheap half instead of getting stuck.
                    tracing::warn!(
                        error = %status,
                        changeset_id = %receipt_changeset_id,
                        "resolve_branch_entry: merged entity was written but clearing the \
                         conflict failed; settling operation as not-applied"
                    );
                    operation_receipts::settle_not_applied(&*self.store, key).await;
                }
            }
            return Err(status);
        }

        if let Some(key) = &claim_key {
            operation_receipts::settle_applied(&*self.store, key, &receipt_changeset_id).await;
        }
        self.note_write(Some(&req.name), true);
        Ok(Response::new(pb::ResolveBranchEntryResponse {
            operation_receipt: claim_key.as_ref().map(|_| {
                operation_receipts::fresh_receipt(&req.operation_id, &receipt_changeset_id)
            }),
        }))
    }

    async fn get_operation(
        &self,
        req: Request<pb::GetOperationRequest>,
    ) -> Result<Response<pb::GetOperationResponse>, Status> {
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        validate_operation_id(&req.operation_id)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        let principal_name = principal
            .as_ref()
            .map_or(UNAUTHENTICATED_PRINCIPAL, |p| p.name.as_ref());
        let key = operation_claim_key(principal_name, &req.operation_id);
        let record = self.store.get_operation(&key).await.map_err(store_err)?;
        let Some(record) = record else {
            return Ok(Response::new(pb::GetOperationResponse {
                status: pb::OperationStatus::Unspecified as i32,
                changeset_id: String::new(),
                rejection_code: String::new(),
                rejection_message: String::new(),
            }));
        };
        // Branch-scoped mutations keep no durable receipt: GetOperation
        // reports UNKNOWN regardless of the claim's real status. See
        // ResolveBranchEntryRequest.operation_id.
        if record.branch.is_some() {
            return Ok(Response::new(pb::GetOperationResponse {
                status: pb::OperationStatus::Unknown as i32,
                changeset_id: String::new(),
                rejection_code: String::new(),
                rejection_message: String::new(),
            }));
        }
        Ok(Response::new(pb::GetOperationResponse {
            status: operation_receipts::pb_operation_status(record.status) as i32,
            changeset_id: if record.status == OperationStatus::Applied {
                record.changeset_id
            } else {
                String::new()
            },
            rejection_code: if record.status == OperationStatus::Rejected {
                record.rejection_code
            } else {
                String::new()
            },
            rejection_message: if record.status == OperationStatus::Rejected {
                record.rejection_message
            } else {
                String::new()
            },
        }))
    }

    async fn list_branches(
        &self,
        req: Request<pb::ListBranchesRequest>,
    ) -> Result<Response<pb::ListBranchesResponse>, Status> {
        let principal = Self::principal_from_metadata(&req);
        let branches = self
            .store
            .list_branches()
            .await
            .map_err(store_err)?
            .into_iter()
            .filter(|b| Self::branch_visible(principal.as_ref(), &b.name))
            .map(branch_info_to_pb)
            .collect();
        Ok(Response::new(pb::ListBranchesResponse { branches }))
    }

    async fn delete_branch(
        &self,
        req: Request<pb::DeleteBranchRequest>,
    ) -> Result<Response<pb::DeleteBranchResponse>, Status> {
        let _guard = self.lock_mutations().await;
        let principal = Self::principal_from_metadata(&req);
        let req = req.into_inner();
        validate_branch_name(&req.name)?;
        Self::authorize_branch_write(principal.as_ref(), &req.name, "deleting a branch")?;
        if !self
            .store
            .list_branches()
            .await
            .map_err(store_err)?
            .iter()
            .any(|b| b.name == req.name)
        {
            return Err(branch_not_found(&req.name));
        }
        self.store
            .delete_branch(&req.name)
            .await
            .map_err(store_err)?;
        self.note_write(Some(&req.name), true);
        self.settle_provisional_namespaces(&req.name).await?;
        Ok(Response::new(pb::DeleteBranchResponse {}))
    }
}

impl AtlasServiceImpl {
    /// Refuse a resolution decided against an entry state that no longer
    /// holds. Callers hold the mutation lock, so the state compared here is
    /// the state the resolution would act on.
    async fn require_branch_entry_state(
        &self,
        branch: &str,
        kind: pb::EntityKind,
        id: &pb::Id,
        expected: &pb::BranchEntryState,
    ) -> Result<(), Status> {
        let delta = self
            .store
            .list_branch_deltas(branch)
            .await
            .map_err(store_err)?
            .into_iter()
            .find(|d| d.kind == kind && d.id == *id);
        let actual = match delta {
            None => None,
            Some(delta) => {
                let theirs_etag = match self.store.get(kind, id, None).await {
                    Ok(stored) => stored.etag,
                    Err(trogon_atlas_store::error::StoreError::NotFound) => String::new(),
                    Err(e) => return Err(store_err(e)),
                };
                Some(pb::BranchEntryState {
                    base_etag: delta.base_etag,
                    ours_etag: delta.etag,
                    theirs_etag,
                })
            }
        };
        if actual.as_ref() == Some(expected) {
            return Ok(());
        }
        let now = actual.as_ref().map_or_else(
            || "no entry for this key".to_string(),
            |state| format!("now {}", branch_entry_state_label(state)),
        );
        Err(Status::aborted(format!(
            "stale resolution for {} on branch {branch:?}: decided against {}, {now}; diff the \
             branch again and decide from the current entry",
            pb::canonical::id_string(kind, id),
            branch_entry_state_label(expected),
        )))
    }
}

fn branch_entry_state_label(state: &pb::BranchEntryState) -> String {
    let side = |etag: &str| {
        if etag.is_empty() {
            "absent".to_string()
        } else {
            etag.to_string()
        }
    };
    format!(
        "base={} ours={} theirs={}",
        side(&state.base_etag),
        side(&state.ours_etag),
        side(&state.theirs_etag)
    )
}

/// Content identity of `entities` by the rules `GetSnapshotId` documents,
/// plus their entries in key order when `with_entries` is set.
fn snapshot_identity<'a>(
    entities: impl IntoIterator<Item = &'a pb::Entity>,
    with_entries: bool,
) -> Result<(trogon_atlas_core::SnapshotHasher, Vec<pb::SnapshotEntry>), Status> {
    let mut hasher = trogon_atlas_core::SnapshotHasher::new();
    let mut entries = Vec::new();
    for entity in entities {
        let id = entity_id(entity)?;
        let kind = entity_kind(entity)?;
        let key = trogon_atlas_store::key::entity_key(kind, id);
        let hash = trogon_atlas_core::entity_content_hash(entity).map_err(|e| {
            // An entity that cannot render as canonical JSON has no
            // content identity, so the snapshot has none either. Failing
            // is the honest answer: silently skipping it would produce an
            // id for a model that is missing an entity.
            Status::failed_precondition(format!(
                "entity {key} has no content identity, so no snapshot id can be computed: {e}"
            ))
        })?;
        if with_entries {
            entries.push(pb::SnapshotEntry {
                key: key.clone(),
                entity: Some(pb::EntityRef {
                    kind: kind as i32,
                    id: Some(id.clone()),
                }),
                content_hash: hash.to_hex(),
            });
        }
        hasher.insert(key, hash).map_err(|e| {
            // Two rows for one key means the store enumeration is
            // broken; hashing on would name a state that never existed.
            Status::internal(format!("snapshot enumeration produced {e}"))
        })?;
    }
    // `SnapshotHasher` keeps its own sorted order; sort the entries to
    // match, since the proto promises key order.
    entries.sort_by(|a, b| a.key.cmp(&b.key));
    Ok((hasher, entries))
}

fn event_model_in(all: &[StoredEntity], id: &pb::Id) -> Option<pb::Entity> {
    all.iter()
        .filter_map(|se| {
            let Some(pb::entity::Kind::EventModel(em)) = se.entity.kind.as_ref() else {
                return None;
            };
            let candidate = em.id.as_ref()?;
            (candidate.namespace == id.namespace
                && candidate.slug == id.slug
                && (id.version == 0 || candidate.version == id.version))
                .then_some((candidate.version, se.entity.clone()))
        })
        .max_by_key(|(version, _)| *version)
        .map(|(_, entity)| entity)
}

fn snapshot_boundary_writer(
    writer_before: &WriterStatus,
    writer_after: &WriterStatus,
    is_writer: bool,
) -> Option<WriterStatus> {
    (is_writer && writer_before == writer_after).then(|| writer_after.clone())
}

fn cached_boundary_verified(
    cached_writer: Option<&WriterStatus>,
    current_writer: &WriterStatus,
    is_writer: bool,
) -> bool {
    is_writer && cached_writer == Some(current_writer)
}

fn cached_boundary_needs_refresh(
    cached_writer: Option<&WriterStatus>,
    current_writer: &WriterStatus,
    is_writer: bool,
) -> bool {
    is_writer && cached_writer != Some(current_writer)
}

#[cfg(test)]
mod attested_snapshot_tests {
    use trogon_atlas_core::{Epoch, WriterRole};
    use trogon_atlas_store::store::WriterStatus;

    use super::{
        cached_boundary_needs_refresh, cached_boundary_verified, snapshot_boundary_writer,
    };

    fn status(epoch: u64, holder: &str) -> WriterStatus {
        WriterStatus {
            role: WriterRole::Standby,
            epoch: Epoch::new(epoch),
            lease_holder: holder.to_string(),
        }
    }

    #[test]
    fn promotion_during_snapshot_load_does_not_verify_its_boundary() {
        assert!(snapshot_boundary_writer(
            &status(1, "old-writer"),
            &status(2, "promoted-writer"),
            true,
        )
        .is_none());
    }

    #[test]
    fn stable_writer_snapshot_verifies_its_boundary() {
        let writer = status(2, "writer");
        assert_eq!(
            snapshot_boundary_writer(&writer, &writer, true),
            Some(writer)
        );
    }

    #[test]
    fn cached_snapshot_is_unverified_after_writer_demotion() {
        let cached = status(2, "writer");
        let current = status(3, "new-writer");
        assert!(!cached_boundary_verified(Some(&cached), &current, false));
    }

    #[test]
    fn promoted_writer_refreshes_an_unverified_cached_snapshot() {
        let current = status(3, "promoted-writer");
        assert!(cached_boundary_needs_refresh(None, &current, true));
        assert!(cached_boundary_needs_refresh(
            Some(&status(2, "old-writer")),
            &current,
            true,
        ));
        assert!(!cached_boundary_needs_refresh(
            Some(&current),
            &current,
            true,
        ));
        assert!(!cached_boundary_needs_refresh(None, &current, false));
    }
}

/// Entities an attested export names but could not attest from its
/// snapshot, one row per key in key order. The first cause found wins.
#[derive(Default)]
struct Unresolved(BTreeMap<String, pb::AttestedUnresolved>);

impl Unresolved {
    fn mark(&mut self, key: &pb::EntityKey, cause: UnresolvedCause) {
        let id = key.id();
        let name = trogon_atlas_store::key::entity_key(key.kind, &id);
        self.0
            .entry(name.clone())
            .or_insert_with(|| pb::AttestedUnresolved {
                key: name,
                entity: Some(pb::EntityRef {
                    kind: key.kind as i32,
                    id: Some(id),
                }),
                cause: cause as i32,
            });
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn into_rows(self) -> Vec<pb::AttestedUnresolved> {
        self.0.into_values().collect()
    }
}

#[derive(Debug, PartialEq, Eq)]
struct BranchBoundary {
    created_at: String,
    fork_changeset_id: Option<String>,
    delta_count: u32,
    newest_changeset: String,
}

fn attested_lens(lens: &Lens) -> pb::AttestedLens {
    match lens {
        Lens::Everything => pb::AttestedLens {
            unrestricted: true,
            namespaces: Vec::new(),
        },
        Lens::Only(namespaces) => pb::AttestedLens {
            unrestricted: false,
            namespaces: namespaces.iter().map(ToString::to_string).collect(),
        },
    }
}

fn branch_not_found(name: &str) -> Status {
    Status::not_found(format!("branch not found: {name:?}"))
}

fn branch_info_to_pb(info: trogon_atlas_store::store::BranchInfo) -> pb::BranchInfo {
    pb::BranchInfo {
        name: info.name,
        doc: info.doc,
        created_at: info.created_at,
        base_change_token: info.base_change_token,
        delta_count: info.delta_count,
        fork_changeset_id: info.fork_changeset_id.unwrap_or_default(),
    }
}

/// Decode a raw `i32` status field back into the generated enum, defaulting
/// to `Unspecified` for an out-of-range value (defensive; every value we
/// construct ourselves is always one of the named variants).
fn branch_diff_entry_status(raw: i32) -> pb::branch_diff_entry::Status {
    pb::branch_diff_entry::Status::try_from(raw)
        .unwrap_or(pb::branch_diff_entry::Status::Unspecified)
}

/// How many entries a merge lands, split by diff class.
#[derive(Default)]
struct LandedCounts {
    added: u32,
    changed: u32,
    deleted: u32,
}

impl LandedCounts {
    fn of(statuses: impl IntoIterator<Item = i32>) -> Self {
        let mut counts = Self::default();
        for status in statuses {
            let slot = match branch_diff_entry_status(status) {
                pb::branch_diff_entry::Status::Added => &mut counts.added,
                pb::branch_diff_entry::Status::Changed => &mut counts.changed,
                pb::branch_diff_entry::Status::Deleted => &mut counts.deleted,
                _ => continue,
            };
            *slot = slot.saturating_add(1);
        }
        counts
    }

    fn into_response(self) -> pb::MergeBranchResponse {
        pb::MergeBranchResponse {
            applied_count: self
                .added
                .saturating_add(self.changed)
                .saturating_add(self.deleted),
            added_count: self.added,
            changed_count: self.changed,
            deleted_count: self.deleted,
            ..Default::default()
        }
    }
}

/// Baseline versions a merge leaves behind: every deleted key, and for each
/// put of a version baseline does not hold yet, the newest older baseline
/// version of the same slug.
fn merge_retired_versions(metas: &[OpMetaLike], baseline: &[StoredEntity]) -> Vec<pb::EntityRef> {
    let held: std::collections::HashSet<pb::EntityKey> = baseline
        .iter()
        .filter_map(|se| {
            let kind = trogon_atlas_store::refs::entity_kind(&se.entity)?;
            let id = trogon_atlas_store::refs::entity_id(&se.entity)?;
            Some(pb::EntityKey::new(kind, id))
        })
        .collect();
    metas
        .iter()
        .filter_map(|meta| {
            let retired = if meta.is_put {
                if held.contains(&pb::EntityKey::new(meta.kind, &meta.id)) {
                    return None;
                }
                baseline
                    .iter()
                    .filter_map(|se| {
                        let kind = trogon_atlas_store::refs::entity_kind(&se.entity)?;
                        let id = trogon_atlas_store::refs::entity_id(&se.entity)?;
                        (kind == meta.kind
                            && id.namespace == meta.id.namespace
                            && id.slug == meta.id.slug
                            && id.version < meta.id.version)
                            .then_some(id)
                    })
                    .max_by_key(|id| id.version)?
                    .clone()
            } else {
                meta.id.clone()
            };
            Some(pb::EntityRef {
                kind: meta.kind as i32,
                id: Some(retired),
            })
        })
        .collect()
}

/// Map a merge landing failure, naming the entity when a land op hits a
/// missing baseline row. The generic store `NotFound` message does not
/// identify which delta failed, which made a skipped create-then-delete
/// delta impossible to locate.
fn merge_land_store_err(
    ops: &[trogon_atlas_store::store::BranchLandOp],
    err: trogon_atlas_store::error::StoreError,
) -> Status {
    let (index, source) = match &err {
        trogon_atlas_store::error::StoreError::BatchFailed { index, source } => {
            (Some(*index), source.as_ref())
        }
        other => (None, other),
    };
    if matches!(source, trogon_atlas_store::error::StoreError::NotFound) {
        if let Some(key) = index.and_then(|i| ops.get(i)).and_then(branch_land_op_key) {
            return crate::conv::entity_not_found(&key);
        }
    }
    store_err(err)
}

fn branch_land_op_key(op: &trogon_atlas_store::store::BranchLandOp) -> Option<String> {
    match op {
        trogon_atlas_store::store::BranchLandOp::Put { kind, ours, .. } => {
            let id = entity_id(ours).ok()?;
            Some(trogon_atlas_store::key::entity_key(*kind, id))
        }
        trogon_atlas_store::store::BranchLandOp::Delete { kind, id, .. } => {
            Some(trogon_atlas_store::key::entity_key(*kind, id))
        }
    }
}

#[cfg(test)]
mod merge_land_store_err_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use trogon_atlas_proto as pb;
    use trogon_atlas_store::{error::StoreError, store::BranchLandOp};

    use super::merge_land_store_err;

    #[test]
    fn batch_not_found_names_the_deleted_entity() {
        let ops = [BranchLandOp::Delete {
            kind: pb::EntityKind::Domain,
            id: pb::Id {
                namespace: "acme-probe".into(),
                slug: "acme-probe".into(),
                version: 1,
            },
            expected_baseline_etag: String::new(),
        }];
        let err = StoreError::BatchFailed {
            index: 0,
            source: Box::new(StoreError::NotFound),
        };
        let status = merge_land_store_err(&ops, err);
        assert_eq!(status.code(), tonic::Code::NotFound);
        assert_eq!(
            status.message(),
            "entity not found: domain.acme-probe.acme-probe.1"
        );
    }
}

/// True for any of the four conflict classes (see
/// `docs/explanation/branching.md`, "Merge conflicts"). CONVERGED is
/// deliberately excluded: it is not a conflict, it is a no-op entry that is
/// dropped silently on merge.
fn is_conflict_status(raw: i32) -> bool {
    matches!(
        branch_diff_entry_status(raw),
        pb::branch_diff_entry::Status::ConflictEditEdit
            | pb::branch_diff_entry::Status::ConflictEditDelete
            | pb::branch_diff_entry::Status::ConflictDeleteEdit
    )
}

/// Fold an entry's structural three-way merge into the entry itself, so the
/// rest of the merge path treats it as an ordinary edit rather than a
/// conflict. A no-op unless the entry is an edit/edit conflict that actually
/// carries a merge, which leaves every other conflict class untouched.
///
/// The rewritten `base_etag` is the baseline revision the merge was computed
/// against, not the stale one the delta recorded when it forked. That is the
/// whole safety story for landing a merged entity: `land_branch_merge` guards
/// each put on that etag, so a baseline write slipping in between here and
/// the land fails the whole call instead of overwriting a revision nobody
/// merged against.
fn accept_structural_merge(entry: &mut pb::BranchDiffEntry, theirs_etag: Option<&str>) {
    if !matches!(
        branch_diff_entry_status(entry.status),
        pb::branch_diff_entry::Status::ConflictEditEdit
    ) {
        return;
    }
    let (Some(merged), Some(etag)) = (entry.auto_merged.clone(), theirs_etag) else {
        return;
    };
    entry.status = pb::branch_diff_entry::Status::Changed as i32;
    entry.ours = Some(merged);
    entry.base = entry.theirs.clone();
    etag.clone_into(&mut entry.base_etag);
    entry.conflict_field_paths.clear();
}

/// Recursive canonical-JSON diff walk between `ours` and `theirs`, returning
/// every field path (dot-separated, array indices in `[n]`) whose leaf value
/// differs. Used to populate `BranchDiffEntry.conflict_field_paths` for
/// STATUS_CONFLICT_EDIT_EDIT so a reviewer can see exactly what collided
/// without diffing the full entity by hand.
///
/// Depth-limited to guard against pathological nesting; paths beyond the
/// limit are reported at the truncation point rather than recursed into
/// further. Traversal order is deterministic: object keys are visited in
/// sorted order (canonical JSON from `entity_json_value` already uses a
/// `serde_json::Map`, which is insertion-ordered, so we sort explicitly to
/// keep the result stable regardless of proto field-encoding order).
fn conflict_field_paths(
    ours: &pb::Entity,
    theirs: &pb::Entity,
) -> Result<Vec<String>, trogon_atlas_core::transcode::TranscodeError> {
    const MAX_DEPTH: usize = 32;
    let ours_json = trogon_atlas_core::transcode::entity_json_value(ours)?;
    let theirs_json = trogon_atlas_core::transcode::entity_json_value(theirs)?;
    let mut paths = Vec::new();
    walk_json_diff(
        &ours_json,
        &theirs_json,
        String::new(),
        0,
        MAX_DEPTH,
        &mut paths,
    );
    Ok(paths)
}

fn walk_json_diff(
    a: &serde_json::Value,
    b: &serde_json::Value,
    prefix: String,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<String>,
) {
    if a == b {
        return;
    }
    if depth >= max_depth {
        out.push(if prefix.is_empty() {
            "<root>".to_string()
        } else {
            prefix
        });
        return;
    }
    match (a, b) {
        (serde_json::Value::Object(oa), serde_json::Value::Object(ob)) => {
            let mut keys: std::collections::BTreeSet<&String> = std::collections::BTreeSet::new();
            keys.extend(oa.keys());
            keys.extend(ob.keys());
            for key in keys {
                let next_prefix = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                let av = oa.get(key).unwrap_or(&serde_json::Value::Null);
                let bv = ob.get(key).unwrap_or(&serde_json::Value::Null);
                walk_json_diff(av, bv, next_prefix, depth + 1, max_depth, out);
            }
        }
        (serde_json::Value::Array(aa), serde_json::Value::Array(ba)) => {
            let len = aa.len().max(ba.len());
            for i in 0..len {
                let next_prefix = format!("{prefix}[{i}]");
                let av = aa.get(i).unwrap_or(&serde_json::Value::Null);
                let bv = ba.get(i).unwrap_or(&serde_json::Value::Null);
                walk_json_diff(av, bv, next_prefix, depth + 1, max_depth, out);
            }
        }
        _ => {
            out.push(if prefix.is_empty() {
                "<root>".to_string()
            } else {
                prefix
            });
        }
    }
}

fn snapshot_entry(
    entity: &pb::Entity,
    kind: pb::EntityKind,
    id: &pb::Id,
) -> Result<(String, trogon_atlas_core::ContentHash), Status> {
    let key = trogon_atlas_store::key::entity_key(kind, id);
    let hash = trogon_atlas_core::entity_content_hash(entity).map_err(|e| {
        // An entity that cannot render as canonical JSON has no
        // content identity, so the snapshot has none either. Failing
        // is the honest answer: silently skipping it would produce an
        // id for a model that is missing an entity.
        Status::failed_precondition(format!(
            "entity {key} has no content identity, so no snapshot id can be computed: {e}"
        ))
    })?;
    Ok((key, hash))
}

fn insert_snapshot_entry(
    hasher: &mut trogon_atlas_core::SnapshotHasher,
    key: String,
    hash: trogon_atlas_core::ContentHash,
) -> Result<(), Status> {
    hasher.insert(key, hash).map_err(|e| {
        // Two rows for one key means the store enumeration is
        // broken; hashing on would name a state that never existed.
        Status::internal(format!("snapshot enumeration produced {e}"))
    })
}

/// The `GetSnapshotId` identity of `entities` for `scope`.
fn snapshot_id_of(
    entities: &[StoredEntity],
    scope: &trogon_atlas_core::SnapshotScope,
) -> Result<String, Status> {
    let mut hasher = trogon_atlas_core::SnapshotHasher::new();
    for se in entities {
        let kind = entity_kind(&se.entity)?;
        let id = entity_id(&se.entity)?;
        if !scope.namespaces().admits(&id.namespace) {
            continue;
        }
        let (key, hash) = snapshot_entry(&se.entity, kind, id)?;
        insert_snapshot_entry(&mut hasher, key, hash)?;
    }
    Ok(hasher.finish(scope).to_hex())
}

#[cfg(test)]
mod put_if_match_holds_tests {
    use super::put_if_match_holds;

    #[test]
    fn baseline_accepts_equivalent_decimal_forms() {
        assert!(put_if_match_holds(None, "1", "1"));
        assert!(put_if_match_holds(None, "1", "01"));
        assert!(put_if_match_holds(None, "10", "010"));
        assert!(!put_if_match_holds(None, "1", "2"));
        assert!(!put_if_match_holds(None, "1", "not-a-revision"));
    }

    #[test]
    fn branch_compares_etags_exactly() {
        assert!(put_if_match_holds(Some("feat"), "1", "1"));
        assert!(!put_if_match_holds(Some("feat"), "1", "01"));
    }
}

#[cfg(test)]
mod batch_mutate_failure_code_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use trogon_atlas_proto as pb;
    use trogon_atlas_store::{error::StoreError, store::MutationOp};

    use super::AtlasServiceImpl;

    fn entity(ns: &str, slug: &str) -> pb::Entity {
        pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::Event(pb::Event {
                id: Some(pb::Id {
                    namespace: ns.into(),
                    slug: slug.into(),
                    version: 1,
                }),
                title: "t".into(),
                ..Default::default()
            })),
        }
    }

    #[test]
    fn etag_mismatch_on_a_planned_put_is_stale_precondition() {
        let mutations = vec![MutationOp::Put {
            kind: pb::EntityKind::Event,
            entity: entity("ns", "a"),
            if_match: Some("1".into()),
            force: false,
        }];
        let source = StoreError::EtagMismatch {
            expected: "1".into(),
            found: "2".into(),
        };
        assert_eq!(
            AtlasServiceImpl::batch_mutate_failure_code(&mutations, 0, &source),
            "STALE_PRECONDITION"
        );
    }

    #[test]
    fn not_found_on_an_unconditional_put_is_entity_not_found() {
        let mutations = vec![MutationOp::Put {
            kind: pb::EntityKind::Event,
            entity: entity("ns", "a"),
            if_match: None,
            force: false,
        }];
        assert_eq!(
            AtlasServiceImpl::batch_mutate_failure_code(&mutations, 0, &StoreError::NotFound),
            "ENTITY_NOT_FOUND"
        );
    }

    #[test]
    fn not_found_on_a_planned_put_is_stale_precondition_not_entity_not_found() {
        // A Put with `if_match` means the caller planned against a specific
        // revision; the entity vanishing since then is the same refusal as
        // an etag mismatch, not a plain "it never existed".
        let mutations = vec![MutationOp::Put {
            kind: pb::EntityKind::Event,
            entity: entity("ns", "a"),
            if_match: Some("1".into()),
            force: false,
        }];
        assert_eq!(
            AtlasServiceImpl::batch_mutate_failure_code(&mutations, 0, &StoreError::NotFound),
            "STALE_PRECONDITION"
        );
    }

    #[test]
    fn invalid_argument_is_invalid_op() {
        let mutations = vec![MutationOp::Create {
            kind: pb::EntityKind::Event,
            entity: entity("ns", "a"),
        }];
        let source = StoreError::InvalidArgument("bad field".into());
        assert_eq!(
            AtlasServiceImpl::batch_mutate_failure_code(&mutations, 0, &source),
            "INVALID_OP"
        );
    }

    #[test]
    fn backend_error_falls_back_to_batch_op_failed() {
        let mutations = vec![MutationOp::Create {
            kind: pb::EntityKind::Event,
            entity: entity("ns", "a"),
        }];
        let source = StoreError::Backend("nats down".into());
        assert_eq!(
            AtlasServiceImpl::batch_mutate_failure_code(&mutations, 0, &source),
            "BATCH_OP_FAILED"
        );
    }
}

#[cfg(test)]
mod conflict_field_paths_property_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use proptest::prelude::*;
    use trogon_atlas_core::semantic_eq::semantically_equal;
    use trogon_atlas_proto as pb;

    use super::conflict_field_paths;

    fn bounded_text() -> impl Strategy<Value = String> {
        "[a-zA-Z0-9 _.-]{0,24}"
    }

    fn event_with(title: String, doc: String) -> pb::Entity {
        pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::Event(pb::Event {
                id: Some(pb::Id {
                    namespace: "ns".into(),
                    slug: "a".into(),
                    version: 1,
                }),
                title,
                doc,
                ..Default::default()
            })),
        }
    }

    /// Every reported path must address a point where `ours`/`theirs`
    /// actually differ: walk the path's dot segments (ignoring `[n]`
    /// index components, which this generator's flat entities never
    /// produce) down into the canonical JSON of each side, and assert the
    /// values found there are not equal.
    fn assert_paths_address_real_differences(
        paths: &[String],
        ours: &pb::Entity,
        theirs: &pb::Entity,
    ) {
        let ours_json = trogon_atlas_core::transcode::entity_json_value(ours).unwrap();
        let theirs_json = trogon_atlas_core::transcode::entity_json_value(theirs).unwrap();
        for path in paths {
            if path == "<root>" {
                assert_ne!(
                    ours_json, theirs_json,
                    "path {path:?} claims a root-level difference but json is equal"
                );
                continue;
            }
            let mut a = &ours_json;
            let mut b = &theirs_json;
            for segment in path.split('.') {
                // This generator only produces flat object fields, so a
                // bracketed array index never appears; strip defensively
                // in case future generators add array fields.
                let key = segment.split('[').next().unwrap_or(segment);
                a = a.get(key).unwrap_or(&serde_json::Value::Null);
                b = b.get(key).unwrap_or(&serde_json::Value::Null);
            }
            assert_ne!(a, b, "path {path:?} does not address an actual difference");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        /// Empty path list iff semantically equal, in both directions.
        #[test]
        fn empty_paths_iff_semantically_equal(
            title_a in bounded_text(),
            doc_a in bounded_text(),
            title_b in bounded_text(),
            doc_b in bounded_text(),
        ) {
            let ours = event_with(title_a, doc_a);
            let theirs = event_with(title_b, doc_b);
            let paths = conflict_field_paths(&ours, &theirs).unwrap();
            prop_assert_eq!(paths.is_empty(), semantically_equal(&ours, &theirs));
        }

        /// Every non-empty path list addresses at least one real
        /// difference point between the two entities.
        #[test]
        fn every_path_addresses_a_real_difference(
            title_a in bounded_text(),
            doc_a in bounded_text(),
            title_b in bounded_text(),
            doc_b in bounded_text(),
        ) {
            let ours = event_with(title_a, doc_a);
            let theirs = event_with(title_b, doc_b);
            let paths = conflict_field_paths(&ours, &theirs).unwrap();
            assert_paths_address_real_differences(&paths, &ours, &theirs);
        }

        /// Deterministic: calling twice on the same input yields the same
        /// output, in the same order.
        #[test]
        fn output_is_deterministic(
            title_a in bounded_text(),
            doc_a in bounded_text(),
            title_b in bounded_text(),
            doc_b in bounded_text(),
        ) {
            let ours = event_with(title_a, doc_a);
            let theirs = event_with(title_b, doc_b);
            let first = conflict_field_paths(&ours, &theirs).unwrap();
            let second = conflict_field_paths(&ours, &theirs).unwrap();
            prop_assert_eq!(first, second);
        }
    }
}

type SubdomainDomainMap = std::collections::HashMap<(String, String), (String, String)>;
type BcNamespaceDomainMap = std::collections::HashMap<String, (String, String)>;

/// Build maps needed to resolve namespace->domain relationships. Returns:
/// - `subdomain_domain`: (subdomain ns, slug) -> (domain ns, slug)
/// - `bc_domain`: BC namespace -> (domain ns, slug)
///
/// Used by `validate_project` and `list_entities_by_domain`.
/// Namespaces a domain scope reaches on the strategic chain: each domain's
/// own namespace and the namespace of every context realizing one of its
/// subdomains.
fn strategic_scope_namespaces(
    all: &[StoredEntity],
    domains: &std::collections::HashSet<(String, String)>,
) -> std::collections::BTreeSet<String> {
    let mut namespaces: std::collections::BTreeSet<String> =
        domains.iter().map(|(ns, _)| ns.clone()).collect();
    let subdomains: std::collections::HashSet<(&str, &str)> = all
        .iter()
        .filter_map(|se| match se.entity.kind.as_ref()? {
            pb::entity::Kind::Subdomain(sd) => {
                let did = sd.domain.as_ref()?.id.as_ref()?;
                let id = sd.id.as_ref()?;
                domains
                    .contains(&(did.namespace.clone(), did.slug.clone()))
                    .then_some((id.namespace.as_str(), id.slug.as_str()))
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
            .any(|rid| subdomains.contains(&(rid.namespace.as_str(), rid.slug.as_str())))
        {
            namespaces.insert(id.namespace.clone());
        }
    }
    namespaces
}

fn build_domain_maps(
    all: &[trogon_atlas_store::StoredEntity],
) -> (SubdomainDomainMap, BcNamespaceDomainMap) {
    let mut subdomain_domain: SubdomainDomainMap = std::collections::HashMap::new();
    for se in all {
        if let Some(pb::entity::Kind::Subdomain(s)) = se.entity.kind.as_ref() {
            if let (Some(id), Some(did)) =
                (s.id.as_ref(), s.domain.as_ref().and_then(|r| r.id.as_ref()))
            {
                subdomain_domain.insert(
                    (id.namespace.clone(), id.slug.clone()),
                    (did.namespace.clone(), did.slug.clone()),
                );
            }
        }
    }
    let mut bc_domain: BcNamespaceDomainMap = std::collections::HashMap::new();
    for se in all {
        if let Some(pb::entity::Kind::BoundedContext(bc)) = se.entity.kind.as_ref() {
            let Some(id) = bc.id.as_ref() else { continue };
            if let Some(sd_id) = bc.realizes.iter().find_map(|r| r.id.as_ref()) {
                if let Some(did) =
                    subdomain_domain.get(&(sd_id.namespace.clone(), sd_id.slug.clone()))
                {
                    bc_domain.insert(id.namespace.clone(), did.clone());
                }
            }
        }
    }
    (subdomain_domain, bc_domain)
}

/// Reject writes where a Domain's declared project lives in a different namespace.
///
/// Project identity follows the convention `project.id.slug == project.id.namespace`.
/// A Domain that declares a project in a different namespace than its own would create
/// an unresolvable cross-project association at the mutation boundary. Entity kinds
/// other than Domain carry no project field, so their project membership can only
/// be determined after write via the BC -> Subdomain -> Domain -> Project chain;
/// enforcement for those kinds is left to the validator (`DOMAIN_MISSING_PROJECT`,
/// `BC_PROJECT_COLLISION`, `PROJECT_SLUG_MISMATCH`).
#[allow(clippy::result_large_err)]
fn check_project_namespace_conflict(entity: &pb::Entity) -> Result<(), Status> {
    let Some(pb::entity::Kind::Domain(domain)) = entity.kind.as_ref() else {
        return Ok(());
    };
    let Some(domain_id) = domain.id.as_ref() else {
        return Ok(());
    };
    let Some(proj_ref) = domain.project.as_ref() else {
        return Ok(());
    };
    let Some(proj_id) = proj_ref.id.as_ref() else {
        return Ok(());
    };
    // Project identity: namespace IS the project (slug == namespace by convention).
    // A Domain whose project.id.namespace differs from its own namespace is
    // declaring a cross-namespace project association, which is not permitted.
    if !proj_id.namespace.is_empty() && proj_id.namespace != domain_id.namespace {
        return Err(Status::failed_precondition(format!(
            "domain {}/{} declares project in namespace '{}' which differs from the domain's own namespace '{}'; \
             a Domain must be owned by a Project whose namespace matches the Domain's namespace",
            domain_id.namespace, domain_id.slug, proj_id.namespace, domain_id.namespace,
        )));
    }
    Ok(())
}

/// Reject a BoundedContext whose slug differs from its namespace.
///
/// The other strategic rules only advise at write time (see `put_entity`),
/// so `CONTEXT_SLUG_MISMATCH` is the one that has to be enforced here to stop
/// a second context from landing in a namespace.
#[allow(clippy::result_large_err)]
fn check_context_slug(entity: &pb::Entity) -> Result<(), Status> {
    let Some(pb::entity::Kind::BoundedContext(bc)) = entity.kind.as_ref() else {
        return Ok(());
    };
    match validation::context_slug_mismatch(bc) {
        Some(issue) => Err(Status::invalid_argument(format!(
            "{}: {}",
            issue.code, issue.message
        ))),
        None => Ok(()),
    }
}

/// Classify an LLM error into a stable short reason code for client visibility.
/// Keeps internal error details server-side; only the category crosses the wire.
fn llm_fallback_reason(err: &anyhow::Error) -> &'static str {
    let msg = format!("{err:#}").to_lowercase();
    if msg.contains("timeout") || msg.contains("timed out") || msg.contains("deadline") {
        "llm_timeout"
    } else {
        "llm_error"
    }
}

/// Returns `true` when the `record`'s entity belongs to `closure_keys`.
///
/// `closure_keys` is a set of canonical ID strings of the form
/// `"<kind>:<namespace>/<slug>@<version>"` as produced by
/// `trogon_atlas_proto::canonical::id_string`. An entity whose kind or id is
/// unresolvable is considered outside all closures and returns `false`.
/// Delete records whose entity was a member at resolution time pass the filter;
/// the caller must not exclude them.
/// Whether a change record's entity is visible to this caller.
///
/// A record whose entity ref is malformed is dropped rather than passed
/// through: it cannot be attributed to an owner, and a caller bound to one
/// must not receive rows nobody can vouch for.
fn change_record_visible(record: &ChangeRecord, lens: &Lens) -> bool {
    if lens.is_unrestricted() {
        return true;
    }
    record
        .entity_ref
        .id
        .as_ref()
        .is_some_and(|id| lens.admits(&id.namespace))
}

pub fn record_in_scope_closure<S: std::hash::BuildHasher>(
    record: &ChangeRecord,
    closure_keys: &std::collections::HashSet<String, S>,
) -> bool {
    let Ok(kind) = pb::EntityKind::try_from(record.entity_ref.kind) else {
        return false;
    };
    if kind == pb::EntityKind::Unspecified {
        return false;
    }
    let Some(id) = record.entity_ref.id.as_ref() else {
        return false;
    };
    let key = trogon_atlas_proto::canonical::id_string(kind, id);
    closure_keys.contains(&key)
}

/// Resolves a list of `AnalysisScope` values to the union of their transitive
/// entity closures, returning the result as a set of canonical ID strings.
///
/// Each scope must have its `scope` oneof set to a concrete variant (`Slice`,
/// `Storyboard`, or `EventModel`) with a valid, non-empty `EntityRef.id`.
/// Returns `INVALID_ARGUMENT` for a missing or unset scope, consistent with
/// how `ExtractSubgraph` and neighbouring RPCs handle the same condition.
pub fn resolve_scope_closure(
    scopes: &[pb::AnalysisScope],
    all: &[StoredEntity],
    metrics: &ServerMetrics,
) -> Result<std::collections::HashSet<String>, Status> {
    let mut roots: Vec<pb::EntityRef> = Vec::with_capacity(scopes.len());
    for (i, scope) in scopes.iter().enumerate() {
        let field = format!("scopes[{i}]");
        let Some(
            pb::analysis_scope::Scope::Slice(root_ref)
            | pb::analysis_scope::Scope::Storyboard(root_ref)
            | pb::analysis_scope::Scope::EventModel(root_ref),
        ) = scope.scope.as_ref()
        else {
            return Err(Status::invalid_argument(format!(
                "{field}.scope is required"
            )));
        };
        let _ = kind_from_i32(root_ref.kind, &format!("{field}.kind"))?;
        let _ = require_id(root_ref.id.as_ref(), &field)?;
        roots.push(root_ref.clone());
    }
    let graph::Closure { entities, .. } =
        graph::closure(all, &roots, MAX_PROJECTION_ENTITIES, metrics)?;
    Ok(entities.into_keys().collect())
}

fn change_kind_to_proto(kind: ChangeKind) -> i32 {
    kind.to_proto()
}

/// Answer a retried `MergeBranch` from its receipt. `applied_count` is not
/// retained there, so it reads 0; the receipt's `changeset_id` is the proof
/// that the merge landed.
fn merge_replay(
    operation_id: &str,
    record: &trogon_atlas_store::OperationRecord,
) -> Result<Response<pb::MergeBranchResponse>, Status> {
    if record.status == OperationStatus::Rejected {
        return Err(operation_receipts::replay_rejected_status(record));
    }
    Ok(Response::new(pb::MergeBranchResponse {
        status: pb::merge_branch_response::Status::Applied as i32,
        operation_receipt: Some(operation_receipts::replay_receipt(operation_id, record)),
        ..Default::default()
    }))
}

fn changeset_to_proto(record: ChangesetRecord) -> pb::Changeset {
    let (approval, approval_bypass) = LandingApproval::to_proto(record.approval.as_ref());
    pb::Changeset {
        approval,
        approval_bypass,
        id: record.id,
        author: record.author,
        at: record.at,
        message: record.message,
        branch: record.branch.unwrap_or_default(),
        rpc: record.rpc,
        ops: record
            .ops
            .into_iter()
            .map(|op| pb::ChangesetOp {
                kind: change_kind_to_proto(op.kind),
                entity: Some(op.entity_ref),
            })
            .collect(),
        operation_id: record.operation_id.unwrap_or_default(),
        validation: record.validation.to_proto(),
    }
}

fn entity_revision_to_proto(record: EntityRevisionRecord) -> pb::EntityRevision {
    pb::EntityRevision {
        changeset_id: record.changeset_id,
        author: record.author,
        at: record.at,
        rpc: record.rpc,
        branch: record.branch.unwrap_or_default(),
        entity: Some(record.entity_ref),
        kind: change_kind_to_proto(record.kind),
        before: record.before,
        after: record.after,
    }
}

fn change_record_to_event(record: ChangeRecord) -> pb::ChangeEvent {
    let timestamp_micros = if let Some(timestamp) = parse_rfc3339(&record.at) {
        timestamp.unix_micros()
    } else {
        tracing::warn!(raw = %record.at, "change record timestamp could not be parsed as RFC 3339; using epoch 0");
        0
    };
    pb::ChangeEvent {
        kind: change_kind_to_proto(record.kind),
        entity: Some(record.entity_ref),
        at: record.at,
        token: record.seq.to_string(),
        timestamp_micros,
        changeset_id: record.changeset_id,
        author: record.author,
    }
}

fn change_matches_filter(record: &ChangeRecord, namespace: &str, kind: pb::EntityKind) -> bool {
    if kind != pb::EntityKind::Unspecified && record.entity_ref.kind != kind as i32 {
        return false;
    }
    if !namespace.is_empty() {
        match record.entity_ref.id.as_ref() {
            Some(id) if id.namespace == namespace => {}
            _ => return false,
        }
    }
    true
}

/// Decision for one `read_changes` page while filling a live-tail gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GapFillPageOutcome {
    /// No records remain in `(gap_start, live_seq)`: empty page, retention
    /// hole whose next durable seq is already `>= live_seq`, or only
    /// duplicate seqs at/below `gap_start`.
    Done,
    /// Emit records in `(gap_start, live_seq)` from this page. When
    /// `page_exhausted` is true the durable log has no further messages
    /// after this page, so the caller must stop after emitting.
    Emit {
        new_gap_start: u64,
        page_exhausted: bool,
    },
}

/// Classify a gap-fill page from its sequence numbers alone.
///
/// Critical invariant: when the next durable seq is already `>= live_seq`
/// (retention hole), this returns [`GapFillPageOutcome::Done`] instead of
/// asking the caller to retry the same `read_changes(gap_start, ...)`.
/// Retrying a full page of post-live records with a stuck cursor loops
/// forever.
fn gap_fill_page_outcome(
    page_seqs: impl IntoIterator<Item = u64>,
    gap_start: u64,
    live_seq: u64,
    page_capacity: usize,
    page_len: usize,
) -> GapFillPageOutcome {
    if page_len == 0 {
        return GapFillPageOutcome::Done;
    }
    let mut cursor = gap_start;
    let mut progressed = false;
    for seq in page_seqs {
        if seq <= cursor {
            continue;
        }
        if seq >= live_seq {
            break;
        }
        cursor = seq;
        progressed = true;
    }
    if !progressed {
        return GapFillPageOutcome::Done;
    }
    GapFillPageOutcome::Emit {
        new_gap_start: cursor,
        page_exhausted: page_len < page_capacity,
    }
}

/// Attempt to reserve a `StreamChanges` slot using a compare-exchange loop.
/// Returns `true` if the slot was reserved (counter incremented), `false` if
/// the cap was already reached. Extracted from `stream_changes` so the cap
/// enforcement logic can be tested without a live store or tonic request.
#[cfg(test)]
fn try_reserve_stream_slot(counter: &std::sync::atomic::AtomicUsize, cap: usize) -> bool {
    let mut current = counter.load(std::sync::atomic::Ordering::Relaxed);
    loop {
        if current >= cap {
            return false;
        }
        match counter.compare_exchange_weak(
            current,
            current + 1,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Relaxed,
        ) {
            Ok(_) => return true,
            Err(actual) => current = actual,
        }
    }
}

#[cfg(test)]
mod subscriber_cap_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn reserves_up_to_cap() {
        let counter = AtomicUsize::new(0);
        for _ in 0..3 {
            assert!(try_reserve_stream_slot(&counter, 3));
        }
        assert_eq!(counter.load(std::sync::atomic::Ordering::Relaxed), 3);
    }

    #[test]
    fn rejects_at_cap() {
        let counter = AtomicUsize::new(3);
        assert!(!try_reserve_stream_slot(&counter, 3));
        assert_eq!(counter.load(std::sync::atomic::Ordering::Relaxed), 3);
    }

    #[test]
    fn rejects_above_cap() {
        let counter = AtomicUsize::new(10);
        assert!(!try_reserve_stream_slot(&counter, 3));
    }

    #[test]
    fn zero_cap_always_rejects() {
        let counter = AtomicUsize::new(0);
        assert!(!try_reserve_stream_slot(&counter, 0));
    }

    #[test]
    fn guard_decrements_on_drop() {
        let counter = Arc::new(AtomicUsize::new(1));
        {
            let _guard = StreamChangesGuard(counter.clone());
        }
        assert_eq!(counter.load(std::sync::atomic::Ordering::Relaxed), 0);
    }
}

#[cfg(test)]
mod gap_fill_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{gap_fill_page_outcome, GapFillPageOutcome};

    #[test]
    fn empty_page_is_done() {
        assert_eq!(
            gap_fill_page_outcome(std::iter::empty(), 5, 10, 256, 0),
            GapFillPageOutcome::Done
        );
    }

    #[test]
    fn retention_hole_full_page_is_done_not_retry() {
        // PROVE: old loop `continue`d every seq >= live_seq without advancing
        // gap_start. A full page of post-live seqs would spin forever.
        let page: Vec<u64> = (10..266).collect();
        assert_eq!(
            gap_fill_page_outcome(page.iter().copied(), 5, 10, 256, 256),
            GapFillPageOutcome::Done,
            "a full page whose first durable seq is already >= live must stop"
        );
    }

    #[test]
    fn contiguous_gap_emits_and_continues() {
        let page: Vec<u64> = (6..=261).collect();
        assert_eq!(
            gap_fill_page_outcome(page.iter().copied(), 5, 1000, 256, 256),
            GapFillPageOutcome::Emit {
                new_gap_start: 261,
                page_exhausted: false,
            }
        );
    }

    #[test]
    fn short_page_marks_exhausted() {
        let page: Vec<u64> = vec![6, 7, 8];
        assert_eq!(
            gap_fill_page_outcome(page.iter().copied(), 5, 100, 256, 3),
            GapFillPageOutcome::Emit {
                new_gap_start: 8,
                page_exhausted: true,
            }
        );
    }

    #[test]
    fn stops_classifying_at_live_seq() {
        let page: Vec<u64> = vec![6, 7, 10, 11];
        assert_eq!(
            gap_fill_page_outcome(page.iter().copied(), 5, 10, 256, 4),
            GapFillPageOutcome::Emit {
                new_gap_start: 7,
                page_exhausted: true,
            }
        );
    }
}

#[cfg(test)]
mod page_token_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn roundtrip() {
        for offset in [0_usize, 1, 100, 9999, usize::MAX / 2] {
            let token = encode_page_token(offset);
            assert!(token.starts_with(PAGE_TOKEN_PREFIX));
            assert_eq!(parse_page_token(&token).unwrap(), offset);
        }
    }

    #[test]
    fn empty_token_is_zero_offset() {
        assert_eq!(parse_page_token("").unwrap(), 0);
    }

    #[test]
    fn rejects_legacy_bare_integer() {
        assert!(parse_page_token("42").is_err());
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_page_token("not-a-token").is_err());
        assert!(parse_page_token("v1.offset.!!!").is_err());
    }
}

#[cfg(test)]
mod lifecycle_filter_tests {
    use super::passes_lifecycle_filter;

    #[test]
    fn both_empty_passes_all() {
        assert!(passes_lifecycle_filter("draft", &[], &[]));
        assert!(passes_lifecycle_filter("", &[], &[]));
        assert!(passes_lifecycle_filter("accepted", &[], &[]));
    }

    #[test]
    fn status_in_matches_present_status() {
        let status_in = vec!["draft".to_string(), "proposed".to_string()];
        assert!(passes_lifecycle_filter("draft", &status_in, &[]));
        assert!(passes_lifecycle_filter("proposed", &status_in, &[]));
        assert!(!passes_lifecycle_filter("accepted", &status_in, &[]));
        assert!(!passes_lifecycle_filter("", &status_in, &[]));
    }

    #[test]
    fn status_in_with_empty_string_matches_no_annotation() {
        let status_in = vec![String::new()];
        assert!(passes_lifecycle_filter("", &status_in, &[]));
        assert!(!passes_lifecycle_filter("draft", &status_in, &[]));
    }

    #[test]
    fn status_not_in_excludes_listed() {
        let not_in = vec!["draft".to_string(), "proposed".to_string()];
        assert!(!passes_lifecycle_filter("draft", &[], &not_in));
        assert!(!passes_lifecycle_filter("proposed", &[], &not_in));
        assert!(passes_lifecycle_filter("accepted", &[], &not_in));
        assert!(passes_lifecycle_filter("", &[], &not_in));
    }

    #[test]
    fn both_filters_compose_as_and() {
        let status_in = vec!["draft".to_string(), "accepted".to_string()];
        let not_in = vec!["draft".to_string()];
        // accepted passes status_in and is not in not_in: passes
        assert!(passes_lifecycle_filter("accepted", &status_in, &not_in));
        // draft passes status_in but is in not_in: rejected
        assert!(!passes_lifecycle_filter("draft", &status_in, &not_in));
        // proposed fails status_in: rejected
        assert!(!passes_lifecycle_filter("proposed", &status_in, &not_in));
    }

    #[test]
    fn filter_is_case_insensitive() {
        let not_in = vec!["Draft".to_string()];
        assert!(!passes_lifecycle_filter("draft", &[], &not_in));
        let status_in = vec!["ACCEPTED".to_string()];
        assert!(passes_lifecycle_filter("accepted", &status_in, &[]));
    }
}

fn connection_state_equal(left: &pb::Entity, right: &pb::Entity) -> bool {
    trogon_atlas_core::semantically_equal(left, right)
        && left.system.as_ref().map(|system| &system.uid)
            == right.system.as_ref().map(|system| &system.uid)
}

mod dry_run {
    use std::collections::HashMap;

    use trogon_atlas_proto as pb;
    use trogon_atlas_store::{
        error::{StoreError, StoreResult},
        refs as r,
        store::{MutationOp, MutationOutcome},
        StoredEntity,
    };

    type OverlayKey = (i32, pb::IdKey);

    pub struct Overlay {
        map: HashMap<OverlayKey, pb::Entity>,
    }

    impl Overlay {
        pub fn from_snapshot(snapshot: &[StoredEntity]) -> Self {
            let mut map = HashMap::new();
            for se in snapshot {
                let (Some(k), Some(id)) = (r::entity_kind(&se.entity), r::entity_id(&se.entity))
                else {
                    continue;
                };
                map.insert((k as i32, pb::IdKey::new(id)), se.entity.clone());
            }
            Self { map }
        }

        pub fn batch_apply(mut self, ops: &[MutationOp]) -> StoreResult<Vec<MutationOutcome>> {
            let mut outcomes: Vec<MutationOutcome> = Vec::with_capacity(ops.len());
            for (i, op) in ops.iter().enumerate() {
                match op {
                    MutationOp::Create { kind, entity } => {
                        let id = r::entity_id(entity).cloned().ok_or_else(|| {
                            StoreError::BatchFailed {
                                index: i,
                                source: Box::new(StoreError::InvalidArgument(
                                    "entity.id is required".into(),
                                )),
                            }
                        })?;
                        let key: OverlayKey = (*kind as i32, pb::IdKey::new(&id));
                        if self.map.contains_key(&key) {
                            return Err(StoreError::BatchFailed {
                                index: i,
                                source: Box::new(StoreError::AlreadyExists),
                            });
                        }
                        let prepared =
                            trogon_atlas_core::connection_persistence::prepare_entity(None, entity)
                                .map_err(|error| StoreError::BatchFailed {
                                    index: i,
                                    source: Box::new(StoreError::InvalidArgument(
                                        error.to_string(),
                                    )),
                                })?;
                        self.map.insert(key, prepared.clone());
                        outcomes.push(MutationOutcome::Wrote {
                            etag: "dry-run".into(),
                            entity: prepared,
                        });
                    }
                    MutationOp::Put { kind, entity, .. } => {
                        let id = r::entity_id(entity).cloned().ok_or_else(|| {
                            StoreError::BatchFailed {
                                index: i,
                                source: Box::new(StoreError::InvalidArgument(
                                    "entity.id is required".into(),
                                )),
                            }
                        })?;
                        let key: OverlayKey = (*kind as i32, pb::IdKey::new(&id));
                        let prepared = trogon_atlas_core::connection_persistence::prepare_entity(
                            self.map.get(&key),
                            entity,
                        )
                        .map_err(|error| StoreError::BatchFailed {
                            index: i,
                            source: Box::new(StoreError::InvalidArgument(error.to_string())),
                        })?;
                        self.map.insert(key, prepared.clone());
                        outcomes.push(MutationOutcome::Wrote {
                            etag: "dry-run".into(),
                            entity: prepared,
                        });
                    }
                    MutationOp::Delete { kind, id, .. } => {
                        let key: OverlayKey = (*kind as i32, pb::IdKey::new(id));
                        if self.map.remove(&key).is_none() {
                            return Err(StoreError::BatchFailed {
                                index: i,
                                source: Box::new(StoreError::NotFound),
                            });
                        }
                        outcomes.push(MutationOutcome::Deleted);
                    }
                }
            }
            Ok(outcomes)
        }
    }

    pub fn apply_landing(
        snapshot: &[StoredEntity],
        ops: &[trogon_atlas_store::store::BranchLandOp],
    ) -> StoreResult<Vec<MutationOutcome>> {
        use trogon_atlas_store::store::BranchLandOp;
        let mut overlay = Overlay::from_snapshot(snapshot);
        ops.iter()
            .enumerate()
            .map(|(index, op)| {
                let result = (|| match op {
                    BranchLandOp::Put {
                        kind, base, ours, ..
                    } => {
                        let id = r::entity_id(ours).ok_or_else(|| {
                            StoreError::InvalidArgument("entity.id is required".into())
                        })?;
                        let key = (*kind as i32, pb::IdKey::new(id));
                        let entity = trogon_atlas_core::connection_persistence::prepare_landing(
                            base.as_deref(),
                            overlay.map.get(&key),
                            ours,
                        )
                        .map_err(|error| StoreError::InvalidArgument(error.to_string()))?;
                        overlay.map.insert(key, entity.clone());
                        Ok(MutationOutcome::Wrote {
                            etag: "dry-run".into(),
                            entity,
                        })
                    }
                    BranchLandOp::Delete {
                        kind,
                        id,
                        expected_baseline_etag,
                    } => {
                        let key = (*kind as i32, pb::IdKey::new(id));
                        if overlay.map.remove(&key).is_none() && expected_baseline_etag.is_empty() {
                            return Err(StoreError::NotFound);
                        }
                        Ok(MutationOutcome::Deleted)
                    }
                })();
                result.map_err(|source| StoreError::BatchFailed {
                    index,
                    source: Box::new(source),
                })
            })
            .collect()
    }

    pub fn apply(
        snapshot: &[StoredEntity],
        ops: &[MutationOp],
    ) -> StoreResult<Vec<MutationOutcome>> {
        Overlay::from_snapshot(snapshot).batch_apply(ops)
    }
}

#[cfg(test)]
mod scope_filter_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::collections::HashSet;

    use trogon_atlas_proto as pb;
    use trogon_atlas_store::{store::ChangeRecord, ChangeKind, StoredEntity};

    use super::{record_in_scope_closure, resolve_scope_closure};
    use crate::metrics::ServerMetrics;

    fn make_id(ns: &str, slug: &str) -> pb::Id {
        pb::Id {
            namespace: ns.into(),
            slug: slug.into(),
            version: 1,
        }
    }

    fn make_entity_ref(kind: pb::EntityKind, ns: &str, slug: &str) -> pb::EntityRef {
        pb::EntityRef {
            kind: kind as i32,
            id: Some(make_id(ns, slug)),
        }
    }

    fn make_change_record(
        kind: ChangeKind,
        entity_kind: pb::EntityKind,
        ns: &str,
        slug: &str,
    ) -> ChangeRecord {
        ChangeRecord {
            seq: 1,
            kind,
            entity_ref: make_entity_ref(entity_kind, ns, slug),
            at: "2024-01-01T00:00:00Z".into(),
            changeset_id: String::new(),
            author: String::new(),
        }
    }

    fn closure_from_refs(refs: &[pb::EntityRef]) -> HashSet<String> {
        refs.iter()
            .filter_map(|r| {
                let id = r.id.as_ref()?;
                let k = pb::EntityKind::try_from(r.kind).ok()?;
                if k == pb::EntityKind::Unspecified {
                    return None;
                }
                Some(trogon_atlas_proto::canonical::id_string(k, id))
            })
            .collect()
    }

    #[test]
    fn matching_entity_passes_filter() {
        let closure =
            closure_from_refs(&[make_entity_ref(pb::EntityKind::Event, "orders", "placed")]);
        let record = make_change_record(ChangeKind::Put, pb::EntityKind::Event, "orders", "placed");
        assert!(record_in_scope_closure(&record, &closure));
    }

    #[test]
    fn non_member_entity_is_filtered() {
        let closure =
            closure_from_refs(&[make_entity_ref(pb::EntityKind::Event, "orders", "placed")]);
        let record = make_change_record(
            ChangeKind::Put,
            pb::EntityKind::Event,
            "orders",
            "cancelled",
        );
        assert!(!record_in_scope_closure(&record, &closure));
    }

    #[test]
    fn delete_record_for_member_passes_filter() {
        let closure =
            closure_from_refs(&[make_entity_ref(pb::EntityKind::Command, "orders", "place")]);
        let record = make_change_record(
            ChangeKind::Delete,
            pb::EntityKind::Command,
            "orders",
            "place",
        );
        assert!(record_in_scope_closure(&record, &closure));
    }

    #[test]
    fn empty_closure_filters_everything() {
        let closure: HashSet<String> = HashSet::new();
        let record = make_change_record(ChangeKind::Put, pb::EntityKind::Event, "orders", "placed");
        assert!(!record_in_scope_closure(&record, &closure));
    }

    #[test]
    fn resolve_scope_closure_returns_root_when_no_outbound_refs() {
        let root = make_entity_ref(pb::EntityKind::Event, "orders", "placed");
        let stored = StoredEntity {
            entity: pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Event(pb::Event {
                    id: Some(make_id("orders", "placed")),
                    title: "placed".into(),
                    ..Default::default()
                })),
            },
            etag: String::new(),
        };
        let all = vec![stored];
        let scope = pb::AnalysisScope {
            scope: Some(pb::analysis_scope::Scope::Slice(root)),
        };
        let keys = resolve_scope_closure(&[scope], &all, &ServerMetrics::default()).unwrap();
        let expected_key = trogon_atlas_proto::canonical::id_string(
            pb::EntityKind::Event,
            &make_id("orders", "placed"),
        );
        assert!(
            keys.contains(&expected_key),
            "root must be in closure: {keys:?}"
        );
    }

    #[test]
    fn resolve_scope_closure_rejects_unset_scope_oneof() {
        let scope = pb::AnalysisScope { scope: None };
        let result = resolve_scope_closure(&[scope], &[], &ServerMetrics::default());
        assert!(
            result.is_err(),
            "unset scope oneof must be INVALID_ARGUMENT"
        );
        let status = result.unwrap_err();
        assert_eq!(status.code(), tonic::Code::InvalidArgument);
    }

    #[test]
    fn empty_scopes_list_produces_empty_closure_keys() {
        let keys = resolve_scope_closure(&[], &[], &ServerMetrics::default()).unwrap();
        assert!(keys.is_empty());
    }
}

#[cfg(test)]
mod owner_view_tests {
    use super::*;

    #[test]
    fn a_view_filtered_from_another_baseline_is_not_served() {
        let filtered_from = Arc::new(Vec::new());
        let newer_load = Arc::new(Vec::new());
        let view = OwnerView {
            lens: Lens::Everything,
            source: filtered_from.clone(),
            entities: Arc::new(Vec::new()),
        };

        assert!(view.serves(&Lens::Everything, &filtered_from).is_some());
        assert!(view.serves(&Lens::Everything, &newer_load).is_none());
    }
}
