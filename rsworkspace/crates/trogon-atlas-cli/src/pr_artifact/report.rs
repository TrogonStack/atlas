use std::fmt::Write as _;

use anyhow::{ensure, Context as _, Result};
use trogon_atlas_client::branch::{MergeCounts, SeverityCounts};
use trogon_atlas_core::ContentHash;
use trogon_atlas_proto::{
    change_assessment::{Reason, Verdict},
    finding_change::Kind,
    merge_branch_response::Status,
    AssessmentBinding, ConsequenceDelta, MergeBranchResponse,
};

// Only caller-validated Git OIDs, enum labels and aggregate counts cross into Markdown.
pub(super) fn render(
    response: &MergeBranchResponse,
    model_branch: &str,
    base: &str,
    head: &str,
) -> Result<String> {
    let assessment = response
        .change_assessment
        .as_ref()
        .context("Atlas returned no change assessment")?;
    let binding = assessment
        .binding
        .as_ref()
        .context("Atlas returned no assessment binding")?;
    check_binding(binding, model_branch, response)?;
    let reasons = &assessment.reasons;
    let has = |reason: Reason| reasons.contains(&(reason as i32));
    let status = response.status();
    let verdict = assessment.verdict();
    let conflicts = status == Status::Conflicts;
    ensure!(
        matches!(
            (status, verdict),
            (Status::Validated, Verdict::Land | Verdict::NeedsReview)
                | (Status::Invalid | Status::Conflicts, Verdict::Reject)
        ) && conflicts != response.conflicts.is_empty()
            && has(Reason::Conflicts) == conflicts
            && has(Reason::BlockingFindings) == (status == Status::Invalid)
            && reasons.is_empty() == (verdict == Verdict::Land)
            && reasons.windows(2).all(|pair| pair[0] < pair[1]),
        "Inconsistent Atlas dry-run assessment"
    );
    if conflicts {
        ensure!(
            reasons.len() == 1 && response.consequence_delta.is_none(),
            "Invalid conflict assessment"
        );
    } else {
        ensure!(
            has(Reason::Unbound)
                == (binding.baseline_snapshot_id.is_empty()
                    || binding.landed_snapshot_id.is_empty())
                && has(Reason::DeltaMissing) == response.consequence_delta.is_none()
                && has(Reason::DeltaIncomplete)
                    == response
                        .consequence_delta
                        .as_ref()
                        .is_some_and(|delta| !delta.complete)
                && has(Reason::InvariantsIncomplete)
                    == response
                        .invariant_check
                        .as_ref()
                        .is_some_and(|check| !check.complete),
            "Inconsistent Atlas assessment coverage"
        );
    }

    let guidance = match verdict {
        Verdict::Land => "Atlas recommends landing the assessed model change.",
        Verdict::NeedsReview => "Review the reasons in Atlas before merging the model.",
        Verdict::Reject if conflicts => "Resolve the model conflicts and repeat the dry run.",
        Verdict::Reject => "Fix the blocking validation findings before merging the model.",
        Verdict::Unspecified => anyhow::bail!("Unknown Atlas assessment verdict"),
    };
    let code = verdict
        .as_str_name()
        .trim_start_matches("VERDICT_")
        .to_ascii_lowercase();
    let mut report =
        format!("# Atlas change assessment\n\n**Advisory verdict** `{code}`\n\n{guidance}\n");
    if !reasons.is_empty() {
        report.push_str("\n## Reasons\n\n");
        for &id in reasons {
            let reason = Reason::try_from(id).context("Unknown Atlas assessment reason")?;
            ensure!(
                reason != Reason::Unspecified,
                "Missing Atlas assessment reason"
            );
            let label = reason
                .as_str_name()
                .trim_start_matches("REASON_")
                .to_ascii_lowercase();
            writeln!(report, "- `{label}`")?;
        }
    }
    if conflicts {
        writeln!(
            report,
            "\nConflicting entries · {}\n\nValidation and finding comparison did not run.",
            response.conflicts.len()
        )?;
    } else {
        report.push_str("\n## Model impact\n\n");
        writeln!(report, "- Proposed entries · {}", MergeCounts::of(response))?;
        let SeverityCounts {
            errors,
            warnings,
            infos,
        } = SeverityCounts::of(&response.validation);
        ensure!(
            errors + warnings + infos == response.validation.len(),
            "Unknown Atlas validation severity"
        );
        writeln!(
            report,
            "- Merge validation · errors {errors}, warnings {warnings}, info {infos}"
        )?;
        let references: usize = response
            .unbridged_removals
            .iter()
            .map(|removal| removal.remaining_referrers.len())
            .sum();
        let coverage = if response.unbridged_removals_incomplete {
            " (partial scan)"
        } else {
            ""
        };
        let versions = response.unbridged_removals.len();
        writeln!(
            report,
            "- Retired versions without a successor · {versions} still pinned by {references} references{coverage}"
        )?;
        if let Some(delta) = &response.consequence_delta {
            write_delta(&mut report, delta, verdict)?;
        } else {
            report.push_str(
                "\nFinding comparison unavailable. The effect on existing findings is unknown.\n",
            );
        }
    }
    report.push_str("\n## Scope\n\n");
    if binding.scope != "*" {
        report.push_str(
            "The caller had restricted visibility. Results cover only visible model data.\n\n",
        );
    }
    if has(Reason::Unbound) {
        report.push_str("The comparison lacks a complete pair of model snapshot IDs.\n\n");
    }
    if has(Reason::InvariantsIncomplete) {
        report.push_str("Some invariants were hidden or could not be evaluated.\n\n");
    }
    writeln!(report, "- Git base `{base}`\n- Git head `{head}`")?;
    report.push_str("\nThis dry run assesses the model branch selected by the publisher. It does not verify the code change.\n\nGitHub can show this report even if publication verification failed. Check both Git revisions and compare the preview ID with a fresh Atlas preview before relying on it.\n");
    Ok(report)
}

fn check_binding(
    binding: &AssessmentBinding,
    branch: &str,
    response: &MergeBranchResponse,
) -> Result<()> {
    ensure!(
        !branch.is_empty() && binding.branch == branch,
        "Atlas assessed a different model branch"
    );
    ensure!(
        binding.scope == "*"
            || binding
                .scope
                .strip_prefix("parent=")
                .is_some_and(|s| !s.is_empty()),
        "Invalid Atlas assessment scope"
    );
    ensure!(
        binding
            .catalogue_revision
            .strip_prefix("sha256:")
            .is_some_and(|s| s.parse::<ContentHash>().is_ok()),
        "Invalid Atlas assessment catalogue revision"
    );
    let (before, after) = response.consequence_delta.as_ref().map_or(("", ""), |d| {
        (d.before_snapshot_id.as_str(), d.after_snapshot_id.as_str())
    });
    ensure!(
        binding.baseline_snapshot_id == before && binding.landed_snapshot_id == after,
        "Atlas assessment and finding comparison describe different snapshots"
    );
    let entries = u64::from(response.added_count)
        + u64::from(response.changed_count)
        + u64::from(response.deleted_count);
    ensure!(
        entries == u64::from(response.applied_count)
            && (response.status() == Status::Conflicts || entries == binding.entries.len() as u64)
            && binding
                .entries
                .iter()
                .all(|pin| pin.r#ref.as_ref().is_some_and(|r| r.id.is_some())),
        "Invalid Atlas assessment entry binding"
    );
    Ok(())
}

fn write_delta(report: &mut String, delta: &ConsequenceDelta, verdict: Verdict) -> Result<()> {
    if verdict == Verdict::Land {
        ensure!(
            delta.changes.iter().all(|change| match change.kind() {
                Kind::Resolved | Kind::SubjectRemoved => true,
                Kind::SeverityChanged | Kind::CarriedToSuccessor => matches!(
                    (&change.before, &change.after),
                    (Some(before), Some(after)) if after.severity <= before.severity
                ),
                _ => false,
            }),
            "Atlas returned findings inconsistent with its land verdict"
        );
    }
    let count = |kind: Kind| -> u64 {
        delta
            .changes
            .iter()
            .filter(|change| change.kind() == kind)
            .map(|change| u64::from(change.occurrences))
            .sum()
    };
    report.push_str("\n### Finding occurrences\n\n");
    if !delta.complete {
        report.push_str("Comparison incomplete. Counts cover only the available evidence.\n\n");
    }
    report.push_str("| Introduced | Resolved | Severity changed | Subject removed | Carried forward | Unknown | Unchanged |\n| ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    writeln!(
        report,
        "| {} | {} | {} | {} | {} | {} | {} |",
        count(Kind::Introduced),
        count(Kind::Resolved),
        count(Kind::SeverityChanged),
        count(Kind::SubjectRemoved),
        count(Kind::CarriedToSuccessor),
        count(Kind::Unknown) + count(Kind::Unspecified),
        delta.unchanged_count
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use trogon_atlas_proto as pb;

    use super::*;

    const BRANCH: &str = "private-branch";

    fn dry_run(status: Status, verdict: Verdict, reasons: &[Reason]) -> MergeBranchResponse {
        let mut binding = AssessmentBinding {
            branch: BRANCH.into(),
            scope: "*".into(),
            catalogue_revision: format!("sha256:{}", "c".repeat(64)),
            ..Default::default()
        };
        let delta =
            (status != Status::Conflicts && !reasons.contains(&Reason::DeltaMissing)).then(|| {
                binding.baseline_snapshot_id = "private-base".into();
                binding.landed_snapshot_id = "private-landing".into();
                ConsequenceDelta {
                    before_snapshot_id: binding.baseline_snapshot_id.clone(),
                    after_snapshot_id: binding.landed_snapshot_id.clone(),
                    complete: !reasons.contains(&Reason::DeltaIncomplete),
                    ..Default::default()
                }
            });
        MergeBranchResponse {
            status: status as i32,
            consequence_delta: delta,
            change_assessment: Some(pb::ChangeAssessment {
                verdict: verdict as i32,
                reasons: reasons.iter().map(|&r| r as i32).collect(),
                binding: Some(binding),
            }),
            ..Default::default()
        }
    }

    fn report(response: &MergeBranchResponse) -> Result<String> {
        render(response, BRANCH, &"a".repeat(40), &"b".repeat(40))
    }

    #[test]
    fn only_visible_aggregate_counts_and_stable_codes_leave_atlas() -> Result<()> {
        let mut response = dry_run(
            Status::Validated,
            Verdict::NeedsReview,
            &[
                Reason::FindingsIntroduced,
                Reason::FindingsUnknown,
                Reason::DeltaIncomplete,
            ],
        );
        let binding = response
            .change_assessment
            .as_mut()
            .and_then(|a| a.binding.as_mut())
            .context("binding")?;
        binding.scope = "parent=private-owner".into();
        binding.entries.push(pb::AssessmentPin {
            r#ref: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(pb::Id {
                    namespace: "private-name".into(),
                    slug: "private-slug".into(),
                    version: 1,
                }),
            }),
            baseline_etag: String::new(),
        });
        response.validation.push(pb::ValidationIssue {
            severity: pb::validation_issue::Severity::Warning as i32,
            code: "private-code".into(),
            message: "private-text [link](https://example.org)".into(),
            ..Default::default()
        });
        response.unbridged_removals.push(pb::UnbridgedRemoval {
            entity: None,
            remaining_referrers: vec![pb::Reference::default(); 2],
        });
        response.unbridged_removals_incomplete = true;
        response.added_count = 1;
        response.applied_count = 1;
        let delta = response.consequence_delta.as_mut().context("delta")?;
        for (kind, count) in [
            (Kind::Introduced, 2),
            (Kind::Introduced, 3),
            (Kind::Resolved, 4),
            (Kind::Unknown, 1),
        ] {
            delta.changes.push(pb::FindingChange {
                kind: kind as i32,
                occurrences: count,
                check_id: "private-check".into(),
                ..Default::default()
            });
        }
        let body = report(&response)?;
        assert!(body.contains("`needs_review`") && body.contains("`findings_introduced`"));
        assert!(body.contains("1 added") && body.contains("warnings 1"));
        assert!(body.contains("1 still pinned by 2 references (partial scan)"));
        assert!(body.contains("| 5 | 4 | 0 | 0 | 0 | 1 | 0 |"));
        assert!(body.contains("restricted visibility") && body.contains("Comparison incomplete"));
        assert!(!body.contains("private") && !body.contains("https://"));
        Ok(())
    }

    #[test]
    fn conflicts_report_no_fabricated_validation_counts() -> Result<()> {
        let mut response = dry_run(Status::Conflicts, Verdict::Reject, &[Reason::Conflicts]);
        response.conflicts.push(pb::BranchDiffEntry::default());
        let body = report(&response)?;
        assert!(body.contains("`reject`") && body.contains("`conflicts`"));
        assert!(body.contains("did not run"));
        assert!(!body.contains("0 errors") && !body.contains("0 added"));
        Ok(())
    }

    #[test]
    fn blocking_findings_survive_a_missing_delta() -> Result<()> {
        let response = dry_run(
            Status::Invalid,
            Verdict::Reject,
            &[
                Reason::BlockingFindings,
                Reason::DeltaMissing,
                Reason::Unbound,
            ],
        );
        let body = report(&response)?;
        assert!(body.contains("`blocking_findings`") && body.contains("comparison unavailable"));
        assert!(!body.contains("Finding occurrences"));
        Ok(())
    }

    #[test]
    fn refuses_unbound_or_contradictory_land_claims() -> Result<()> {
        let mut response = dry_run(Status::Validated, Verdict::Land, &[]);
        assert!(report(&response)?.contains("`land`"));
        assert!(render(&response, "another", &"a".repeat(40), &"b".repeat(40)).is_err());
        response
            .consequence_delta
            .as_mut()
            .context("delta")?
            .changes
            .push(pb::FindingChange {
                kind: Kind::Introduced as i32,
                occurrences: 1,
                ..Default::default()
            });
        assert!(report(&response).is_err());
        let mut response = dry_run(Status::Validated, Verdict::Land, &[]);
        response
            .consequence_delta
            .as_mut()
            .context("delta")?
            .before_snapshot_id
            .clear();
        assert!(report(&response).is_err());
        response.consequence_delta = None;
        assert!(report(&response).is_err());
        Ok(())
    }

    #[test]
    fn refuses_incompatible_or_missing_assessments() -> Result<()> {
        let mut response = dry_run(
            Status::Validated,
            Verdict::NeedsReview,
            &[Reason::FindingsIntroduced],
        );
        response
            .change_assessment
            .as_mut()
            .context("assessment")?
            .reasons
            .push(999);
        assert!(report(&response).is_err());
        response
            .change_assessment
            .as_mut()
            .context("assessment")?
            .verdict = 999;
        assert!(report(&response).is_err());
        response.change_assessment = None;
        assert!(report(&response).is_err());
        Ok(())
    }
}
