//! What identifies a report or board as Atlas's own among the artifacts of a
//! GitHub pull request. Reading and writing GitHub is the caller's part.

use std::{num::NonZeroU64, str::FromStr};

use anyhow::{ensure, Result};
use serde::Deserialize;

use super::Oid;

pub const ASSESSMENT_NAME: &str = "atlas-change-assessment";
pub const ASSESSMENT_TYPE: &str = "generic";
pub const BOARD_PREFIX: &str = "atlas-event-model-";
pub const BOARD_TYPE: &str = "embedded_html";

#[derive(Clone, Debug)]
pub struct PullRequest {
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

impl PullRequest {
    pub fn repo(&self) -> &str {
        &self.repo
    }

    pub fn number(&self) -> NonZeroU64 {
        self.number
    }

    /// The pull request in GitHub's REST API.
    pub fn path(&self) -> String {
        format!("repos/{}/pulls/{}", self.repo, self.number)
    }

    /// Where a person opens one of its artifacts.
    pub fn artifact_url(&self, number: NonZeroU64) -> String {
        format!(
            "https://github.com/{}/pull/{}/artifacts/{number}",
            self.repo, self.number
        )
    }
}

#[derive(Deserialize, PartialEq, Eq)]
pub struct Actor {
    pub id: NonZeroU64,
    pub login: String,
}

impl Actor {
    fn valid_login(&self) -> bool {
        !self.login.is_empty() && self.login.bytes().all(|c| c.is_ascii_graphic())
    }
}

/// An artifact as GitHub describes it, without its body.
#[derive(Deserialize, PartialEq, Eq)]
pub struct PublishedArtifact {
    pub id: NonZeroU64,
    pub number: NonZeroU64,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub commit_oid: Option<String>,
    pub creator: Actor,
    pub updated_by_actor: Option<Actor>,
}

impl PublishedArtifact {
    pub fn is_board(&self) -> bool {
        self.kind == BOARD_TYPE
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

    /// Refuse anything but the Atlas report or board `number` at `head`. It
    /// proves what the artifact is for, not who should have published it:
    /// any contributor can use the name.
    pub fn check(&self, number: NonZeroU64, head: &Oid) -> Result<()> {
        ensure!(
            self.number == number
                && ((self.name == ASSESSMENT_NAME && self.kind == ASSESSMENT_TYPE)
                    || self.is_board())
                && self.commit_oid.as_deref() == Some(head.as_str())
                && self.creator.valid_login()
                && self
                    .updated_by_actor
                    .as_ref()
                    .is_none_or(Actor::valid_login),
            "GitHub did not return the expected Atlas artifact at this commit"
        );
        Ok(())
    }
}
