use std::{num::NonZeroU64, process::Stdio, str::FromStr, time::Duration};

use anyhow::{bail, ensure, Context as _, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};
use trogon_atlas_client::failure::invalid_input;

use super::{PublishRecovery, StalePreview};

const NAME: &str = "atlas-change-assessment";
pub(super) const BOARD_PREFIX: &str = "atlas-event-model-";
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
            Self::Assessment(_) => NAME,
            Self::Board { name, .. } => name,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Assessment(_) => "generic",
            Self::Board { .. } => "embedded_html",
        }
    }

    pub(super) fn body(&self) -> &str {
        match self {
            Self::Assessment(markdown) => markdown,
            Self::Board { html, .. } => html,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Oid(pub(super) String);

impl FromStr for Oid {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if matches!(value.len(), 40 | 64)
            && value
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && !value.bytes().all(|b| b == b'0')
        {
            Ok(Self(value.to_owned()))
        } else {
            Err("expected a full lowercase Git commit ID")
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct PullRequest {
    repo: String,
    number: NonZeroU64,
}

impl FromStr for PullRequest {
    type Err = &'static str;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        const INVALID: &str = "expected https://github.com/<owner>/<repo>/pull/<number>";
        let mut parts = input
            .strip_prefix("https://github.com/")
            .ok_or(INVALID)?
            .split('/');
        let owner = parts.next().ok_or(INVALID)?;
        let repo = parts.next().ok_or(INVALID)?;
        let safe = |s: &str| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        };
        if !safe(owner) || !safe(repo) || parts.next() != Some("pull") {
            return Err(INVALID);
        }
        let raw = parts.next().ok_or(INVALID)?;
        let number: NonZeroU64 = raw.parse().map_err(|_| INVALID)?;
        if parts.next().is_some() || raw != number.to_string() {
            return Err(INVALID);
        }
        Ok(Self {
            repo: format!("{owner}/{repo}"),
            number,
        })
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
            self.number == target.number
                && self.base.repo.full_name.eq_ignore_ascii_case(&target.repo),
            "GitHub returned a different repository or pull request"
        );
        if self.state != "open" || self.head.sha != expected.0 {
            return Err(StalePreview.into());
        }
        if self.head.repo != self.base.repo {
            return Err(invalid_input(
                "Atlas PR reports require a same-repository pull request",
            ));
        }
        ensure!(
            self.base.sha.parse::<Oid>().is_ok()
                && self.base.sha.len() == expected.0.len()
                && !self.base.name.is_empty()
                && !self.head.name.is_empty(),
            "GitHub returned an invalid pull request revision"
        );
        Ok(())
    }
}

#[derive(Deserialize, PartialEq, Eq)]
struct Actor {
    id: NonZeroU64,
    login: String,
}

impl Actor {
    fn valid_login(&self) -> bool {
        !self.login.is_empty() && self.login.bytes().all(|c| c.is_ascii_graphic())
    }
}

#[derive(Deserialize, PartialEq, Eq)]
struct Artifact {
    id: NonZeroU64,
    number: NonZeroU64,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    body: String,
    commit_oid: Option<String>,
    creator: Actor,
    updated_by_actor: Option<Actor>,
}

#[derive(Deserialize)]
struct Readback {
    artifact: Artifact,
}

impl Artifact {
    fn is_board(&self) -> bool {
        self.kind == "embedded_html"
            && self
                .name
                .strip_prefix(BOARD_PREFIX)
                .and_then(|name| name.rsplit_once('-'))
                .is_some_and(|(slug, suffix)| {
                    slug.len() <= 28
                        && trogon_atlas_core::is_safe_id_component(slug)
                        && suffix.len() == 16
                        && suffix
                            .bytes()
                            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                })
    }

    fn check(&self, number: NonZeroU64, head: &Oid) -> Result<()> {
        ensure!(
            self.number == number
                && ((self.name == NAME && self.kind == "generic") || self.is_board())
                && self.commit_oid.as_deref() == Some(head.0.as_str())
                && self.creator.valid_login()
                && self
                    .updated_by_actor
                    .as_ref()
                    .is_none_or(Actor::valid_login)
                && !self.body.trim().is_empty(),
            "GitHub did not return the expected Atlas artifact at this commit"
        );
        Ok(())
    }
}

impl PullRequest {
    fn path(&self) -> String {
        format!("repos/{}/pulls/{}", self.repo, self.number)
    }

    fn url(&self, number: NonZeroU64) -> String {
        format!(
            "https://github.com/{}/pull/{}/artifacts/{number}",
            self.repo, self.number
        )
    }

    pub(super) async fn revision(&self, head: &Oid) -> Result<Revision> {
        let revision: Revision = api(&self.path(), None).await?;
        revision.check(self, head)?;
        Ok(revision)
    }

    async fn read(path: &str, head: &Oid, number: NonZeroU64) -> Result<Artifact> {
        let result: Readback = api(&format!("{path}/artifacts/{number}?per_page=1"), None).await?;
        result.artifact.check(number, head)?;
        Ok(result.artifact)
    }

    pub(super) async fn view(&self, head: &Oid, number: NonZeroU64, text: bool) -> Result<Value> {
        let artifact = Self::read(&self.path(), head, number).await?;
        let url = self.url(number);
        let is_board = artifact.is_board();
        if text {
            println!("{url}\nCreated by {}", artifact.creator.login);
            if let Some(actor) = &artifact.updated_by_actor {
                println!("Updated by {}", actor.login);
            }
            if is_board {
                println!("Check the publisher before opening this interactive board.");
            } else {
                println!("---");
                // A same-named report may belong to any contributor. Never emit terminal controls.
                for line in artifact.body.lines() {
                    println!(
                        "{}",
                        line.chars()
                            .filter(|ch| !ch.is_control())
                            .collect::<String>()
                    );
                }
            }
        }
        let mut result = json!({"url":url, "number":number, "head":head, "name":artifact.name,
                  "creator":artifact.creator.login, "creator_id":artifact.creator.id,
                  "updated_by":artifact.updated_by_actor.map(|actor| actor.login)});
        result[if is_board { "html" } else { "markdown" }] = Value::String(artifact.body);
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
        let number = saved.number;
        *publication = Some(PublishRecovery::Unverified {
            repository_id: repo,
            pull_request_number: revision.number,
            number,
        });
        let verify = async {
            saved.check(number, head)?;
            ensure!(
                saved.name == name
                    && saved.kind == document.kind()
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
            json!({"url":self.url(number), "number":number, "head":head, "base":revision.base(),
                  "repository_id":repo, "pull_request_number":revision.number,
                  "creator":saved.creator.login, "creator_id":saved.creator.id, "verified":true}),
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
        let head = Oid("a".repeat(40));
        let good = json!({
            "id": 1, "number": 3, "name": NAME, "body": "report", "type": "generic",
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
