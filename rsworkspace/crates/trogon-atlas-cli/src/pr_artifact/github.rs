use std::{num::NonZeroU64, process::Stdio, str::FromStr, time::Duration};

use anyhow::{bail, ensure, Context as _, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};
use trogon_atlas_client::{
    branch_review::{PublishedArtifact, PullRequest, ASSESSMENT_NAME, ASSESSMENT_TYPE, BOARD_TYPE},
    failure::invalid_input,
};

use super::{Oid, PublishRecovery, StalePreview};

const MAX_RESPONSE: u64 = 4 * 1024 * 1024;

pub(super) enum Document {
    Assessment(String),
    Board {
        name: String,
        html: String,
        summary: super::board::Summary,
    },
}

impl Document {
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Assessment(_) => ASSESSMENT_NAME,
            Self::Board { name, .. } => name,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Assessment(_) => ASSESSMENT_TYPE,
            Self::Board { .. } => BOARD_TYPE,
        }
    }

    pub(super) fn body(&self) -> &str {
        match self {
            Self::Assessment(markdown) => markdown,
            Self::Board { html, .. } => html,
        }
    }
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
struct Repo {
    id: NonZeroU64,
    full_name: String,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
struct GitRef {
    sha: String,
    #[serde(rename = "ref")]
    name: String,
    repo: Repo,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Revision {
    id: NonZeroU64,
    number: NonZeroU64,
    state: String,
    base: GitRef,
    head: GitRef,
}

impl Revision {
    pub(super) fn base(&self) -> &str {
        &self.base.sha
    }

    pub(super) fn repository_id(&self) -> NonZeroU64 {
        self.base.repo.id
    }

    pub(super) fn pull_request_number(&self) -> NonZeroU64 {
        self.number
    }

    fn check(&self, target: &PullRequest, expected: &Oid) -> Result<()> {
        ensure!(
            self.number == target.number()
                && self.base.repo.full_name.eq_ignore_ascii_case(target.repo()),
            "GitHub returned a different repository or pull request"
        );
        if self.state != "open" || self.head.sha != expected.as_str() {
            return Err(StalePreview.into());
        }
        if self.head.repo != self.base.repo {
            return Err(invalid_input(
                "Atlas PR reports require a same-repository pull request",
            ));
        }
        ensure!(
            self.base.sha.parse::<Oid>().is_ok()
                && self.base.sha.len() == expected.as_str().len()
                && !self.base.name.is_empty()
                && !self.head.name.is_empty(),
            "GitHub returned an invalid pull request revision"
        );
        Ok(())
    }
}

#[derive(Deserialize, PartialEq, Eq)]
struct Artifact {
    #[serde(flatten)]
    published: PublishedArtifact,
    body: String,
}

impl Artifact {
    fn check(&self, number: NonZeroU64, head: &Oid) -> Result<()> {
        self.published.check(number, head)?;
        ensure!(
            !self.body.trim().is_empty(),
            "GitHub returned an empty Atlas artifact"
        );
        Ok(())
    }
}

#[derive(Deserialize)]
struct Readback {
    artifact: Artifact,
}

/// A pull request reached through the caller's own `gh` login.
#[derive(Clone, Debug)]
pub(super) struct GitHubPullRequest(PullRequest);

impl FromStr for GitHubPullRequest {
    type Err = <PullRequest as FromStr>::Err;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        input.parse().map(Self)
    }
}

impl GitHubPullRequest {
    pub(super) async fn revision(&self, head: &Oid) -> Result<Revision> {
        let revision: Revision = api(&self.0.path(), None).await?;
        revision.check(&self.0, head)?;
        Ok(revision)
    }

    async fn read(path: &str, head: &Oid, number: NonZeroU64) -> Result<Artifact> {
        let result: Readback = api(&format!("{path}/artifacts/{number}?per_page=1"), None).await?;
        result.artifact.check(number, head)?;
        Ok(result.artifact)
    }

    pub(super) async fn view(&self, head: &Oid, number: NonZeroU64, text: bool) -> Result<Value> {
        let artifact = Self::read(&self.0.path(), head, number).await?;
        let url = self.0.artifact_url(number);
        let Artifact { published, body } = artifact;
        let is_board = published.is_board();
        if text {
            println!("{url}\nCreated by {}", published.creator.login);
            if let Some(actor) = &published.updated_by_actor {
                println!("Updated by {}", actor.login);
            }
            if is_board {
                println!("Check the publisher before opening this interactive board.");
            } else {
                println!("---");
                // A same-named report may belong to any contributor. Never emit terminal controls.
                for line in body.lines() {
                    println!(
                        "{}",
                        line.chars()
                            .filter(|ch| !ch.is_control())
                            .collect::<String>()
                    );
                }
            }
        }
        let mut result = json!({"url":url, "number":number, "head":head, "name":published.name,
                  "creator":published.creator.login, "creator_id":published.creator.id,
                  "updated_by":published.updated_by_actor.map(|actor| actor.login)});
        result[if is_board { "html" } else { "markdown" }] = Value::String(body);
        Ok(result)
    }

    pub(super) async fn publish(
        &self,
        head: &Oid,
        revision: &Revision,
        document: &Document,
        mut recheck_model: impl AsyncFnMut() -> Result<()>,
        publication: &mut Option<PublishRecovery>,
    ) -> Result<Value> {
        if self.revision(head).await? != *revision {
            return Err(StalePreview.into());
        }
        // Atlas may have changed during the GitHub read. Neither service locks
        // the other, so repeat both checks after the write as well.
        recheck_model().await?;
        // Keep the write attached to the reviewed repository even if the name moves.
        let repo = revision.repository_id();
        let path = format!("repositories/{repo}/pulls/{}", revision.number);
        let recovery = format!(
            "Find the original repository with `gh api --hostname github.com repositories/{repo} --jq .full_name` and inspect the Artifacts tab on pull request {} before retrying.",
            revision.number
        );
        let name = document.name();
        let payload = json!({"type":document.kind(), "commit_oid":head, "body":document.body()});
        *publication = Some(PublishRecovery::Unknown {
            repository_id: repo,
            pull_request_number: revision.number,
        });
        let saved: Artifact = api(&format!("{path}/artifacts/{name}"), Some(&payload))
            .await
            .with_context(|| format!("Publication outcome unknown. {recovery}"))?;
        let number = saved.published.number;
        *publication = Some(PublishRecovery::Unverified {
            repository_id: repo,
            pull_request_number: revision.number,
            number,
        });
        let verify = async {
            saved.check(number, head)?;
            ensure!(
                saved.published.name == name
                    && saved.published.kind == document.kind()
                    && saved.body == document.body(),
                "GitHub returned a different artifact"
            );
            let readback = Self::read(&path, head, number).await?;
            ensure!(readback == saved, "Artifact changed during verification");
            ensure!(
                self.revision(head).await? == *revision,
                "Pull request changed during publication"
            );
            recheck_model()
                .await
                .context("Could not confirm the reviewed Atlas model state")
        };
        // A change after PUT is not a stale preview refusal. Never suggest a blind retry.
        verify.await.map_err(|err| {
            anyhow::anyhow!(
                "GitHub accepted the write but verification failed for artifact {number}. {recovery} {err}"
            )
        })?;
        Ok(
            json!({"url":self.0.artifact_url(number), "number":number, "head":head, "base":revision.base(),
                  "repository_id":repo, "pull_request_number":revision.number,
                  "creator":saved.published.creator.login, "creator_id":saved.published.creator.id, "verified":true}),
        )
    }
}

// Pass only the allowlisted report on stdin. GitHub response bodies and gh diagnostics
// can contain private repository details and must never become CLI error messages.
async fn api<T: DeserializeOwned>(path: &str, payload: Option<&Value>) -> Result<T> {
    let mut command = Command::new("gh");
    let method = if payload.is_some() { "PUT" } else { "GET" };
    command
        .args(["api", "--hostname", "github.com", "--method", method, path])
        .env_remove("TROGON_ATLAS_AUTH_TOKEN")
        .env_remove("GH_DEBUG")
        .env("GH_PROMPT_DISABLED", "1")
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    if payload.is_some() {
        command.args(["--input", "-"]).stdin(Stdio::piped());
    }
    let mut child = command
        .spawn()
        .context("Run GitHub CLI (gh) with access to github.com")?;
    let exchange = async {
        if let Some(payload) = payload {
            let mut input = child.stdin.take().context("Missing gh input")?;
            input.write_all(&serde_json::to_vec(payload)?).await?;
        }
        let mut buf = Vec::new();
        child
            .stdout
            .take()
            .context("Missing gh output")?
            .take(MAX_RESPONSE + 1)
            .read_to_end(&mut buf)
            .await?;
        ensure!(
            buf.len() as u64 <= MAX_RESPONSE,
            "GitHub response exceeds 4 MiB"
        );
        if !child.wait().await?.success() {
            bail!("GitHub {method} failed. Check gh authentication, PR access and Pull Request Artifacts availability");
        }
        serde_json::from_slice(&buf)
            .map_err(|_| anyhow::anyhow!("Unexpected GitHub {method} response"))
    };
    timeout(Duration::from_secs(30), exchange)
        .await
        .context("GitHub CLI timed out")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_canonical_github_pr_paths_and_full_git_ids() -> Result<()> {
        let pr: PullRequest = "https://github.com/owner/project.name/pull/17"
            .parse()
            .map_err(anyhow::Error::msg)?;
        assert_eq!(pr.path(), "repos/owner/project.name/pulls/17");
        for bad in [
            "http://github.com/owner/project/pull/17",
            "https://github.com.example.org/owner/project/pull/17",
            "https://github.com/owner/../pull/17",
            "https://github.com/owner/project%2Fother/pull/17",
            "https://github.com/owner/project/pull/0",
            "https://github.com/owner/project/pull/017",
            "https://github.com/owner/project/pull/17?x=y",
            "https://github.com/owner/project/pull/17/files",
        ] {
            assert!(bad.parse::<PullRequest>().is_err(), "{bad}");
        }
        for invalid in [
            "main".into(),
            "a".repeat(7),
            "0".repeat(40),
            "F".repeat(40),
            "z".repeat(64),
        ] {
            assert!(invalid.parse::<Oid>().is_err());
        }
        assert!("a".repeat(40).parse::<Oid>().is_ok());
        assert!("b".repeat(64).parse::<Oid>().is_ok());
        Ok(())
    }

    #[test]
    fn read_requires_the_exact_artifact_type_publisher_metadata_and_commit() -> Result<()> {
        let head: Oid = "a".repeat(40).parse().map_err(anyhow::Error::msg)?;
        let good = json!({
            "id": 1, "number": 3, "name": ASSESSMENT_NAME, "body": "report", "type": "generic",
            "commit_oid": head, "creator": {"id": 13, "login": "reviewer[bot]"},
        });
        let check = |value| -> Result<()> {
            let response: Readback = serde_json::from_value(json!({"artifact":value}))?;
            response
                .artifact
                .check(NonZeroU64::new(3).context("artifact number")?, &head)
        };
        check(good.clone())?;
        for (field, value) in [
            ("name", json!("unrelated")),
            ("number", json!(4)),
            ("id", json!(0)),
            ("type", json!("embedded_html")),
            ("body", json!(" ")),
            ("creator", Value::Null),
            ("updated_by_actor", json!({"id": 2, "login": "bad\nlogin"})),
            ("commit_oid", Value::Null),
            ("commit_oid", json!("b".repeat(40))),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(check(bad).is_err(), "{field}");
        }
        Ok(())
    }
}
