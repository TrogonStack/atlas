use std::{
    collections::BTreeMap,
    fmt::{self, Write as _},
    io::IsTerminal as _,
    num::NonZeroU64,
};

use anyhow::{ensure, Context as _, Result};
use clap::{Args, Subcommand};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trogon_atlas_client::{
    apply, branch,
    client::Client,
    failure::{Failure, FailureCategory},
};
use trogon_atlas_core::{is_safe_id_component, ContentHash, SNAPSHOT_IDENTITY_VERSION};
use trogon_atlas_proto as pb;

use self::github::{Document, Oid, PullRequest, Revision};

mod board;
mod board_data;
mod github;
mod report;

// DiffBranch returns all entity bodies in one response. Match the server's
// default response budget without changing the CLI's global request limits.
const MAX_MODEL_RESPONSE_BYTES: usize = 36 * 1024 * 1024;

#[derive(Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub(super) enum PublishRecovery {
    NotSent,
    Unknown {
        repository_id: NonZeroU64,
        pull_request_number: NonZeroU64,
    },
    Unverified {
        repository_id: NonZeroU64,
        pull_request_number: NonZeroU64,
        number: NonZeroU64,
    },
}

#[derive(Debug)]
pub(super) struct StalePreview;

impl fmt::Display for StalePreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pull request or model state changed. Check the open PR, head and model branch, then preview again.")
    }
}

impl std::error::Error for StalePreview {}

#[derive(Args)]
pub(super) struct Target {
    /// Full GitHub.com pull request URL.
    #[arg(long)]
    pr: PullRequest,
    /// Full reviewed Git commit ID, not the synthetic merge commit.
    #[arg(long)]
    head: Oid,
}

#[derive(Args)]
pub(super) struct Assessment {
    #[command(flatten)]
    target: Target,
    /// Atlas model branch explicitly paired with this PR.
    #[arg(long)]
    model_branch: String,
    #[command(flatten)]
    board: board::BoardOptions,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Preview the merge assessment or an interactive board. No GitHub or Atlas writes.
    Preview(Assessment),
    /// Repeat the preview and check Git and Atlas before and after publishing.
    Publish {
        #[command(flatten)]
        assessment: Assessment,
        /// Exact ID from the reviewed preview.
        #[arg(long)]
        preview_id: ContentHash,
    },
    /// Fetch an Atlas report or board by artifact number and exact commit.
    View {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        number: NonZeroU64,
    },
}

impl Command {
    pub(super) async fn run(
        self,
        endpoint: &str,
        auth: Option<&str>,
        timeout: u64,
        text: bool,
        recovery: &mut Option<PublishRecovery>,
    ) -> Result<Value> {
        let (input, approved) = match self {
            Self::View { target, number } => {
                return target.pr.view(&target.head, number, text).await
            }
            Self::Preview(input) => (input, None),
            Self::Publish {
                assessment,
                preview_id,
            } => (assessment, Some(preview_id)),
        };
        let Assessment {
            target: Target { pr, head },
            model_branch,
            board,
        } = input;
        branch::validate_branch_name(&model_branch)?;
        let board = board.resolve()?;
        if text && board.is_some() && approved.is_none() && std::io::stdout().is_terminal() {
            return Err(trogon_atlas_client::failure::invalid_input(
                "Redirect the board preview to an HTML file, for example with > review.html",
            ));
        }
        let revision = pr.revision(&head).await?;
        let mut baseline = crate::connect_mutating_client(endpoint, auth, timeout, None, true)
            .await?
            .max_decoding_message_size(MAX_MODEL_RESPONSE_BYTES);
        let mut candidate =
            crate::connect_client(endpoint, auth, timeout, Some(model_branch.clone()))
                .await?
                .max_decoding_message_size(MAX_MODEL_RESPONSE_BYTES);

        // Conflict responses can lack both delta snapshots. Pin the actual branch and
        // baseline even then, including edits to entries that did not conflict.
        let replay = approved.is_some();
        let pins = model_pins(&mut baseline, &mut candidate, &model_branch, replay).await?;
        let (mut document, mut evidence) = if let Some(board) = board {
            let data = board_data::load(
                &mut baseline,
                &mut candidate,
                &board.domain,
                &board.model,
                &pins,
            )
            .await;
            let data = branch_read(data, &mut baseline, &model_branch, replay).await?;
            (
                board.render(data, revision.base(), &head.0)?,
                json!({"branch":model_branch}),
            )
        } else {
            let response = branch::merge_branch(
                &mut baseline,
                &model_branch,
                branch::MergeOptions {
                    dry_run: true,
                    ..Default::default()
                },
                None,
            )
            .await;
            let response = branch_read(response, &mut baseline, &model_branch, replay).await?;
            assessment(&response, &pins, &model_branch, revision.base(), &head.0)?
        };
        let mut recheck_model = async || {
            if model_pins(&mut baseline, &mut candidate, &model_branch, replay).await? != pins {
                return Err(StalePreview.into());
            }
            Ok(())
        };
        recheck_model().await?;
        let id = preview_id(&revision, endpoint, &pins, &evidence, &document)?;
        if let Document::Assessment(markdown) = &mut document {
            writeln!(markdown, "\nAtlas preview ID `{id}`")?;
        }
        if let Some(expected) = approved {
            if id != expected {
                return Err(StalePreview.into());
            }
            let mut receipt = pr
                .publish(&head, &revision, &document, recheck_model, recovery)
                .await?;
            receipt["preview_id"] = json!(id.to_string());
            if let Document::Board { summary, .. } = document {
                receipt["board"] = json!(summary);
            }
            if text {
                eprintln!(
                    "Verified repository ID {}, pull request {}, artifact {}",
                    receipt["repository_id"], receipt["pull_request_number"], receipt["number"]
                );
                println!(
                    "{}",
                    receipt["url"].as_str().context("Missing artifact link")?
                );
            }
            return Ok(receipt);
        }
        let mut result = json!({
            "name": document.name(), "base": revision.base(), "head": head,
            "repository_id": revision.repository_id(),
            "pull_request_number": revision.pull_request_number(),
            "preview_id": id.to_string(),
        });
        if text {
            if matches!(document, Document::Board { .. }) {
                eprintln!("Atlas preview ID {id}");
            }
            print!("{}", document.body());
        }
        match document {
            Document::Assessment(markdown) => {
                result["verdict"] = evidence["verdict"].take();
                result["reasons"] = evidence["reasons"].take();
                result["markdown"] = Value::String(markdown);
            }
            Document::Board { html, summary, .. } => {
                result["board"] = json!(summary);
                result["html"] = Value::String(html);
            }
        }
        Ok(result)
    }
}

fn assessment(
    response: &pb::MergeBranchResponse,
    pins: &ModelPins,
    branch: &str,
    base: &str,
    head: &str,
) -> Result<(Document, Value)> {
    let markdown = report::render(response, branch, base, head)?;
    let assessment = response
        .change_assessment
        .as_ref()
        .context("Missing model assessment")?;
    let binding = assessment
        .binding
        .as_ref()
        .context("Missing assessment binding")?;
    if binding.scope != pins.scope
        || (!binding.baseline_snapshot_id.is_empty()
            && binding.baseline_snapshot_id != pins.baseline)
    {
        return Err(StalePreview.into());
    }
    Ok((
        Document::Assessment(markdown),
        apply::change_assessment_to_json(assessment),
    ))
}

#[derive(Serialize, PartialEq, Eq)]
struct ModelPins {
    baseline: String,
    candidate: String,
    scope: String,
    deltas: BTreeMap<String, DeltaPin>,
}

#[derive(Serialize, PartialEq, Eq)]
struct DeltaPin {
    status: i32,
    base_etag: String,
    ours_etag: String,
    theirs_etag: String,
}

// KeepOurs can rebase a delta without changing either visible snapshot.
// Order by canonical entity key and keep only the classification and its inputs.
fn delta_pins(entries: Vec<pb::BranchDiffEntry>) -> Result<BTreeMap<String, DeltaPin>> {
    let mut pins = BTreeMap::new();
    for entry in entries {
        let status = entry.status();
        let reference = entry.r#ref.context("Missing branch entry reference")?;
        let id = reference.id.as_ref().context("Missing branch entry ID")?;
        let state = entry.state.context("Missing branch entry revisions")?;
        ensure!(
            reference.kind() != pb::EntityKind::Unspecified
                && is_safe_id_component(&id.namespace)
                && is_safe_id_component(&id.slug)
                && id.version != 0
                && status != pb::branch_diff_entry::Status::Unspecified
                && !state.ours_etag.is_empty()
                && state.base_etag == entry.base_etag
                && state.base_etag.is_empty() == entry.base.is_none()
                && state.theirs_etag.is_empty() == entry.theirs.is_none(),
            "Atlas cannot pin an incomplete branch entry"
        );
        let key = pb::canonical::id_string(reference.kind(), id);
        let pin = DeltaPin {
            status: status as i32,
            base_etag: state.base_etag,
            ours_etag: state.ours_etag,
            theirs_etag: state.theirs_etag,
        };
        ensure!(pins.insert(key, pin).is_none(), "Duplicate branch entry");
    }
    Ok(pins)
}

// GetSnapshotId, DiffBranch and MergeBranch can report a missing branch. They can also
// fail for other resources, so confirm the branch is gone before asking for a replan.
async fn branch_read<T>(
    result: Result<T>,
    baseline: &mut Client,
    name: &str,
    replay: bool,
) -> Result<T> {
    let Err(err) = &result else {
        return result;
    };
    if replay
        && Failure::classify(err).category == FailureCategory::NotFound
        && branch::list_branches(baseline)
            .await
            .is_ok_and(|branches| !branches.iter().any(|b| b.name == name))
    {
        return Err(StalePreview.into());
    }
    result
}

async fn model_pins(
    baseline: &mut Client,
    candidate: &mut Client,
    branch: &str,
    replay: bool,
) -> Result<ModelPins> {
    let mut reader = baseline.clone();
    let (base, proposed, diff) = tokio::join!(
        snapshot(baseline, ""),
        snapshot(candidate, branch),
        branch::diff_branch(&mut reader, branch),
    );
    let (base, owner) = base?;
    let (candidate, candidate_owner) = branch_read(proposed, baseline, branch, replay).await?;
    let deltas = delta_pins(branch_read(diff, baseline, branch, replay).await?)?;
    if owner != candidate_owner {
        return Err(StalePreview.into());
    }
    let scope = if owner.is_empty() {
        "*".to_owned()
    } else {
        format!("parent={owner}")
    };
    Ok(ModelPins {
        baseline: base,
        candidate,
        scope,
        deltas,
    })
}

async fn snapshot(client: &mut Client, branch: &str) -> Result<(String, String)> {
    let state = client
        .get_snapshot_id(pb::GetSnapshotIdRequest::default())
        .await?
        .into_inner();
    let scope = state.scope.context("Missing Atlas snapshot scope")?;
    ensure!(
        !state.truncated
            && state.identity_version == SNAPSHOT_IDENTITY_VERSION
            && scope.branch == branch
            && scope.namespaces.is_empty()
            && state.snapshot_id.parse::<ContentHash>().is_ok(),
        "Atlas cannot pin a complete snapshot for the requested scope"
    );
    Ok((state.snapshot_id, scope.owner))
}

fn preview_id(
    revision: &Revision,
    endpoint: &str,
    pins: &ModelPins,
    evidence: &Value,
    document: &Document,
) -> Result<ContentHash> {
    let material = serde_json::to_vec(&(
        "atlas.pr-artifact.v1",
        document.name(),
        revision,
        endpoint,
        pins,
        evidence,
        document.body(),
    ))?;
    Ok(ContentHash::from_bytes(Sha256::digest(material).into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_pins_ignore_entry_order_but_require_unique_revisioned_entries() -> Result<()> {
        let added = |slug: &str, revision: &str| pb::BranchDiffEntry {
            r#ref: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(pb::Id {
                    namespace: "orders".into(),
                    slug: slug.into(),
                    version: 1,
                }),
            }),
            status: pb::branch_diff_entry::Status::Added as i32,
            state: Some(pb::BranchEntryState {
                ours_etag: revision.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pins = |entries| -> Result<_> { Ok(serde_json::to_vec(&delta_pins(entries)?)?) };
        let original = pins(vec![added("placed", "1"), added("shipped", "2")])?;
        assert_eq!(
            original,
            pins(vec![added("shipped", "2"), added("placed", "1")])?
        );
        assert_ne!(
            original,
            pins(vec![added("placed", "3"), added("shipped", "2")])?
        );
        assert!(delta_pins(vec![added("placed", "1"), added("placed", "2")]).is_err());
        assert!(delta_pins(vec![added("placed", "")]).is_err());
        Ok(())
    }
}
