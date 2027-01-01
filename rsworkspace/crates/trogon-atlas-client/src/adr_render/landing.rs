//! Approving records by merging a pull request. The author renders a draft
//! together with an approval request, a check on the pull request proves that
//! the files are what the request would land, and after the merge the same
//! command lands it.
//!
//! What is left to do is read from the repository and from Atlas every time.
//! A run that failed or never happened is repeated by the next one.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use serde::Serialize;
use trogon_atlas_core::{fingerprint::entity_fingerprint, landing::landing_digest, ContentHash};
use trogon_atlas_proto::{self as pb, merge_branch_response::Status};

use super::{
    catalog::{exact, unlimited},
    files::{destination, folders_in, sync, FileOutcome, Mode, Report},
    render_records, ApprovalRequest, Catalog, Layout, RenderedRecord,
};
use crate::{
    apply::{approval_entity, format_issue},
    branch::{diff_branch, list_branches, merge_branch, ApprovalClaim, MergeOptions},
    client::Client,
    compat::{ensure_can_mutate, MutationIntent},
};

/// The most the server returns.
const LANDINGS_PER_PAGE: i32 = 500;

/// A draft that landed, or that would on a dry run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Landing {
    pub branch: String,
    pub digest: String,
    pub records: Vec<String>,
    /// How many entities land, including the ones no file shows.
    pub entities: u32,
}

/// A request that cannot land, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refusal {
    pub branch: String,
    pub records: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Revision {
    pub record_id: String,
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LandReport {
    pub dry_run: bool,
    pub landings: Vec<Landing>,
    pub refusals: Vec<Refusal>,
    /// The revision in force of every record, for tagging the commit.
    pub revisions: Vec<Revision>,
    /// What no landing explains.
    pub files: Vec<FileOutcome>,
    pub not_loaded: Vec<String>,
    /// Whether the repository is what Atlas holds, or will hold after the
    /// landings of a dry run.
    pub matches: bool,
}

impl LandReport {
    pub fn render_text(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let verb = if self.dry_run { "would land" } else { "landed" };
        for landing in &self.landings {
            let _ = writeln!(
                out,
                "{verb}: {} for {} ({} entities)",
                landing.branch,
                landing.records.join(", "),
                landing.entities
            );
        }
        for refusal in &self.refusals {
            let _ = writeln!(
                out,
                "cannot land: {} for {}: {}",
                refusal.branch,
                refusal.records.join(", "),
                refusal.reason
            );
        }
        let files = Report {
            records: self.revisions.len(),
            files: self.files.clone(),
            not_loaded: self.not_loaded.clone(),
            matches: self.matches,
        };
        out.push_str(&files.render_text());
        out
    }
}

/// The request that belongs next to a rendered draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Requested {
    #[serde(flatten)]
    request: ApprovalRequest,
    pub records: Vec<String>,
}

impl Requested {
    /// The file to put next to each changed record, by its path in the
    /// repository.
    pub fn files(&self, layout: &Layout) -> BTreeMap<String, String> {
        self.records
            .iter()
            .map(|id| {
                (
                    ApprovalRequest::file_in(&layout.folder(id)),
                    self.request.render(),
                )
            })
            .collect()
    }

    fn folders(&self, repository: &Path, layout: &Layout) -> Result<Vec<PathBuf>> {
        let directory = destination(repository, layout)?;
        Ok(self.records.iter().map(|id| directory.join(id)).collect())
    }

    /// Put the request into the folder of every record it changes.
    pub fn write(&self, repository: &Path, layout: &Layout) -> Result<()> {
        self.folders(repository, layout)?
            .iter()
            .try_for_each(|folder| self.request.write(folder))
    }
}

/// The log in one view of Atlas, compared with the repository.
struct View {
    catalog: Catalog,
    records: Vec<RenderedRecord>,
    report: Report,
}

impl View {
    async fn read(client: &Client, layout: &Layout, repository: &Path) -> Result<Self> {
        let catalog = super::fetch(client, layout).await?;
        let records = render_records(layout, &catalog)?;
        let report = sync(repository, layout, &records, Mode::Check)?;
        Ok(Self {
            catalog,
            records,
            report,
        })
    }
}

/// What a branch would land, or why it cannot.
async fn preview(
    client: &mut Client,
    branch: &str,
) -> Result<std::result::Result<(pb::LandingApproval, u32), String>> {
    let options = MergeOptions {
        dry_run: true,
        ..Default::default()
    };
    ensure_can_mutate(
        client,
        MutationIntent {
            validate_only: true,
            ..Default::default()
        },
    )
    .await?;
    let landing = merge_branch(client, branch, options, None).await?;
    Ok(match landing.status() {
        Status::Validated => landing
            .approval
            .map(|approval| (approval, landing.applied_count))
            .ok_or_else(|| "it lands nothing that needs an approver".to_string()),
        _ => Err(refusal(&landing)),
    })
}

fn refusal(landing: &pb::MergeBranchResponse) -> String {
    if landing.status() == Status::Conflicts {
        return "it conflicts with what is in Atlas now; update the branch and render it again"
            .to_string();
    }
    let issues: Vec<String> = landing.validation.iter().map(format_issue).collect();
    format!("Atlas refuses it: {}", issues.join("; "))
}

/// The records a landing changes. Everything that needs an approver must
/// belong to one, because nobody can approve what the files do not show.
fn records_of(
    records: &[RenderedRecord],
    approval: &pb::LandingApproval,
) -> std::result::Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    for entity in &approval.entities {
        let mut owners = records
            .iter()
            .filter(|record| record.entities.contains(entity))
            .peekable();
        if owners.peek().is_none() {
            return Err(format!(
                "it lands {}, which no record of this log shows",
                approval_entity(entity)
            ));
        }
        found.extend(owners.map(|record| record.record_id.clone()));
    }
    Ok(found)
}

/// What approving a draft takes. `records` is the draft as it was rendered.
pub async fn approval_of(
    client: &mut Client,
    branch: &str,
    records: &[RenderedRecord],
) -> Result<Requested> {
    let refused = |reason: String| {
        crate::failure::invalid_input(format!("{branch} cannot be approved: {reason}"))
    };
    let (approval, _) = preview(client, branch).await?.map_err(refused)?;
    let changed = records_of(records, &approval).map_err(refused)?;
    Ok(Requested {
        request: ApprovalRequest::new(branch, &approval.digest)?,
        records: changed.into_iter().collect(),
    })
}

/// [`approval_of`], refused when the repository has no room for the files.
pub async fn request_approval(
    client: &mut Client,
    repository: &Path,
    layout: &Layout,
    branch: &str,
    records: &[RenderedRecord],
) -> Result<Requested> {
    let requested = approval_of(client, branch, records).await?;
    for folder in requested.folders(repository, layout)? {
        ApprovalRequest::path(&folder)?;
    }
    Ok(requested)
}

/// Land every request in the repository that has not landed yet. `connect`
/// opens a client on a branch, or on baseline without one.
///
/// A request stays in the repository after it landed, when its branch is gone
/// or holds the next draft. Only Atlas can tell that apart from a request that
/// never landed: two drafts can render the same files and still differ.
pub async fn land<C>(
    connect: C,
    repository: &Path,
    layout: &Layout,
    dry_run: bool,
) -> Result<LandReport>
where
    C: AsyncFn(Option<String>) -> Result<Client>,
{
    let mut baseline = unlimited(connect(None).await?);
    let mut now = View::read(&baseline, layout, repository).await?;
    let branches: BTreeSet<String> = list_branches(&mut baseline)
        .await?
        .into_iter()
        .map(|branch| branch.name)
        .collect();

    let mut landings = Vec::new();
    let mut refusals = Vec::new();
    for (request, records) in requests(repository, layout)? {
        let outcome = if branches.contains(&request.branch) {
            attempt(
                &connect,
                &mut baseline,
                repository,
                layout,
                &request,
                &records,
                dry_run,
            )
            .await
            .or_else(refused_by_atlas)?
        } else {
            Err("the branch is gone".to_string())
        };
        let records = records.into_iter().collect();
        match outcome {
            Ok(entities) => landings.push(Landing {
                branch: request.branch,
                digest: request.digest.to_hex(),
                records,
                entities,
            }),
            Err(reason) => refusals.push((
                request.digest,
                Refusal {
                    branch: request.branch,
                    records,
                    reason,
                },
            )),
        }
    }
    let unsettled = refusals.iter().map(|(digest, _)| *digest).collect();
    let landed_before = landed_before(&mut baseline, &now, unsettled).await?;
    let refusals: Vec<Refusal> = refusals
        .into_iter()
        .filter(|(digest, _)| !landed_before.contains(digest))
        .map(|(_, refusal)| refusal)
        .collect();

    if !dry_run && !landings.is_empty() {
        now = View::read(&baseline, layout, repository).await?;
    }
    let explained: Vec<&FileOutcome> = landings
        .iter()
        .filter(|_| dry_run)
        .flat_map(|landing| &landing.records)
        .flat_map(|id| now.report.of_record(layout, id))
        .collect();
    let files: Vec<FileOutcome> = now
        .report
        .files
        .iter()
        .filter(|file| !explained.contains(file))
        .cloned()
        .collect();
    Ok(LandReport {
        dry_run,
        matches: refusals.is_empty() && files.is_empty(),
        landings,
        refusals,
        revisions: now
            .records
            .iter()
            .map(|record| Revision {
                record_id: record.record_id.clone(),
                revision: record.revision,
            })
            .collect(),
        files,
        not_loaded: now.report.not_loaded,
    })
}

/// Atlas saying no to one request does not stop the others.
fn refused_by_atlas(error: anyhow::Error) -> Result<std::result::Result<u32, String>> {
    use tonic::Code::{Aborted, FailedPrecondition, NotFound, PermissionDenied};
    let status = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<tonic::Status>())
        .filter(|status| {
            matches!(
                status.code(),
                Aborted | FailedPrecondition | NotFound | PermissionDenied
            )
        });
    match status {
        Some(status) => Ok(Err(status.message().to_string())),
        None => Err(error),
    }
}

/// Which of these digests Atlas has a landing for, approved or not. Landings
/// are read newest first, only as far back as the oldest one needed.
async fn landed_before(
    client: &mut Client,
    now: &View,
    wanted: BTreeSet<ContentHash>,
) -> Result<BTreeSet<ContentHash>> {
    let namespaces: BTreeSet<&str> = now
        .records
        .iter()
        .flat_map(|record| &record.entities)
        .filter_map(|entity| Some(entity.id.as_ref()?.namespace.as_str()))
        .collect();
    let mut found = BTreeSet::new();
    for namespace in namespaces {
        let mut page_token = String::new();
        while found.len() < wanted.len() {
            let page = client
                .list_changesets(pb::ListChangesetsRequest {
                    page_token,
                    page_size: LANDINGS_PER_PAGE,
                    branch: String::new(),
                    namespace: namespace.to_string(),
                })
                .await
                .context("ListChangesets failed")?
                .into_inner();
            found.extend(
                page.changesets
                    .iter()
                    .filter_map(landed_digest)
                    .filter(|digest| wanted.contains(digest)),
            );
            if page.next_page_token.is_empty() {
                break;
            }
            page_token = page.next_page_token;
        }
    }
    Ok(found)
}

fn landed_digest(changeset: &pb::Changeset) -> Option<ContentHash> {
    let approved = changeset.approval.as_ref().map(|landing| &landing.digest);
    let bypassed = changeset
        .approval_bypass
        .as_ref()
        .map(|landing| &landing.digest);
    approved.or(bypassed)?.parse().ok()
}

/// Every request in the repository with the records that carry it.
fn requests(
    repository: &Path,
    layout: &Layout,
) -> Result<BTreeMap<ApprovalRequest, BTreeSet<String>>> {
    let directory = destination(repository, layout)?;
    let mut found: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for record_id in folders_in(&directory)? {
        if let Some(request) = ApprovalRequest::read(&directory.join(&record_id))? {
            found.entry(request).or_default().insert(record_id);
        }
    }
    Ok(found)
}

/// Land one request, or say why it cannot. Returns how many entities land.
async fn attempt<C>(
    connect: &C,
    baseline: &mut Client,
    repository: &Path,
    layout: &Layout,
    request: &ApprovalRequest,
    records: &BTreeSet<String>,
    dry_run: bool,
) -> Result<std::result::Result<u32, String>>
where
    C: AsyncFn(Option<String>) -> Result<Client>,
{
    let (approval, entities) = match preview(baseline, &request.branch).await? {
        Ok(preview) => preview,
        Err(reason) => return Ok(Err(reason)),
    };
    if approval.digest != request.digest.to_hex() {
        return Ok(Err(
            "the branch changed after the request was written; render it again".to_string(),
        ));
    }
    let draft = connect(Some(request.branch.clone())).await?;
    let draft = View::read(&draft, layout, repository).await?;
    let changed = match records_of(&draft.records, &approval) {
        Ok(changed) => changed,
        Err(reason) => return Ok(Err(reason)),
    };
    let unshown: Vec<&str> = changed.difference(records).map(String::as_str).collect();
    if !unshown.is_empty() {
        return Ok(Err(format!(
            "it also changes {}, which carries no request for it",
            unshown.join(", ")
        )));
    }
    let shown: Vec<pb::EntityRef> = draft
        .records
        .iter()
        .filter(|record| records.contains(&record.record_id))
        .flat_map(|record| record.entities.clone())
        .collect();
    let held = Catalog::from_entities(exact(baseline, &shown).await?);
    let landing = diff_branch(baseline, &request.branch).await?;
    if !is_approved_content(&draft.catalog, &shown, &held, &landing, request.digest)? {
        return Ok(Err(
            "the branch changed while it was read; run this again".to_string()
        ));
    }
    let edited: Vec<&str> = records
        .iter()
        .flat_map(|id| draft.report.of_record(layout, id))
        .map(|file| file.path.as_str())
        .collect();
    if !edited.is_empty() {
        return Ok(Err(format!(
            "the files are not what it renders: {}",
            edited.join(", ")
        )));
    }
    if dry_run {
        return Ok(Ok(entities));
    }
    let options = MergeOptions {
        approval: Some(ApprovalClaim::Approve {
            digest: request.digest,
        }),
        ..Default::default()
    };
    let landed = merge_branch(baseline, &request.branch, options, None).await?;
    Ok(match landed.status() {
        Status::Applied => Ok(landed.applied_count),
        _ => Err(refusal(&landed)),
    })
}

/// Whether the files were compared with exactly what Atlas holds after the
/// request lands. The draft is read in several requests and its branch can
/// change between them, so the digest is worked out again from what lands.
/// Everything the files come from must be that content, or what baseline holds
/// when it does not land.
pub(super) fn is_approved_content(
    read: &Catalog,
    shown: &[pb::EntityRef],
    held: &Catalog,
    landing: &[pb::BranchDiffEntry],
    approved: ContentHash,
) -> Result<bool> {
    use pb::branch_diff_entry::Status::{Added, Changed, Deleted};
    let mut lands = Vec::new();
    for entry in landing {
        let Some(reference) = &entry.r#ref else {
            continue;
        };
        let Some(id) = &reference.id else { continue };
        match entry.status() {
            Added | Changed => lands.push((reference.kind(), id, entry.ours.as_ref())),
            Deleted if entry.theirs.is_some() => lands.push((reference.kind(), id, None)),
            _ => {}
        }
    }
    for reference in shown {
        let after = lands
            .iter()
            .find(|(kind, id, _)| *kind == reference.kind() && Some(*id) == reference.id.as_ref())
            .map_or_else(|| held.entity(reference), |(.., entity)| *entity);
        let (Some(after), Some(read)) = (after, read.entity(reference)) else {
            return Ok(false);
        };
        if entity_fingerprint(after)? != entity_fingerprint(read)? {
            return Ok(false);
        }
    }
    Ok(landing_digest(lands)? == approved)
}
