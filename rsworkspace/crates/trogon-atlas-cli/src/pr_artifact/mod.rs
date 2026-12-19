use std::{
    fmt::{self, Write as _},
    num::NonZeroU64,
};

use anyhow::{ensure, Context as _, Result};
use clap::{Args, Subcommand};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trogon_atlas_client::{apply, branch, client::Client};
use trogon_atlas_core::{ContentHash, SNAPSHOT_IDENTITY_VERSION};
use trogon_atlas_proto as pb;

use self::github::{Oid, PullRequest, Revision, NAME};

mod github;
mod report;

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
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Read the PR and dry-run a model merge. No GitHub or Atlas writes.
    Preview(Assessment),
    /// Repeat the preview and publish only if both Git and Atlas still match.
    Publish {
        #[command(flatten)]
        assessment: Assessment,
        /// Exact ID from the reviewed preview.
        #[arg(long)]
        preview_id: ContentHash,
    },
    /// Fetch an Atlas Markdown report by artifact number and exact commit.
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
        } = input;
        branch::validate_branch_name(&model_branch)?;
        let revision = pr.revision(&head).await?;
        let mut baseline =
            crate::connect_mutating_client(endpoint, auth, timeout, None, true).await?;
        let mut candidate =
            crate::connect_client(endpoint, auth, timeout, Some(model_branch.clone())).await?;

        // Conflict responses can lack both delta snapshots. Pin the actual branch and
        // baseline even then, including edits to entries that did not conflict.
        let pins = snapshots(&mut baseline, &mut candidate, &model_branch).await?;
        let response = branch::merge_branch(
            &mut baseline,
            &model_branch,
            branch::MergeOptions {
                dry_run: true,
                ..Default::default()
            },
            None,
        )
        .await?;
        if snapshots(&mut baseline, &mut candidate, &model_branch).await? != pins {
            return Err(StalePreview.into());
        }
        let mut markdown = report::render(&response, &model_branch, revision.base(), &head.0)?;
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
        let assessment = apply::change_assessment_to_json(assessment);
        let id = preview_id(&revision, endpoint, &pins, &assessment, &markdown)?;
        // Reviewers can compare this with a fresh preview without disclosing model identities.
        writeln!(markdown, "\nAtlas preview ID `{id}`")?;
        if let Some(expected) = approved {
            if id != expected {
                return Err(StalePreview.into());
            }
            let mut receipt = pr.publish(&head, &revision, &markdown).await?;
            receipt["preview_id"] = json!(id.to_string());
            if text {
                println!(
                    "{}",
                    receipt["url"].as_str().context("Missing artifact link")?
                );
            }
            return Ok(receipt);
        }
        if text {
            print!("{markdown}");
        }
        Ok(json!({
            "name": NAME, "base": revision.base(), "head": head,
            "verdict": assessment["verdict"], "reasons": assessment["reasons"],
            "preview_id": id.to_string(), "markdown": markdown,
        }))
    }
}

#[derive(Serialize, PartialEq, Eq)]
struct Snapshots {
    baseline: String,
    candidate: String,
    scope: String,
}

async fn snapshots(
    baseline: &mut Client,
    candidate: &mut Client,
    branch: &str,
) -> Result<Snapshots> {
    let ((baseline, owner), (candidate, candidate_owner)) =
        tokio::try_join!(snapshot(baseline, ""), snapshot(candidate, branch))?;
    if owner != candidate_owner {
        return Err(StalePreview.into());
    }
    let scope = if owner.is_empty() {
        "*".to_owned()
    } else {
        format!("parent={owner}")
    };
    Ok(Snapshots {
        baseline,
        candidate,
        scope,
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
    pins: &Snapshots,
    assessment: &Value,
    markdown: &str,
) -> Result<ContentHash> {
    let material = serde_json::to_vec(&(
        "atlas.pr-artifact.v1",
        NAME,
        revision,
        endpoint,
        pins,
        assessment,
        markdown,
    ))?;
    Ok(ContentHash::from_bytes(Sha256::digest(material).into()))
}
