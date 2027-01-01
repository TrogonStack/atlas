//! What a model branch would change, read for a person deciding whether to
//! merge it: an advisory assessment, and one Event Model before and after.

use std::{collections::BTreeMap, fmt, str::FromStr};

use anyhow::{ensure, Context as _, Result};
use serde::Serialize;
use serde_json::Value;
use trogon_atlas_core::{is_safe_id_component, ContentHash, SNAPSHOT_IDENTITY_VERSION};
use trogon_atlas_proto as pb;

use crate::{
    apply, branch,
    client::Client,
    failure::{Failure, FailureCategory},
};

mod artifact;
mod board;
mod report;

pub use artifact::{
    Actor, PublishedArtifact, PullRequest, ASSESSMENT_NAME, ASSESSMENT_TYPE, BOARD_PREFIX,
    BOARD_TYPE,
};
pub use board::load as load_board;

/// The most one read of a branch returns. DiffBranch carries every entity
/// body in one response.
pub const MAX_MODEL_RESPONSE_BYTES: usize = 36 * 1024 * 1024;

#[derive(Debug)]
pub struct StalePreview;

impl fmt::Display for StalePreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pull request or model state changed. Check the open PR, head and model branch, then preview again.")
    }
}

impl std::error::Error for StalePreview {}

/// A full lowercase Git commit ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Oid(String);

impl Oid {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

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

/// An advisory report on merging a branch, and the verdict it was built from.
pub struct Assessment {
    pub markdown: String,
    /// The server's `change_assessment`, as every surface prints it.
    pub evidence: Value,
}

impl Assessment {
    /// Run the merge as a dry run and report on it, for the Git revisions the
    /// caller pairs with the branch. Writes nothing.
    pub async fn read(
        baseline: &mut Client,
        branch: &str,
        pins: &ModelPins,
        base: &str,
        head: &str,
        replay: bool,
    ) -> Result<Self> {
        let response = branch::merge_branch(
            baseline,
            branch,
            branch::MergeOptions {
                dry_run: true,
                ..Default::default()
            },
            None,
        )
        .await;
        let response = branch_read(response, baseline, branch, replay).await?;
        Self::of(&response, pins, branch, base, head)
    }

    fn of(
        response: &pb::MergeBranchResponse,
        pins: &ModelPins,
        branch: &str,
        base: &str,
        head: &str,
    ) -> Result<Self> {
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
        Ok(Self {
            markdown,
            evidence: apply::change_assessment_to_json(assessment),
        })
    }
}

/// Read one Event Model on baseline and on the branch, and what differs.
pub async fn compare_event_model(
    baseline: &mut Client,
    candidate: &mut Client,
    branch: &str,
    domain: &pb::Id,
    model: &pb::Id,
) -> Result<Value> {
    let pins = model_pins(baseline, candidate, branch, false).await?;
    let compared = load_board(baseline, candidate, domain, model, &pins).await?;
    if model_pins(baseline, candidate, branch, false).await? != pins {
        return Err(StalePreview.into());
    }
    Ok(compared)
}

/// [`Assessment::read`], refused when the branch or baseline moved meanwhile.
pub async fn assess(
    baseline: &mut Client,
    candidate: &mut Client,
    branch: &str,
    base: &Oid,
    head: &Oid,
) -> Result<Assessment> {
    let pins = model_pins(baseline, candidate, branch, false).await?;
    let assessment =
        Assessment::read(baseline, branch, &pins, base.as_str(), head.as_str(), false).await?;
    if model_pins(baseline, candidate, branch, false).await? != pins {
        return Err(StalePreview.into());
    }
    Ok(assessment)
}

#[derive(Serialize, PartialEq, Eq)]
pub struct ModelPins {
    pub baseline: String,
    pub candidate: String,
    pub scope: String,
    pub deltas: BTreeMap<String, DeltaPin>,
}

#[derive(Serialize, PartialEq, Eq)]
pub struct DeltaPin {
    pub status: i32,
    pub base_etag: String,
    pub ours_etag: String,
    pub theirs_etag: String,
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
pub async fn branch_read<T>(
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

pub async fn model_pins(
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
