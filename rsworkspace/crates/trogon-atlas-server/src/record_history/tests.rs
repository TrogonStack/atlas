#![allow(clippy::unwrap_used)]

use prost::Message as _;

use super::*;

const LOG: &str = "decisions";

fn policy() -> ApprovalPolicy {
    ApprovalPolicy::parse(&[LOG]).unwrap()
}

fn id(slug: &str, version: u64) -> pb::Id {
    pb::Id {
        namespace: LOG.into(),
        slug: slug.into(),
        version,
    }
}

fn whole(id: pb::Id) -> pb::DocumentSelection {
    pb::DocumentSelection {
        selection: Some(pb::document_selection::Selection::Document(
            pb::DocumentRef { id: Some(id) },
        )),
    }
}

fn document(id: pb::Id, content: &str, files: &[pb::Id]) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::Document(pb::Document {
            id: Some(id),
            body: Some(pb::document::Body::Retained(pb::RetainedDocumentText {
                content: content.into(),
                ..Default::default()
            })),
            related_content: files
                .iter()
                .map(|file| pb::RelatedContent {
                    document: Some(whole(file.clone())),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// Revision `version` of record `queues`, whose text is `queues` at the same
/// version.
fn revision(version: u64, status: DecisionStatus, decided_on: Option<&str>) -> pb::Entity {
    let profile = pb::RecordAnnotation {
        source: Some(pb::RecordSource {
            document: Some(pb::DocumentRef {
                id: Some(id("queues", version)),
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    pb::Entity {
        kind: Some(pb::entity::Kind::Decision(pb::Decision {
            id: Some(id("queues", version)),
            status: status as i32,
            decided_on: decided_on.map(|day| pb::CalendarDate { value: day.into() }),
            metadata: vec![prost_types::Any {
                type_url: "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation".into(),
                value: profile.encode_to_vec(),
            }],
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn accepted(version: u64, day: &str) -> pb::Entity {
    revision(version, DecisionStatus::Accepted, Some(day))
}

fn superseded(version: u64, day: &str) -> pb::Entity {
    revision(version, DecisionStatus::Superseded, Some(day))
}

fn write(entity: &pb::Entity) -> Write<'_> {
    let (kind, id) = match entity.kind.as_ref().unwrap() {
        pb::entity::Kind::Decision(value) => (EntityKind::Decision, value.id.as_ref()),
        pb::entity::Kind::Document(value) => (EntityKind::Document, value.id.as_ref()),
        _ => panic!("a Decision or a Document"),
    };
    Write {
        kind,
        id: id.unwrap(),
        entity: Some(entity),
    }
}

fn land(stored: &[pb::Entity], landing: &[pb::Entity]) -> Result<(), Rule> {
    let writes: Vec<_> = landing.iter().map(write).collect();
    check(&policy(), stored, &writes, true).map_err(|broken| broken.rule)
}

#[test]
fn a_new_revision_lands_with_the_one_it_supersedes() {
    let stored = [accepted(1, "2024-01-01")];
    let next = [superseded(1, "2024-01-01"), accepted(2, "2025-01-01")];
    assert_eq!(land(&[], &stored), Ok(()));
    assert_eq!(land(&stored, &next), Ok(()));
}

#[test]
fn only_the_newest_revision_can_be_in_force() {
    let stored = [accepted(1, "2024-01-01")];
    assert_eq!(
        land(&stored, &[accepted(2, "2025-01-01")]),
        Err(Rule::OneInForce)
    );
    // A proposal would hide the guidance in force, so it stays on its branch.
    let proposal = revision(2, DecisionStatus::Proposed, None);
    assert_eq!(land(&stored, &[proposal]), Err(Rule::OneInForce));
    // A record that was never adopted can still be a proposal on baseline.
    assert_eq!(
        land(&[], &[revision(1, DecisionStatus::Proposed, None)]),
        Ok(())
    );
    // A record can end without a new revision.
    let retired = revision(1, DecisionStatus::Deprecated, Some("2024-01-01"));
    assert_eq!(land(&stored, &[retired]), Ok(()));
}

#[test]
fn a_landing_that_repairs_a_broken_history_is_allowed() {
    let stored = [accepted(1, "2024-01-01"), accepted(2, "2025-01-01")];
    assert_eq!(land(&stored, &[superseded(1, "2024-01-01")]), Ok(()));
}

#[test]
fn an_approved_revision_states_its_day() {
    let undated = [revision(1, DecisionStatus::Accepted, None)];
    assert_eq!(land(&[], &undated), Err(Rule::DateMissing));
    let writes: Vec<_> = undated.iter().map(write).collect();
    assert!(check(&policy(), &[], &writes, false).is_ok(), "a bulk load");
    // An older revision nobody dated does not block the next one, even though
    // marking it superseded writes it again.
    let stored = undated;
    let next = [
        revision(1, DecisionStatus::Superseded, None),
        accepted(2, "2025-01-01"),
    ];
    assert_eq!(land(&stored, &next), Ok(()));
    // A stated day is not taken away again.
    let stored = [accepted(1, "2024-01-01")];
    let next = [
        revision(1, DecisionStatus::Superseded, None),
        accepted(2, "2025-01-01"),
    ];
    assert_eq!(land(&stored, &next), Err(Rule::DateMissing));
}

#[test]
fn a_revision_is_not_decided_before_the_one_it_follows() {
    let stored = [accepted(1, "2024-01-01")];
    let backwards = [superseded(1, "2024-01-01"), accepted(2, "2023-01-01")];
    assert_eq!(land(&stored, &backwards), Err(Rule::DateOrder));
    let same_day = [superseded(1, "2024-01-01"), accepted(2, "2024-01-01")];
    assert_eq!(land(&stored, &same_day), Ok(()));
    // An undated revision in between does not hide the contradiction.
    let stored = [
        superseded(1, "2024-01-01"),
        revision(2, DecisionStatus::Superseded, None),
    ];
    assert_eq!(
        land(&stored, &[accepted(3, "2023-01-01")]),
        Err(Rule::DateOrder)
    );
}

#[test]
fn what_an_older_revision_was_approved_with_cannot_change() {
    let image = id("diagram", 1);
    let stored = [
        superseded(1, "2024-01-01"),
        accepted(2, "2025-01-01"),
        document(id("queues", 1), "Old text", std::slice::from_ref(&image)),
        document(id("queues", 2), "New text", &[id("diagram", 2)]),
        document(image.clone(), "Old image", &[]),
        document(id("diagram", 2), "New image", &[]),
    ];
    for changed in [
        document(id("queues", 1), "Edited text", std::slice::from_ref(&image)),
        document(id("queues", 1), "Old text", &[id("diagram", 2)]),
        document(image.clone(), "Edited image", &[]),
    ] {
        assert_eq!(
            land(&stored, std::slice::from_ref(&changed)),
            Err(Rule::OlderRevisionInUse),
            "{changed:?}"
        );
    }
    let gone = Write {
        kind: EntityKind::Document,
        id: &image,
        entity: None,
    };
    let refused = check(&policy(), &stored, &[gone], true).unwrap_err();
    assert_eq!(refused.rule, Rule::OlderRevisionInUse);
    assert_eq!(refused.id, image);
    // Whoever changes the image may not be allowed to see who uses it.
    assert_eq!(refused.used_by, Some(id("queues", 1)));
    assert!(!refused.message.contains("queues"), "{}", refused.message);

    // The current revision can still be corrected, and a new title changes
    // nothing that was approved.
    let mut titled = document(image, "Old image", &[]);
    if let Some(pb::entity::Kind::Document(value)) = &mut titled.kind {
        value.title = Some(pb::CatalogTitle {
            value: "Message flow".into(),
        });
    }
    for allowed in [
        document(id("queues", 2), "Fixed a typo", &[id("diagram", 2)]),
        document(id("diagram", 2), "Corrected image", &[]),
        titled,
    ] {
        assert_eq!(
            land(&stored, std::slice::from_ref(&allowed)),
            Ok(()),
            "{allowed:?}"
        );
    }
}

#[test]
fn a_file_two_revisions_share_freezes_when_the_newer_one_lands() {
    let image = id("diagram", 1);
    let stored = [
        accepted(1, "2024-01-01"),
        document(id("queues", 1), "Old text", std::slice::from_ref(&image)),
        document(image.clone(), "Old image", &[]),
    ];
    let landing = [
        superseded(1, "2024-01-01"),
        accepted(2, "2025-01-01"),
        document(id("queues", 2), "New text", std::slice::from_ref(&image)),
        document(image, "Edited image", &[]),
    ];
    assert_eq!(land(&stored, &landing), Err(Rule::OlderRevisionInUse));
}

#[test]
fn an_adopted_revision_is_deleted_only_with_its_whole_record() {
    let stored = [superseded(1, "2024-01-01"), accepted(2, "2025-01-01")];
    let (first, second) = (id("queues", 1), id("queues", 2));
    let delete = |id| Write {
        kind: EntityKind::Decision,
        id,
        entity: None,
    };
    let refused = check(&policy(), &stored, &[delete(&first)], true).unwrap_err();
    assert_eq!(refused.rule, Rule::RevisionDeleted);
    assert!(check(&policy(), &stored, &[delete(&first), delete(&second)], true).is_ok());
}

#[test]
fn an_adopted_revision_cannot_claim_it_never_applied() {
    use DecisionStatus::{Deprecated, Proposed, Withdrawn};
    let stored = [superseded(1, "2024-01-01"), accepted(2, "2025-01-01")];
    for status in [Proposed, Withdrawn] {
        for version in [1, 2] {
            assert_eq!(
                land(&stored, &[revision(version, status, None)]),
                Err(Rule::RevisionDeleted),
                "{version} {status:?}"
            );
        }
    }
    assert_eq!(
        land(&stored, &[revision(2, Deprecated, Some("2025-01-01"))]),
        Ok(())
    );
}

#[test]
fn an_older_revision_keeps_the_text_it_names() {
    let repinned = |status, day| {
        let mut entity = revision(1, status, Some(day));
        let Some(pb::entity::Kind::Decision(value)) = &mut entity.kind else {
            unreachable!()
        };
        let other = revision(9, status, Some(day));
        value
            .metadata
            .clone_from(&decision(&other).unwrap().metadata);
        entity
    };
    let stored = [superseded(1, "2024-01-01"), accepted(2, "2025-01-01")];
    let moved = repinned(DecisionStatus::Superseded, "2024-01-01");
    assert_eq!(
        land(&stored, std::slice::from_ref(&moved)),
        Err(Rule::OlderRevisionInUse)
    );
    // It becomes an older revision in the very merge that adds the next one.
    let stored = [accepted(1, "2024-01-01")];
    assert_eq!(
        land(&stored, &[moved, accepted(2, "2025-01-01")]),
        Err(Rule::OlderRevisionInUse)
    );
    // The current one can still name a corrected text.
    let corrected = repinned(DecisionStatus::Accepted, "2024-01-01");
    assert_eq!(land(&stored, &[corrected]), Ok(()));
}

#[test]
fn other_namespaces_and_plain_decisions_are_left_alone() {
    let elsewhere = ApprovalPolicy::parse(&["other"]).unwrap();
    let stored = [accepted(1, "2024-01-01")];
    let second = accepted(2, "2023-01-01");
    assert!(check(&elsewhere, &stored, &[write(&second)], true).is_ok());

    let plain = |version| {
        let mut entity = revision(version, DecisionStatus::Accepted, None);
        if let Some(pb::entity::Kind::Decision(value)) = &mut entity.kind {
            value.metadata.clear();
        }
        entity
    };
    assert_eq!(land(&[plain(1)], &[plain(2)]), Ok(()));
}
