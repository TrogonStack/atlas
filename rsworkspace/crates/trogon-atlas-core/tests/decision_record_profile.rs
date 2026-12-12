#![allow(clippy::unwrap_used)]
use prost::Message;
use trogon_atlas_core::{
    agent_metadata::{has_native_additions, is_native_addition, record_source_document, validate},
    outbound_refs,
    refs::{retarget_refs, try_retarget_refs},
};
use trogon_atlas_proto::*;

const RECORD: &str = "trogonatlas.adr.v1alpha1.RecordAnnotation";

fn any(name: &str, value: Vec<u8>) -> prost_types::Any {
    prost_types::Any {
        type_url: format!("type.googleapis.com/{name}"),
        value,
    }
}

fn document_id(slug: &str) -> Id {
    Id {
        namespace: "adr".into(),
        slug: slug.into(),
        version: 1,
    }
}

fn selection(slug: &str) -> DocumentSelection {
    DocumentSelection {
        selection: Some(document_selection::Selection::Document(DocumentRef {
            id: Some(document_id(slug)),
        })),
    }
}

fn digest() -> Sha256Digest {
    Sha256Digest {
        value: "a".repeat(64),
    }
}

fn profile() -> RecordAnnotation {
    RecordAnnotation {
        log: Some(LogName {
            value: "platform".into(),
        }),
        record_id: Some(RecordId {
            value: "0007".into(),
        }),
        source: Some(RecordSource {
            document: Some(DocumentRef {
                id: Some(document_id("platform-0007")),
            }),
            digest: Some(digest()),
        }),
        ..Default::default()
    }
}

fn decision_with(metadata: Vec<prost_types::Any>, documents: &[&str]) -> Entity {
    Entity {
        kind: Some(entity::Kind::Decision(Decision {
            metadata,
            documents: documents
                .iter()
                .map(|slug| SupportingDocument {
                    document: Some(selection(slug)),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn decision(record: &RecordAnnotation) -> Entity {
    decision_with(
        vec![any(RECORD, record.encode_to_vec())],
        &["platform-0007"],
    )
}

#[test]
fn valid_profile_is_accepted_with_and_without_optional_values() {
    assert!(validate(&decision(&profile())).is_ok());
    let mut full = profile();
    full.source_status = Some(SourceStatusLabel {
        value: "Accepted".into(),
    });
    full.template = RecordTemplate::Madr as i32;
    assert!(validate(&decision(&full)).is_ok());
    let mut bare = profile();
    bare.source = None;
    assert!(validate(&decision_with(vec![any(RECORD, bare.encode_to_vec())], &[])).is_ok());
    let mut padded = profile();
    padded.record_id = Some(RecordId {
        value: " 0007 ".into(),
    });
    assert!(validate(&decision(&padded)).is_ok());
}

#[test]
fn profile_is_decision_only_and_at_most_once() {
    let value = any(RECORD, profile().encode_to_vec());
    let component = Entity {
        kind: Some(entity::Kind::Component(Component {
            metadata: vec![value.clone()],
            ..Default::default()
        })),
        ..Default::default()
    };
    assert!(validate(&component).is_err());
    let document = Entity {
        kind: Some(entity::Kind::Document(Document {
            metadata: vec![value.clone()],
            ..Default::default()
        })),
        ..Default::default()
    };
    assert!(validate(&document).is_err());
    assert!(validate(&decision_with(
        vec![value.clone(), value.clone()],
        &["platform-0007"]
    ))
    .is_err());
}

#[test]
fn log_is_a_bounded_logical_name() {
    let with_log = |value: String| {
        let mut record = profile();
        record.log = Some(LogName { value });
        validate(&decision(&record)).is_ok()
    };
    assert!(with_log("a".repeat(256)));
    assert!(!with_log("a".repeat(257)));
    assert!(!with_log(String::new()));
    assert!(!with_log("  ".into()));
    assert!(!with_log("plat\nform".into()));
    assert!(!with_log("plat\u{7}form".into()));
    assert!(!with_log("docs/adr".into()));
    assert!(!with_log("docs\\adr".into()));
    assert!(!with_log("https://example.test".into()));
    let mut record = profile();
    record.log = None;
    assert!(validate(&decision(&record)).is_err());
}

#[test]
fn record_id_is_required_bounded_and_kept_verbatim() {
    let with_id = |value: String| {
        let mut record = profile();
        record.record_id = Some(RecordId { value });
        validate(&decision(&record)).is_ok()
    };
    assert!(with_id("a".repeat(128)));
    assert!(with_id("docs/0007".into()));
    assert!(!with_id("a".repeat(129)));
    assert!(!with_id(String::new()));
    assert!(!with_id(" \t".into()));
    assert!(!with_id("00\r07".into()));
    let mut record = profile();
    record.record_id = None;
    assert!(validate(&decision(&record)).is_err());
}

#[test]
fn source_status_is_bounded_when_present() {
    let with_status = |value: String| {
        let mut record = profile();
        record.source_status = Some(SourceStatusLabel { value });
        validate(&decision(&record)).is_ok()
    };
    assert!(with_status("a".repeat(256)));
    assert!(!with_status("a".repeat(257)));
    assert!(!with_status(String::new()));
    assert!(!with_status("   ".into()));
    assert!(!with_status("Accepted\n".into()));
}

#[test]
fn unknown_template_number_is_rejected() {
    for (number, valid) in [
        (0, true),
        (1, true),
        (2, true),
        (3, true),
        (4, false),
        (-1, false),
    ] {
        let mut record = profile();
        record.template = number;
        assert_eq!(validate(&decision(&record)).is_ok(), valid, "{number}");
    }
}

#[test]
fn source_requires_an_exact_document_and_a_sha256_digest() {
    let check = |edit: &dyn Fn(&mut RecordSource)| {
        let mut record = profile();
        edit(record.source.as_mut().unwrap());
        validate(&decision(&record)).is_ok()
    };
    assert!(check(&|_| {}));
    assert!(!check(&|s| s.document = None));
    assert!(!check(&|s| s.document = Some(DocumentRef::default())));
    assert!(!check(&|s| {
        s.document = Some(DocumentRef {
            id: Some(Id {
                version: 0,
                ..document_id("platform-0007")
            }),
        });
    }));
    assert!(!check(&|s| s.digest = None));
    for bad in [
        String::new(),
        "a".repeat(63),
        "a".repeat(65),
        "A".repeat(64),
        "g".repeat(64),
    ] {
        assert!(!check(
            &|s| s.digest = Some(Sha256Digest { value: bad.clone() })
        ));
    }
}

#[test]
fn unknown_wire_fields_are_rejected() {
    let mut bytes = profile().encode_to_vec();
    bytes.extend([0xa8, 0x06, 0x01]);
    assert!(validate(&decision_with(vec![any(RECORD, bytes)], &["platform-0007"])).is_err());
    let mut source = profile().source.unwrap().encode_to_vec();
    source.extend([0xa8, 0x06, 0x01]);
    let mut bare = profile();
    bare.source = None;
    let mut nested = bare.encode_to_vec();
    nested.push(0x2a);
    nested.push(u8::try_from(source.len()).unwrap());
    nested.extend(source);
    assert!(validate(&decision_with(
        vec![any(RECORD, nested)],
        &["platform-0007"]
    ))
    .is_err());
    assert!(validate(&decision_with(vec![any(RECORD, vec![255])], &[])).is_err());
}

#[test]
fn source_must_select_a_whole_document_the_decision_lists() {
    assert!(validate(&decision_with(
        vec![any(RECORD, profile().encode_to_vec())],
        &["other", "platform-0007"]
    ))
    .is_ok());
    assert!(validate(&decision_with(
        vec![any(RECORD, profile().encode_to_vec())],
        &[]
    ))
    .is_err());
    assert!(validate(&decision_with(
        vec![any(RECORD, profile().encode_to_vec())],
        &["other"]
    ))
    .is_err());
    let mut entity = decision(&profile());
    let Some(entity::Kind::Decision(value)) = &mut entity.kind else {
        unreachable!()
    };
    value.documents[0].document = Some(DocumentSelection {
        selection: Some(document_selection::Selection::Anchor(DocumentAnchorRef {
            document: Some(DocumentRef {
                id: Some(document_id("platform-0007")),
            }),
            ..Default::default()
        })),
    });
    assert!(validate(&entity).is_err());
}

#[test]
fn only_the_pinned_document_becomes_a_plain_reference() {
    let mut record = profile();
    record.source_status = Some(SourceStatusLabel {
        value: "adr/platform-0099".into(),
    });
    let entity = decision(&record);
    let refs = outbound_refs(&entity).unwrap();
    let pinned = record_source_document(&entity).unwrap().unwrap();
    assert_eq!(pinned, document_id("platform-0007"));
    assert!(refs
        .iter()
        .all(|r| r.to_kind == Some(EntityKind::Document) && r.to_id == pinned));
    assert_eq!(refs.len(), 2, "documents entry plus the pin only");
    let mut bare = profile();
    bare.source = None;
    let unpinned = decision_with(vec![any(RECORD, bare.encode_to_vec())], &[]);
    assert!(outbound_refs(&unpinned).unwrap().is_empty());
    assert_eq!(record_source_document(&unpinned).unwrap(), None);
}

#[test]
fn retargeting_the_document_moves_the_entry_and_the_pin_together() {
    let mut entity = decision(&profile());
    let to = document_id("platform-0007-renamed");
    let paths = try_retarget_refs(
        &mut entity,
        EntityKind::Document,
        &document_id("platform-0007"),
        &to,
    )
    .unwrap();
    assert_eq!(paths.len(), 2);
    let Some(entity::Kind::Decision(value)) = &entity.kind else {
        unreachable!()
    };
    let record = RecordAnnotation::decode(value.metadata[0].value.as_slice()).unwrap();
    assert_eq!(
        record.source.unwrap().document.unwrap().id,
        Some(to.clone())
    );
    assert_eq!(
        value.documents[0].document,
        Some(DocumentSelection {
            selection: Some(document_selection::Selection::Document(DocumentRef {
                id: Some(to)
            })),
        })
    );
    assert!(validate(&entity).is_ok());
}

#[test]
fn retargeting_another_kind_or_document_leaves_the_pin_alone() {
    let mut entity = decision(&profile());
    let before = entity.clone();
    let paths = try_retarget_refs(
        &mut entity,
        EntityKind::Document,
        &document_id("unrelated"),
        &document_id("other"),
    )
    .unwrap();
    assert_eq!(paths, Vec::<String>::new());
    assert_eq!(entity, before);
    let paths = try_retarget_refs(
        &mut entity,
        EntityKind::Decision,
        &document_id("platform-0007"),
        &document_id("other"),
    )
    .unwrap();
    assert_eq!(paths, Vec::<String>::new());
    assert_eq!(entity, before);
}

#[test]
fn malformed_profile_is_an_error_for_extraction_and_retargeting() {
    let stored = decision_with(vec![any(RECORD, vec![0x0a, 0x05])], &["platform-0007"]);
    let from = document_id("platform-0007");
    let to = document_id("platform-0007-renamed");
    assert_eq!(
        outbound_refs(&stored).unwrap_err().0,
        "decision.metadata[0]"
    );
    let mut entity = stored.clone();
    assert_eq!(
        retarget_refs(&mut entity, EntityKind::Document, &from, &to)
            .unwrap_err()
            .0,
        "decision.metadata[0]"
    );
    let mut entity = stored.clone();
    assert!(try_retarget_refs(&mut entity, EntityKind::Document, &from, &to).is_err());
    assert_eq!(entity, stored);
}

#[test]
fn profile_counts_as_a_native_addition() {
    assert!(is_native_addition(&any(RECORD, profile().encode_to_vec())).unwrap());
    assert!(has_native_additions(&decision(&profile())).unwrap());
}

fn actor_id(slug: &str) -> Id {
    Id {
        namespace: "people".into(),
        slug: slug.into(),
        version: 1,
    }
}

fn person(slug: &str, role: ParticipantRole) -> RecordParticipant {
    RecordParticipant {
        assignee: Some(record_participant::Assignee::Person(PersonRef {
            id: Some(actor_id(slug)),
        })),
        role: role as i32,
        ..Default::default()
    }
}

fn team(slug: &str, role: ParticipantRole) -> RecordParticipant {
    RecordParticipant {
        assignee: Some(record_participant::Assignee::Team(TeamRef {
            id: Some(actor_id(slug)),
        })),
        role: role as i32,
        ..Default::default()
    }
}

fn review(slug: &str, verdict: ReviewVerdict, on: Option<&str>) -> RecordParticipant {
    RecordParticipant {
        verdict: verdict as i32,
        verdict_on: on.map(|value| CalendarDate {
            value: value.into(),
        }),
        ..person(slug, ParticipantRole::Reviewer)
    }
}

fn with_participants(participants: Vec<RecordParticipant>) -> Entity {
    let mut record = profile();
    record.participants = participants;
    decision(&record)
}

fn accepted(participants: Vec<RecordParticipant>) -> bool {
    validate(&with_participants(participants)).is_ok()
}

#[test]
fn participants_accept_every_role_for_people_and_teams() {
    assert!(accepted(vec![]));
    assert!(accepted(vec![
        person("ada", ParticipantRole::Author),
        team("platform", ParticipantRole::Author),
        person("grace", ParticipantRole::Reviewer),
        person("linus", ParticipantRole::Consulted),
        team("security", ParticipantRole::Informed),
    ]));
}

#[test]
fn participant_needs_a_role_and_exactly_one_assignee() {
    assert!(!accepted(vec![person("ada", ParticipantRole::Unspecified)]));
    let mut unknown = person("ada", ParticipantRole::Author);
    unknown.role = 99;
    assert!(!accepted(vec![unknown]));
    let mut bare = person("ada", ParticipantRole::Author);
    bare.assignee = None;
    assert!(!accepted(vec![bare]));
    let mut inexact = person("ada", ParticipantRole::Author);
    inexact.assignee = Some(record_participant::Assignee::Person(PersonRef {
        id: Some(Id {
            version: 0,
            ..actor_id("ada")
        }),
    }));
    assert!(!accepted(vec![inexact]));
    let mut idless = person("ada", ParticipantRole::Author);
    idless.assignee = Some(record_participant::Assignee::Person(PersonRef { id: None }));
    assert!(!accepted(vec![idless]));
}

#[test]
fn the_same_assignee_may_hold_a_role_once_but_several_roles() {
    assert!(accepted(vec![
        person("ada", ParticipantRole::Author),
        person("ada", ParticipantRole::Reviewer),
    ]));
    assert!(!accepted(vec![
        person("ada", ParticipantRole::Author),
        person("ada", ParticipantRole::Author),
    ]));
    assert!(accepted(vec![
        person("ada", ParticipantRole::Author),
        team("ada", ParticipantRole::Author),
    ]));
}

#[test]
fn participant_count_is_bounded() {
    let many = |count: usize| {
        (0..count)
            .map(|i| person(&format!("p{i}"), ParticipantRole::Informed))
            .collect::<Vec<_>>()
    };
    assert!(accepted(many(128)));
    assert!(!accepted(many(129)));
}

#[test]
fn a_verdict_belongs_to_a_reviewer_and_needs_a_valid_date() {
    assert!(accepted(vec![review(
        "grace",
        ReviewVerdict::Approved,
        Some("2026-03-04")
    )]));
    assert!(accepted(vec![review(
        "grace",
        ReviewVerdict::Rejected,
        Some("2026-03-04")
    )]));
    assert!(accepted(vec![review(
        "grace",
        ReviewVerdict::Unspecified,
        None
    )]));
    assert!(!accepted(vec![review(
        "grace",
        ReviewVerdict::Approved,
        None
    )]));
    assert!(!accepted(vec![review(
        "grace",
        ReviewVerdict::Unspecified,
        Some("2026-03-04")
    )]));
    for bad in ["2026-02-30", "03/04/2026", "", "2026-3-4"] {
        assert!(
            !accepted(vec![review("grace", ReviewVerdict::Approved, Some(bad))]),
            "{bad}"
        );
    }
    let mut unknown = review("grace", ReviewVerdict::Approved, Some("2026-03-04"));
    unknown.verdict = 99;
    assert!(!accepted(vec![unknown]));
    for role in [
        ParticipantRole::Author,
        ParticipantRole::Consulted,
        ParticipantRole::Informed,
    ] {
        let misplaced = RecordParticipant {
            verdict: ReviewVerdict::Approved as i32,
            verdict_on: Some(CalendarDate {
                value: "2026-03-04".into(),
            }),
            ..person("ada", role)
        };
        assert!(!accepted(vec![misplaced]), "{role:?}");
    }
}

#[test]
fn participants_become_plain_references_to_people_and_teams() {
    let entity = with_participants(vec![
        person("ada", ParticipantRole::Author),
        team("platform", ParticipantRole::Informed),
    ]);
    let refs = outbound_refs(&entity).unwrap();
    let people: Vec<_> = refs
        .iter()
        .filter(|r| r.from_field.contains(".participants["))
        .collect();
    assert_eq!(people.len(), 2);
    assert_eq!(people[0].to_kind, Some(EntityKind::Person));
    assert_eq!(people[0].to_id, actor_id("ada"));
    assert!(people[0].from_field.ends_with("participants[0].person"));
    assert_eq!(people[1].to_kind, Some(EntityKind::Team));
    assert!(people[1].from_field.ends_with("participants[1].team"));
}

#[test]
fn retargeting_a_person_or_team_moves_the_participant() {
    let mut entity = with_participants(vec![
        person("ada", ParticipantRole::Author),
        person("ada", ParticipantRole::Reviewer),
        team("ada", ParticipantRole::Informed),
    ]);
    let to = actor_id("ada-renamed");
    let paths = try_retarget_refs(&mut entity, EntityKind::Person, &actor_id("ada"), &to).unwrap();
    assert_eq!(paths.len(), 2);
    let Some(entity::Kind::Decision(value)) = &entity.kind else {
        unreachable!()
    };
    let record = RecordAnnotation::decode(value.metadata[0].value.as_slice()).unwrap();
    assert_eq!(
        record.participants[0].assignee,
        Some(record_participant::Assignee::Person(PersonRef {
            id: Some(to.clone())
        }))
    );
    assert_eq!(
        record.participants[2].assignee,
        Some(record_participant::Assignee::Team(TeamRef {
            id: Some(actor_id("ada"))
        }))
    );
    let paths = try_retarget_refs(&mut entity, EntityKind::Team, &actor_id("ada"), &to).unwrap();
    assert_eq!(paths.len(), 1);
    assert!(validate(&entity).is_ok());
}
