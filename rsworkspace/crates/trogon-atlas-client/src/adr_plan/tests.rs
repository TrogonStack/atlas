#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use super::*;
use crate::manifest;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/adr")
}

fn fixture_sources() -> Vec<SourceFile> {
    let mut names: Vec<_> = std::fs::read_dir(fixture_dir().join("log"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| SourceFile {
            content: std::fs::read_to_string(fixture_dir().join("log").join(&name)).unwrap(),
            name,
        })
        .collect()
}

fn fixture_mapping() -> Mapping {
    Mapping::parse(&std::fs::read_to_string(fixture_dir().join("mapping.yaml")).unwrap()).unwrap()
}

fn run(sources: &[SourceFile], mapping: &Mapping) -> PlanOutput {
    plan_records(&PlanRequest {
        log: "platform",
        namespace: "platform",
        sources,
        skipped_sources: &[],
        mapping,
    })
    .unwrap()
}

fn source(name: &str, content: &str) -> SourceFile {
    SourceFile {
        name: name.to_string(),
        content: content.to_string(),
    }
}

fn nygard(number: &str, status: &str, extra: &str) -> String {
    format!(
        "# {number}. Choice {number}\n\n## Status\n\n{status}\n{extra}\n## Context\n\nThe question for {number}.\n\n## Decision\n\nWe will decide {number}.\n\n## Consequences\n\nIt helps.\n"
    )
}

const SUBJECT: &str = "version: 1\nsubjects:\n  - kind: event\n    namespace: platform\n    slug: receipt\n    version: 1\n";

fn mapping_for(ids: &[&str]) -> Mapping {
    let mut mapping = Mapping::parse(SUBJECT).unwrap();
    for id in ids {
        mapping.records.insert(
            (*id).to_string(),
            RecordInput {
                consequences: BTreeMap::from([("1".to_string(), "benefit".to_string())]),
                ..RecordInput::default()
            },
        );
    }
    mapping
}

fn mapping_with_subject() -> Mapping {
    mapping_for(&["0001", "0002"])
}

fn left_out_classes(output: &PlanOutput, record_id: &str) -> Vec<GapClass> {
    output
        .report
        .left_out
        .iter()
        .find(|row| row.record_id.as_deref() == Some(record_id))
        .unwrap_or_else(|| panic!("record {record_id} was not left out"))
        .gaps
        .iter()
        .map(|gap| gap.class)
        .collect()
}

fn planned_ids(output: &PlanOutput) -> Vec<&str> {
    output
        .report
        .planned
        .iter()
        .map(|row| row.record_id.as_str())
        .collect()
}

#[test]
fn fixture_log_plans_both_templates_and_leaves_gaps_out() {
    let output = run(&fixture_sources(), &fixture_mapping());
    assert_eq!(
        planned_ids(&output),
        ["0001", "0002", "0003", "0004", "0005"]
    );
    assert_eq!(output.report.left_out.len(), 2);
    assert_eq!(
        left_out_classes(&output, "0006"),
        [GapClass::ConsequenceKinds]
    );
    assert_eq!(
        left_out_classes(&output, "0007"),
        [GapClass::DependsOnLeftOut]
    );
    let templates: Vec<_> = output
        .report
        .planned
        .iter()
        .map(|row| row.template.name())
        .collect();
    assert_eq!(templates, ["nygard", "nygard", "nygard", "madr", "madr"]);
}

#[test]
fn fixture_manifests_load_and_pass_the_record_profile_checks() {
    let output = run(&fixture_sources(), &fixture_mapping());
    let loaded = manifest::parse_str(&output.manifests, "plan.yaml").unwrap();
    assert_eq!(loaded.len(), output.report.planned.len() * 2);
    for item in &loaded {
        trogon_atlas_core::agent_metadata::validate(&item.entity).unwrap();
        trogon_atlas_core::decision_document::validate_values(&item.entity).unwrap();
    }
}

#[test]
fn superseded_is_native_only_when_the_chain_ends_accepted() {
    let output = run(&fixture_sources(), &fixture_mapping());
    let status = |id: &str| {
        output
            .report
            .planned
            .iter()
            .find(|row| row.record_id == id)
            .unwrap()
            .status
    };
    assert_eq!(status("0002"), NativeStatus::Superseded);
    assert_eq!(status("0004"), NativeStatus::Accepted);
    assert_eq!(status("0005"), NativeStatus::Proposed);
}

#[test]
fn rerun_on_unchanged_input_is_byte_identical() {
    let first = run(&fixture_sources(), &fixture_mapping());
    let second = run(&fixture_sources(), &fixture_mapping());
    assert_eq!(first.manifests, second.manifests);
    assert_eq!(
        serde_json::to_string(&first.report).unwrap(),
        serde_json::to_string(&second.report).unwrap()
    );
}

#[test]
fn input_order_does_not_change_the_output() {
    let mut reversed = fixture_sources();
    reversed.reverse();
    let forward = run(&fixture_sources(), &fixture_mapping());
    let backward = run(&reversed, &fixture_mapping());
    assert_eq!(forward.manifests, backward.manifests);
}

#[test]
fn changed_file_keeps_identity_and_changes_body_and_digest() {
    let mapping = mapping_with_subject();
    let before = run(
        &[source("0001-a.md", &nygard("1", "Accepted", ""))],
        &mapping,
    );
    let edited =
        nygard("1", "Accepted", "").replace("We will decide 1.", "We will decide 1 differently.");
    let after = run(&[source("0001-a.md", &edited)], &mapping);
    assert_ne!(before.manifests, after.manifests);
    let ids = |output: &PlanOutput| {
        let row = &output.report.planned[0];
        (row.decision.clone(), row.document.clone())
    };
    assert_eq!(ids(&before), ids(&after));
    let digest_of = |output: &PlanOutput| {
        let loaded = manifest::parse_str(&output.manifests, "p.yaml").unwrap();
        loaded
            .iter()
            .find_map(|item| match &item.entity.kind {
                Some(trogon_atlas_proto::entity::Kind::Document(doc)) => match &doc.body {
                    Some(trogon_atlas_proto::document::Body::Retained(body)) => {
                        Some(body.digest.clone())
                    }
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    };
    assert_ne!(digest_of(&before), digest_of(&after));
}

#[test]
fn slug_is_log_and_record_id_and_ids_are_deterministic() {
    let output = run(&fixture_sources(), &fixture_mapping());
    let row = output
        .report
        .planned
        .iter()
        .find(|row| row.record_id == "0004")
        .unwrap();
    assert_eq!(row.decision, "platform-0004");
    assert_eq!(row.document, "platform-0004");
}

#[test]
fn record_without_subjects_is_left_out() {
    let output = run(
        &[source("0001-a.md", &nygard("1", "Accepted", ""))],
        &Mapping::empty(),
    );
    assert!(output.report.planned.is_empty());
    assert!(left_out_classes(&output, "0001").contains(&GapClass::Subjects));
}

#[test]
fn per_record_subjects_override_the_default() {
    let mapping = Mapping::parse(
        "version: 1\nrecords:\n  \"0001\":\n    subjects:\n      - kind: event\n        namespace: platform\n        slug: receipt\n        version: 1\n    consequences:\n      \"1\": benefit\n",
    )
    .unwrap();
    let output = run(
        &[source("0001-a.md", &nygard("1", "Accepted", ""))],
        &mapping,
    );
    assert_eq!(planned_ids(&output), ["0001"]);
}

#[test]
fn unknown_status_is_left_out_unless_the_mapping_overrides_it() {
    let sources = [source("0001-a.md", &nygard("1", "Obsolete", ""))];
    let output = run(&sources, &mapping_with_subject());
    assert_eq!(
        left_out_classes(&output, "0001"),
        [GapClass::UnmappedStatus]
    );

    let mut mapping = mapping_with_subject();
    mapping.records.get_mut("0001").unwrap().status = Some("withdrawn".to_string());
    let output = run(&sources, &mapping);
    assert_eq!(planned_ids(&output), ["0001"]);
    let row = &output.report.planned[0];
    assert!(row
        .values
        .iter()
        .any(|value| value.field == "status" && value.origin == Origin::ReviewerSupplied));
}

fn planned_status(output: &PlanOutput, record_id: &str) -> NativeStatus {
    output
        .report
        .planned
        .iter()
        .find(|row| row.record_id == record_id)
        .unwrap_or_else(|| panic!("record {record_id} was not planned"))
        .status
}

#[test]
fn a_deprecated_label_maps_to_the_native_status_without_a_lifecycle_annotation() {
    let sources = [source("0001-a.md", &nygard("1", "Deprecated", ""))];
    let output = run(&sources, &mapping_with_subject());
    assert_eq!(planned_ids(&output), ["0001"]);
    assert_eq!(planned_status(&output, "0001"), NativeStatus::Deprecated);
    assert!(output.report.planned[0].values.iter().any(|value| {
        value.field == "status"
            && value.origin == Origin::SourceDerived
            && value.detail.as_deref() == Some("\"Deprecated\" maps to deprecated")
    }));
    assert!(output.manifests.contains("DECISION_STATUS_DEPRECATED"));
    assert!(!output.manifests.contains("LifecycleAnnotation"));
    assert!(!output.manifests.to_ascii_lowercase().contains("lifecycle"));
    let loaded = manifest::parse_str(&output.manifests, "plan.yaml").unwrap();
    for item in &loaded {
        trogon_atlas_core::decision_document::validate_values(&item.entity).unwrap();
    }
}

#[test]
fn a_deprecated_record_that_names_a_replacement_is_a_gap_for_the_reviewer() {
    let old = nygard("1", "Deprecated", "\nSuperseded by [2. Next](0002-b.md)\n");
    let next = nygard("2", "Accepted", "");
    let sources = [source("0001-a.md", &old), source("0002-b.md", &next)];
    let output = run(&sources, &mapping_with_subject());
    assert_eq!(planned_ids(&output), ["0002"]);
    assert_eq!(
        left_out_classes(&output, "0001"),
        [GapClass::UnmappedStatus]
    );
    assert!(left_out_detail(&output, "0001").contains("names a replacement"));

    let mut mapping = mapping_with_subject();
    mapping.records.get_mut("0001").unwrap().status = Some("superseded".to_string());
    let output = run(&sources, &mapping);
    assert_eq!(planned_status(&output, "0001"), NativeStatus::Superseded);
    assert!(output.manifests.contains("replacedBy"));

    let mut mapping = mapping_with_subject();
    mapping.records.get_mut("0001").unwrap().status = Some("deprecated".to_string());
    let output = run(&sources, &mapping);
    assert_eq!(planned_status(&output, "0001"), NativeStatus::Deprecated);
    assert!(!output.manifests.contains("replacedBy"));
}

#[test]
fn a_replacement_chain_may_end_at_a_deprecated_record() {
    let old = nygard("1", "Superseded by [2. Next](0002-b.md)", "");
    let next = nygard("2", "Deprecated", "");
    let output = run(
        &[source("0001-a.md", &old), source("0002-b.md", &next)],
        &mapping_with_subject(),
    );
    assert_eq!(planned_ids(&output), ["0001", "0002"]);
    assert_eq!(planned_status(&output, "0001"), NativeStatus::Superseded);
    assert_eq!(planned_status(&output, "0002"), NativeStatus::Deprecated);
}

#[test]
fn unresolved_link_is_left_out_and_dependents_follow() {
    let missing = nygard("1", "Superseded by [9. Gone](0009-gone.md)", "");
    let dependent = nygard("2", "Accepted", "\nAmends [1. Choice](0001-a.md)\n");
    let output = run(
        &[
            source("0001-a.md", &missing),
            source("0002-b.md", &dependent),
        ],
        &mapping_with_subject(),
    );
    assert!(output.report.planned.is_empty());
    assert_eq!(
        left_out_classes(&output, "0001"),
        [GapClass::UnresolvedLinks]
    );
    assert_eq!(
        left_out_classes(&output, "0002"),
        [GapClass::DependsOnLeftOut]
    );
}

#[test]
fn external_record_reference_resolves_and_is_reported_unchecked() {
    let text = nygard("1", "Superseded by [9. Elsewhere](0009-elsewhere.md)", "");
    let mut mapping = mapping_with_subject();
    mapping.external_records.insert(
        "0009".to_string(),
        ExactId {
            namespace: "platform".to_string(),
            slug: "elsewhere-9".to_string(),
            version: 1,
        },
    );
    let output = run(&[source("0001-a.md", &text)], &mapping);
    assert_eq!(planned_ids(&output), ["0001"]);
    assert_eq!(output.report.planned[0].unchecked_references.len(), 1);
    assert!(output.report.offline);
}

#[test]
fn superseded_by_a_non_accepted_record_is_left_out() {
    let old = nygard("1", "Superseded by [2. Next](0002-b.md)", "");
    let next = nygard("2", "Proposed", "");
    let output = run(
        &[source("0001-a.md", &old), source("0002-b.md", &next)],
        &mapping_with_subject(),
    );
    assert_eq!(planned_ids(&output), ["0002"]);
    assert_eq!(
        left_out_classes(&output, "0001"),
        [GapClass::UnresolvedLinks]
    );
}

#[test]
fn supersede_loop_is_left_out() {
    let one = nygard("1", "Superseded by [2. B](0002-b.md)", "");
    let two = nygard("2", "Superseded by [1. A](0001-a.md)", "");
    let output = run(
        &[source("0001-a.md", &one), source("0002-b.md", &two)],
        &mapping_with_subject(),
    );
    assert!(output.report.planned.is_empty());
}

#[test]
fn missing_required_text_is_left_out() {
    let text = "# 1. Choice\n\n## Status\n\nAccepted\n\n## Context\n\nOnly context.\n";
    let output = run(&[source("0001-a.md", text)], &mapping_with_subject());
    assert!(left_out_classes(&output, "0001").contains(&GapClass::MissingRequiredText));
}

#[test]
fn files_without_a_number_are_unusable() {
    let output = run(
        &[source("notes.md", "# Notes\n\nNothing numbered here.\n")],
        &mapping_with_subject(),
    );
    assert_eq!(output.report.left_out.len(), 1);
    assert_eq!(
        output.report.left_out[0].gaps[0].class,
        GapClass::UnusableIdentifier
    );
}

#[test]
fn duplicate_record_ids_leave_every_claimant_out() {
    let output = run(
        &[
            source("0001-a.md", &nygard("1", "Accepted", "")),
            source("0001-b.md", &nygard("1", "Accepted", "")),
        ],
        &mapping_with_subject(),
    );
    assert!(output.report.planned.is_empty());
    assert_eq!(output.report.left_out.len(), 2);
}

#[test]
fn oversized_content_is_left_out() {
    let big = "x".repeat(MAX_RETAINED_BYTES + 1);
    let text = format!(
        "# 1. Choice\n\n## Status\n\nAccepted\n\n## Context\n\nQ.\n\n## Decision\n\nD.\n\n## Consequences\n\nC.\n\n{big}\n"
    );
    let output = run(&[source("0001-a.md", &text)], &mapping_with_subject());
    assert!(left_out_classes(&output, "0001").contains(&GapClass::OversizedContent));
}

fn duplicate_mapping() -> Mapping {
    let mut mapping = mapping_with_subject();
    mapping.records.get_mut("0001").unwrap().consequences = BTreeMap::from([
        ("1".to_string(), "benefit".to_string()),
        ("2".to_string(), "benefit".to_string()),
    ]);
    mapping
}

#[test]
fn duplicate_consequences_are_invalid_content() {
    let text = "# 1. Choice\n\n## Status\n\nAccepted\n\n## Context\n\nQ.\n\n## Decision\n\nD.\n\n## Consequences\n\n* Same.\n* Same.\n";
    let output = run(&[source("0001-a.md", text)], &duplicate_mapping());
    assert!(left_out_classes(&output, "0001").contains(&GapClass::InvalidContent));
}

#[test]
fn consequence_kinds_come_from_the_madr_prefix_or_the_mapping() {
    let text = "---\nstatus: accepted\n---\n\n# Choice\n\n## Context and Problem Statement\n\nQ.\n\n## Considered Options\n\n* A\n* B\n\n## Decision Outcome\n\nChosen option: \"A\", because it is best.\n\n### Consequences\n\n* Good, because fast\n* Plain note\n";
    let output = run(&[source("0007-a.md", text)], &mapping_with_subject());
    assert_eq!(
        left_out_classes(&output, "0007"),
        [GapClass::ConsequenceKinds]
    );

    let mut mapping = mapping_with_subject();
    mapping.records.insert(
        "0007".to_string(),
        RecordInput {
            consequences: BTreeMap::from([("2".to_string(), "risk".to_string())]),
            ..RecordInput::default()
        },
    );
    let output = run(&[source("0007-a.md", text)], &mapping);
    assert_eq!(planned_ids(&output), ["0007"]);
}

#[test]
fn madr_neutral_bullets_and_the_neutral_mapping_kind_plan_neutral_consequences() {
    let text = "---\nstatus: accepted\n---\n\n# Choice\n\n## Context and Problem Statement\n\nQ.\n\n## Considered Options\n\n* A\n* B\n\n## Decision Outcome\n\nChosen option: \"A\", because it is best.\n\n### Consequences\n\n* Neutral, because logs move to a new index\n* Neutral note\n";
    let output = run(&[source("0007-a.md", text)], &mapping_with_subject());
    assert_eq!(
        left_out_classes(&output, "0007"),
        [GapClass::ConsequenceKinds]
    );
    assert!(left_out_detail(&output, "0007").contains("2 (\"Neutral note\")"));

    let mut mapping = mapping_with_subject();
    mapping.records.insert(
        "0007".to_string(),
        RecordInput {
            consequences: BTreeMap::from([("2".to_string(), "neutral".to_string())]),
            ..RecordInput::default()
        },
    );
    let output = run(&[source("0007-a.md", text)], &mapping);
    assert_eq!(planned_ids(&output), ["0007"]);
    assert_eq!(output.manifests.matches("KIND_NEUTRAL").count(), 2);
    let loaded = manifest::parse_str(&output.manifests, "plan.yaml").unwrap();
    for item in &loaded {
        trogon_atlas_core::decision_document::validate_values(&item.entity).unwrap();
    }
}

fn participants_of(output: &PlanOutput, slug: &str) -> Vec<trogon_atlas_proto::RecordParticipant> {
    let loaded = manifest::parse_str(&output.manifests, "plan.yaml").unwrap();
    let item = loaded
        .iter()
        .find(|item| {
            item.id.slug == slug
                && matches!(
                    item.entity.kind,
                    Some(trogon_atlas_proto::entity::Kind::Decision(_))
                )
        })
        .unwrap();
    trogon_atlas_core::agent_metadata::record_profile(&item.entity)
        .unwrap()
        .unwrap()
        .participants
}

fn madr(consulted: &str, informed: &str) -> String {
    format!(
        "---\nstatus: accepted\ndate: 2024-03-01\nconsulted: {consulted}\ninformed: {informed}\n---\n# Choose a queue\n\n## Context and Problem Statement\n\nWe need a queue.\n\n## Considered Options\n\n* Kafka\n* NATS\n\n## Decision Outcome\n\nChosen option: \"NATS\", because it is small.\n\n### Consequences\n\n* Good, because it is fast.\n"
    )
}

fn person_mapping(names: &[&str]) -> Mapping {
    let mut mapping = mapping_with_subject();
    for (index, name) in names.iter().enumerate() {
        mapping.people.insert(
            (*name).to_string(),
            PersonInput {
                person: Some(ExactId {
                    namespace: "platform".into(),
                    slug: format!("p{index}"),
                    version: 1,
                }),
                team: None,
            },
        );
    }
    mapping
}

#[test]
fn madr_consulted_and_informed_become_participants() {
    use trogon_atlas_proto::{record_participant::Assignee, ParticipantRole};
    let output = run(&fixture_sources(), &fixture_mapping());
    assert!(!output.report.render_text().contains("not planned"));
    let found = participants_of(&output, "platform-0004");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].role, ParticipantRole::Consulted as i32);
    assert!(matches!(found[0].assignee, Some(Assignee::Person(_))));
    assert_eq!(found[1].role, ParticipantRole::Informed as i32);
    assert!(matches!(found[1].assignee, Some(Assignee::Team(_))));
    assert!(found
        .iter()
        .all(|p| p.verdict == 0 && p.verdict_on.is_none()));
}

#[test]
fn unresolved_consulted_and_informed_names_are_gaps() {
    let mapping = person_mapping(&["Known"]);
    let output = run(
        &[source("0001-a.md", &madr("Known, Stranger", "Nobody"))],
        &mapping,
    );
    assert_eq!(left_out_classes(&output, "0001").len(), 2);
    assert!(left_out_classes(&output, "0001")
        .iter()
        .all(|class| *class == GapClass::UnresolvedLinks));
}

#[test]
fn duplicate_participants_collapse() {
    let mapping = person_mapping(&["Ada"]);
    let output = run(&[source("0001-a.md", &madr("Ada, Ada", "Ada"))], &mapping);
    let found = participants_of(&output, "platform-0001");
    assert_eq!(found.len(), 2);
}

#[test]
fn more_than_the_participant_limit_is_a_gap() {
    let names: Vec<String> = (0..=128).map(|n| format!("N{n}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mapping = person_mapping(&refs);
    let output = run(
        &[source("0001-a.md", &madr(&names.join(", "), ""))],
        &mapping,
    );
    assert_eq!(
        left_out_classes(&output, "0001"),
        [GapClass::OversizedContent]
    );
}

#[test]
fn unused_mapping_entries_are_reported() {
    let mut mapping = mapping_with_subject();
    mapping
        .records
        .insert("99".to_string(), RecordInput::default());
    let output = run(
        &[source("0001-a.md", &nygard("1", "Accepted", ""))],
        &mapping,
    );
    assert!(output
        .report
        .unused_mapping
        .iter()
        .any(|row| row.contains("99")));
}

#[test]
fn input_limits_are_enforced() {
    let mapping = mapping_with_subject();
    let many: Vec<_> = (0..=MAX_FILES)
        .map(|index| source(&format!("{index:04}-a.md"), "x"))
        .collect();
    let error = plan_records(&PlanRequest {
        log: "platform",
        namespace: "platform",
        sources: &many,
        skipped_sources: &[],
        mapping: &mapping,
    })
    .unwrap_err();
    assert!(error.to_string().contains("source files"));

    let bytes = [source("0001-a.md", &"x".repeat(MAX_TOTAL_BYTES + 1))];
    let error = plan_records(&PlanRequest {
        log: "platform",
        namespace: "platform",
        sources: &bytes,
        skipped_sources: &[],
        mapping: &mapping,
    })
    .unwrap_err();
    assert!(error.to_string().contains("source bytes"));
}

#[test]
fn duplicate_names_and_bad_log_are_rejected() {
    let mapping = mapping_with_subject();
    let twice = [source("./0001-a.md", "x"), source("0001-a.md", "x")];
    assert!(plan_records(&PlanRequest {
        log: "platform",
        namespace: "platform",
        sources: &twice,
        skipped_sources: &[],
        mapping: &mapping,
    })
    .is_err());
    assert!(plan_records(&PlanRequest {
        log: "bad/log",
        namespace: "platform",
        sources: &[],
        skipped_sources: &[],
        mapping: &mapping,
    })
    .is_err());
}

#[test]
fn report_text_marks_origin_and_offline() {
    let output = run(&fixture_sources(), &fixture_mapping());
    let text = output.report.render_text();
    assert!(text.contains("reviewer-supplied"));
    assert!(text.contains("source-derived"));
    assert!(text.contains("offline"));
}

#[test]
fn deciders_from_madr_map_to_person_and_team() {
    let output = run(&fixture_sources(), &fixture_mapping());
    let loaded = manifest::parse_str(&output.manifests, "plan.yaml").unwrap();
    let makers = loaded
        .iter()
        .find_map(|item| match &item.entity.kind {
            Some(trogon_atlas_proto::entity::Kind::Decision(decision))
                if item.id.slug == "platform-0004" =>
            {
                Some(decision.decision_makers.len())
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(makers, 2);
}

fn left_out_detail(output: &PlanOutput, record_id: &str) -> String {
    output
        .report
        .left_out
        .iter()
        .find(|row| row.record_id.as_deref() == Some(record_id))
        .unwrap()
        .gaps
        .iter()
        .map(|gap| gap.detail.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn external(slug: &str) -> ExactId {
    ExactId {
        namespace: "platform".to_string(),
        slug: slug.to_string(),
        version: 1,
    }
}

#[test]
fn a_numbered_link_target_decides_over_the_label_digits() {
    let old = nygard("1", "Superseded by [Adopt HTTP/2 over 3](0002-b.md)", "");
    let output = run(
        &[
            source("0001-a.md", &old),
            source("0002-b.md", &nygard("2", "Accepted", "")),
            source("0003-c.md", &nygard("3", "Proposed", "")),
        ],
        &mapping_with_subject(),
    );
    let row = output
        .report
        .planned
        .iter()
        .find(|row| row.record_id == "0001")
        .unwrap();
    assert_eq!(row.status, NativeStatus::Superseded);
}

#[test]
fn a_numbered_link_target_outside_the_plan_is_not_rescued_by_the_label() {
    let old = nygard("1", "Superseded by [Adopt HTTP/2](0012-http2.md)", "");
    let output = run(
        &[
            source("0001-a.md", &old),
            source("0002-b.md", &nygard("2", "Accepted", "")),
        ],
        &mapping_with_subject(),
    );
    assert_eq!(
        left_out_classes(&output, "0001"),
        [GapClass::UnresolvedLinks]
    );
}

#[test]
fn absolute_urls_are_not_file_references() {
    for url in ["https://x/docs/0002-b.md", "//x/docs/0002-b.md"] {
        let old = nygard("1", &format!("Superseded by [Next]({url})"), "");
        let output = run(
            &[
                source("0001-a.md", &old),
                source("0002-b.md", &nygard("2", "Accepted", "")),
            ],
            &mapping_with_subject(),
        );
        assert_eq!(
            left_out_classes(&output, "0001"),
            [GapClass::UnresolvedLinks]
        );
    }
}

#[test]
fn bare_status_text_with_several_candidates_is_an_unresolved_link() {
    let old = nygard("1", "superseded by ADR-0009 (2024-03-01)", "");
    let sources = [
        source("0001-a.md", &old),
        source("03-c.md", &nygard("03", "Accepted", "")),
    ];
    let mut mapping = mapping_with_subject();
    mapping
        .external_records
        .insert("0009".to_string(), external("nine"));
    let output = run(&sources, &mapping);
    assert_eq!(
        left_out_classes(&output, "0001"),
        [GapClass::UnresolvedLinks]
    );
    let detail = left_out_detail(&output, "0001");
    assert!(detail.contains("0009") && detail.contains("03"), "{detail}");
}

#[test]
fn bare_status_text_with_one_matching_candidate_resolves() {
    let old = nygard("1", "superseded by ADR-0009 (2024-03-01)", "");
    let mut mapping = mapping_with_subject();
    mapping
        .external_records
        .insert("0009".to_string(), external("nine"));
    let output = run(&[source("0001-a.md", &old)], &mapping);
    assert_eq!(planned_ids(&output), ["0001"]);
}

#[test]
fn the_duplicate_identifier_gap_lists_files_in_name_order() {
    let a = source("0001-a.md", &nygard("1", "Accepted", ""));
    let b = source("0001-b.md", &nygard("1", "Accepted", ""));
    let forward = run(&[a.clone(), b.clone()], &mapping_with_subject());
    let backward = run(&[b, a], &mapping_with_subject());
    assert!(left_out_detail(&forward, "0001").ends_with("0001-a.md, 0001-b.md"));
    assert_eq!(
        left_out_detail(&forward, "0001"),
        left_out_detail(&backward, "0001")
    );
}

#[test]
fn a_consequence_mapping_past_the_last_consequence_is_unused() {
    let mut mapping = mapping_with_subject();
    mapping
        .records
        .get_mut("0001")
        .unwrap()
        .consequences
        .insert("2".to_string(), "cost".to_string());
    let output = run(
        &[source("0001-a.md", &nygard("1", "Accepted", ""))],
        &mapping,
    );
    assert!(output
        .report
        .unused_mapping
        .iter()
        .any(|row| row.contains("consequences") && row.contains("\"2\"")));
    assert!(!output
        .report
        .unused_mapping
        .iter()
        .any(|row| row.contains("consequences[\"1\"]")));
}

fn record_id_detail(output: &PlanOutput) -> String {
    output.report.planned[0]
        .values
        .iter()
        .find(|value| value.field == "record_id")
        .and_then(|value| value.detail.clone())
        .unwrap()
}

#[test]
fn the_file_name_number_decides_over_the_heading() {
    let output = run(
        &[source("0005-a.md", &nygard("5", "Accepted", ""))],
        &mapping_for(&["0005"]),
    );
    assert_eq!(planned_ids(&output), ["0005"]);
    assert_eq!(output.report.planned[0].decision, "platform-0005");
    assert!(record_id_detail(&output).contains("file name number"));
}

#[test]
fn a_file_without_a_number_takes_the_heading_number() {
    let output = run(
        &[source("use-x.md", &nygard("12", "Accepted", ""))],
        &mapping_for(&["12"]),
    );
    assert_eq!(planned_ids(&output), ["12"]);
    assert!(record_id_detail(&output).contains("heading number"));
}

#[test]
fn a_heading_number_that_differs_from_the_file_name_is_left_out() {
    let output = run(
        &[source("0005-a.md", &nygard("6", "Accepted", ""))],
        &mapping_for(&["0005", "6"]),
    );
    assert!(output.report.planned.is_empty());
    assert_eq!(
        left_out_classes(&output, "0005"),
        [GapClass::UnusableIdentifier]
    );
    let detail = left_out_detail(&output, "0005");
    assert!(
        detail.contains("\"0005\"") && detail.contains("\"6\""),
        "{detail}"
    );
}

#[test]
fn two_spellings_of_one_number_collide() {
    let output = run(
        &[
            source("0007-a.md", &nygard("7", "Accepted", "")),
            source("7-b.md", &nygard("7", "Accepted", "")),
        ],
        &mapping_for(&["0007", "7"]),
    );
    assert!(output.report.planned.is_empty());
    assert_eq!(
        left_out_classes(&output, "0007"),
        [GapClass::UnusableIdentifier]
    );
    assert_eq!(
        left_out_classes(&output, "7"),
        [GapClass::UnusableIdentifier]
    );
    let detail = left_out_detail(&output, "7");
    assert!(
        detail.contains("0007 and 7") && detail.ends_with("0007-a.md, 7-b.md"),
        "{detail}"
    );
}

#[test]
fn planned_and_left_out_records_follow_natural_order() {
    let sources = [
        source("10-b.md", &nygard("10", "Accepted", "")),
        source("9-a.md", &nygard("9", "Accepted", "")),
        source("0002-c.md", &nygard("2", "Accepted", "")),
    ];
    let output = run(&sources, &mapping_for(&["10", "9", "0002"]));
    assert_eq!(planned_ids(&output), ["0002", "9", "10"]);
    let position = |slug: &str| output.manifests.find(slug).unwrap();
    assert!(position("platform-0002") < position("platform-9"));
    assert!(position("platform-9") < position("platform-10"));

    let output = run(&sources, &Mapping::empty());
    let left_out: Vec<_> = output
        .report
        .left_out
        .iter()
        .map(|row| row.record_id.as_deref().unwrap())
        .collect();
    assert_eq!(left_out, ["0002", "9", "10"]);
}

#[test]
fn directory_sources_match_the_markdown_extension_in_any_case() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("0003-x.MD"), "# 3. X\n").unwrap();
    std::fs::write(dir.path().join("0004-y.md"), "# 4. Y\n").unwrap();
    std::fs::write(dir.path().join("notes.txt"), "no").unwrap();
    let sources = read_sources(&[dir.path().to_path_buf()]).unwrap();
    assert_eq!(sources.files.len(), 2);
    assert_eq!(sources.skipped, Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_skipped_and_listed() {
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("0009-elsewhere.md"), "# 9. Elsewhere\n").unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("0001-a.md"), "# 1. A\n").unwrap();
    let file_link = dir.path().join("0002-link.md");
    symlink(outside.path().join("0009-elsewhere.md"), &file_link).unwrap();
    let dangling = dir.path().join("0003-dangling.md");
    symlink(dir.path().join("missing.md"), &dangling).unwrap();
    let dir_link_in_scan = dir.path().join("more.md");
    symlink(outside.path(), &dir_link_in_scan).unwrap();
    let dir_link = dir.path().join("linked-dir");
    symlink(outside.path(), &dir_link).unwrap();

    let scanned = read_sources(&[
        dir.path().to_path_buf(),
        dir_link.clone(),
        file_link.clone(),
    ])
    .unwrap();
    let names: Vec<_> = scanned
        .files
        .iter()
        .map(|file| file.name.as_str())
        .collect();
    assert_eq!(names, [dir.path().join("0001-a.md").to_str().unwrap()]);
    let display = |path: &std::path::Path| path.to_str().unwrap().to_string();
    assert_eq!(
        scanned.skipped,
        [
            display(&file_link),
            display(&dangling),
            display(&dir_link),
            display(&dir_link_in_scan),
        ]
    );

    let output = plan_records(&PlanRequest {
        log: "platform",
        namespace: "platform",
        sources: &scanned.files,
        skipped_sources: &scanned.skipped,
        mapping: &mapping_for(&["0001"]),
    })
    .unwrap();
    assert_eq!(output.report.skipped_sources, scanned.skipped);
    let text = output.report.render_text();
    assert!(text.contains("Skipped sources"), "{text}");
    for path in &scanned.skipped {
        assert!(text.contains(path.as_str()), "{text}");
    }
    let json = serde_json::to_value(&output.report).unwrap();
    assert_eq!(json["skipped_sources"].as_array().unwrap().len(), 4);
}

#[cfg(unix)]
#[test]
fn a_linked_directory_named_with_a_trailing_separator_is_still_skipped() {
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("0009-elsewhere.md"), "# 9. Elsewhere\n").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let dir_link = dir.path().join("linked-dir");
    symlink(outside.path(), &dir_link).unwrap();
    let with_slash = std::path::PathBuf::from(format!("{}/", dir_link.display()));
    let with_dot = dir_link.join(".");

    let scanned = read_sources(&[with_slash.clone(), with_dot.clone()]).unwrap();
    assert!(scanned.files.is_empty(), "{:?}", scanned.files);
    let display = |path: &std::path::Path| path.to_str().unwrap().to_string();
    assert_eq!(scanned.skipped, [display(&with_slash), display(&with_dot)]);
}
