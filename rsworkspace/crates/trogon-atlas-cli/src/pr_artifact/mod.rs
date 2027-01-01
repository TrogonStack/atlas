use std::{fmt::Write as _, io::IsTerminal as _, num::NonZeroU64};

use anyhow::{Context as _, Result};
use clap::{Args, Subcommand};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trogon_atlas_client::{
    branch,
    branch_review::{
        self, branch_read, load_board, model_pins, ModelPins, Oid, StalePreview,
        MAX_MODEL_RESPONSE_BYTES,
    },
};
use trogon_atlas_core::ContentHash;

use self::github::{Document, GitHubPullRequest, Revision};

mod board;
mod github;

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

#[derive(Args)]
pub(super) struct Target {
    /// Full GitHub.com pull request URL.
    #[arg(long)]
    pr: GitHubPullRequest,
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
            let data = load_board(
                &mut baseline,
                &mut candidate,
                &board.domain,
                &board.model,
                &pins,
            )
            .await;
            let data = branch_read(data, &mut baseline, &model_branch, replay).await?;
            (
                board.render(data, revision.base(), head.as_str())?,
                json!({"branch":model_branch}),
            )
        } else {
            let assessment = branch_review::Assessment::read(
                &mut baseline,
                &model_branch,
                &pins,
                revision.base(),
                head.as_str(),
                replay,
            )
            .await?;
            (
                Document::Assessment(assessment.markdown),
                assessment.evidence,
            )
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
