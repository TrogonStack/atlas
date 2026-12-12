#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use pb::event_model_service_server::EventModelService;
use prost::Message;
use tonic::{Code, Request};
use trogon_atlas_proto as pb;
use trogon_atlas_server::{metrics::ServerMetrics, service::EventModelServiceImpl};

const RECORD: &str = "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation";

fn id(slug: &str) -> pb::Id {
    pb::Id {
        namespace: "records".into(),
        slug: slug.into(),
        version: 1,
    }
}

fn versioned(slug: &str, version: u64) -> pb::Id {
    pb::Id {
        version,
        ..id(slug)
    }
}

fn entity(kind: pb::entity::Kind) -> pb::Entity {
    pb::Entity {
        kind: Some(kind),
        ..Default::default()
    }
}

fn request<T>(body: T, branch: Option<&str>) -> Request<T> {
    let mut req = Request::new(body);
    if let Some(branch) = branch {
        req.metadata_mut()
            .insert("x-trogon-atlas-branch", branch.parse().unwrap());
    }
    req
}

async fn service() -> EventModelServiceImpl {
    EventModelServiceImpl::try_new(
        Arc::new(trogon_atlas_testsupport::shared().await.store().await),
        ServerMetrics::default(),
    )
    .unwrap()
    .with_snapshot_cap(0)
}

fn read_model() -> pb::Entity {
    entity(pb::entity::Kind::ReadModel(pb::ReadModel {
        id: Some(id("subject")),
        title: "Subject".into(),
        ..Default::default()
    }))
}

fn subject() -> pb::CatalogSubject {
    pb::CatalogSubject {
        selection: Some(pb::catalog_subject::Selection::Entity(pb::EntityRef {
            kind: pb::EntityKind::ReadModel as i32,
            id: Some(id("subject")),
        })),
    }
}

fn document_body(content: &str) -> pb::document::Body {
    pb::document::Body::Retained(pb::RetainedDocumentText {
        media_type: Some(pb::MediaType {
            value: "text/markdown".into(),
        }),
        content: content.into(),
        digest: Some(trogon_atlas_core::specification::content_digest(content)),
    })
}

fn link_body() -> pb::document::Body {
    pb::document::Body::Link(pb::ExternalDocumentLink {
        value: "https://example.test/adr".into(),
    })
}

fn document_with(doc_id: pb::Id, body: pb::document::Body) -> pb::Entity {
    entity(pb::entity::Kind::Document(pb::Document {
        title: Some(pb::CatalogTitle {
            value: doc_id.slug.clone(),
        }),
        id: Some(doc_id),
        subjects: vec![pb::SubjectAssociation {
            subject: Some(subject()),
            ..Default::default()
        }],
        body: Some(body),
        ..Default::default()
    }))
}

fn document(slug: &str) -> pb::Entity {
    document_with(id(slug), document_body("# Record\n"))
}

fn profile(log: &str, record: &str, source: Option<&pb::Id>) -> prost_types::Any {
    prost_types::Any {
        type_url: RECORD.into(),
        value: pb::RecordAnnotation {
            log: Some(pb::LogName { value: log.into() }),
            record_id: Some(pb::RecordId {
                value: record.into(),
            }),
            source: source.map(|document| pb::RecordSource {
                document: Some(pb::DocumentRef {
                    id: Some(document.clone()),
                }),
                digest: Some(pb::Sha256Digest {
                    value: "a".repeat(64),
                }),
            }),
            ..Default::default()
        }
        .encode_to_vec(),
    }
}

fn decision_with(
    decision_id: pb::Id,
    log: &str,
    record: &str,
    source: Option<&pb::Id>,
) -> pb::Entity {
    let option = pb::LocalValueId {
        value: uuid::Uuid::now_v7().to_string(),
    };
    entity(pb::entity::Kind::Decision(pb::Decision {
        id: Some(decision_id),
        title: Some(pb::CatalogTitle {
            value: "Decision".into(),
        }),
        subjects: vec![pb::SubjectAssociation {
            subject: Some(subject()),
            ..Default::default()
        }],
        status: pb::DecisionStatus::Proposed as i32,
        context: Some(pb::CatalogText {
            value: "Choose".into(),
        }),
        rationale: Some(pb::CatalogText {
            value: "Because".into(),
        }),
        options: vec![pb::DecisionOption {
            option_id: Some(option),
            title: Some(pb::CatalogTitle {
                value: "Only".into(),
            }),
            description: Some(pb::CatalogText {
                value: "The option".into(),
            }),
        }],
        metadata: vec![profile(log, record, source)],
        documents: source
            .map(|document| {
                vec![pb::SupportingDocument {
                    document: Some(pb::DocumentSelection {
                        selection: Some(pb::document_selection::Selection::Document(
                            pb::DocumentRef {
                                id: Some(document.clone()),
                            },
                        )),
                    }),
                    ..Default::default()
                }]
            })
            .unwrap_or_default(),
        ..Default::default()
    }))
}

fn decision(slug: &str, log: &str, record: &str, source: Option<&pb::Id>) -> pb::Entity {
    decision_with(id(slug), log, record, source)
}

async fn try_put(
    service: &EventModelServiceImpl,
    value: pb::Entity,
    branch: Option<&str>,
) -> Result<pb::PutEntityResponse, tonic::Status> {
    service
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(value),
                ..Default::default()
            },
            branch,
        ))
        .await
        .map(tonic::Response::into_inner)
}

async fn put(
    service: &EventModelServiceImpl,
    value: pb::Entity,
    branch: Option<&str>,
) -> pb::PutEntityResponse {
    try_put(service, value, branch).await.unwrap()
}

async fn seeded() -> EventModelServiceImpl {
    let service = service().await;
    put(&service, read_model(), None).await;
    service
}

async fn exists(
    service: &EventModelServiceImpl,
    kind: pb::EntityKind,
    target: pb::Id,
    branch: Option<&str>,
) -> bool {
    service
        .get_entity(request(
            pb::GetEntityRequest {
                kind: kind as i32,
                id: Some(target),
            },
            branch,
        ))
        .await
        .is_ok()
}

async fn batch(
    service: &EventModelServiceImpl,
    values: Vec<pb::Entity>,
) -> Result<pb::BatchMutateResponse, tonic::Status> {
    service
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            ops: values
                .into_iter()
                .map(|value| pb::BatchMutateOp {
                    op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                        entity: Some(value),
                        ..Default::default()
                    })),
                })
                .collect(),
            ..Default::default()
        }))
        .await
        .map(tonic::Response::into_inner)
}

fn refused(result: &Result<pb::BatchMutateResponse, tonic::Status>) -> bool {
    match result {
        Err(_) => true,
        Ok(reply) => reply.status == pb::batch_mutate_response::Status::Failed as i32,
    }
}

async fn branch(service: &EventModelServiceImpl, name: &str) {
    service
        .create_branch(Request::new(pb::CreateBranchRequest {
            name: name.into(),
            ..Default::default()
        }))
        .await
        .unwrap();
}

async fn land(service: &EventModelServiceImpl, name: &str) -> Result<(), tonic::Status> {
    service
        .merge_branch(Request::new(pb::MergeBranchRequest {
            name: name.into(),
            ..Default::default()
        }))
        .await
        .map(|_| ())
}

#[tokio::test(flavor = "multi_thread")]
async fn identity_is_unique_across_slugs_and_the_error_hides_the_holder() {
    let service = seeded().await;
    put(&service, document("doc-a"), None).await;
    put(&service, document("doc-b"), None).await;
    put(
        &service,
        decision("first", "platform", "0007", Some(&id("doc-a"))),
        None,
    )
    .await;
    let rejected = try_put(
        &service,
        decision("second", "platform", "0007", Some(&id("doc-b"))),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert!(!rejected.message().contains("first"), "{rejected}");
    assert!(!exists(&service, pb::EntityKind::Decision, id("second"), None).await);
    put(
        &service,
        decision("third", "platform", "0008", Some(&id("doc-b"))),
        None,
    )
    .await;
    put(&service, decision("fourth", "other", "0007", None), None).await;
    put(&service, decision("fifth", "platform", "0007 ", None), None).await;
    let rejected = try_put(&service, decision("sixth", "platform", "0007", None), None).await;
    assert_eq!(rejected.unwrap_err().code(), Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn versions_share_an_identity_but_one_slug_holds_one_pair() {
    let service = seeded().await;
    put(&service, decision("family", "platform", "0007", None), None).await;
    put(
        &service,
        decision_with(versioned("family", 2), "platform", "0007", None),
        None,
    )
    .await;
    let rejected = try_put(
        &service,
        decision_with(versioned("family", 3), "platform", "0009", None),
        None,
    )
    .await;
    assert_eq!(rejected.unwrap_err().code(), Code::InvalidArgument);
    let rejected = try_put(
        &service,
        decision_with(versioned("intruder", 2), "platform", "0007", None),
        None,
    )
    .await;
    assert_eq!(rejected.unwrap_err().code(), Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_batch_cannot_claim_one_identity_twice_and_is_atomic() {
    let service = seeded().await;
    let result = batch(
        &service,
        vec![
            decision("left", "platform", "0100", None),
            decision("right", "platform", "0100", None),
        ],
    )
    .await;
    assert!(refused(&result), "{result:?}");
    assert!(!exists(&service, pb::EntityKind::Decision, id("left"), None).await);
    assert!(!exists(&service, pb::EntityKind::Decision, id("right"), None).await);
    let result = batch(
        &service,
        vec![
            decision("left", "platform", "0100", None),
            decision("right", "platform", "0101", None),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        result.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn tombstoned_decisions_release_their_identity() {
    let service = seeded().await;
    put(&service, decision("gone", "platform", "0200", None), None).await;
    service
        .delete_entity(Request::new(pb::DeleteEntityRequest {
            kind: pb::EntityKind::Decision as i32,
            id: Some(id("gone")),
            mode: pb::delete_entity_request::Mode::Force as i32,
            ..Default::default()
        }))
        .await
        .unwrap();
    put(&service, decision("heir", "platform", "0200", None), None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn source_document_needs_a_retained_body_including_inside_one_batch() {
    let service = seeded().await;
    put(&service, document_with(id("linked"), link_body()), None).await;
    let rejected = try_put(
        &service,
        decision("on-link", "platform", "0300", Some(&id("linked"))),
        None,
    )
    .await;
    assert_eq!(rejected.unwrap_err().code(), Code::InvalidArgument);
    let rejected = try_put(
        &service,
        decision("on-ghost", "platform", "0301", Some(&id("ghost"))),
        None,
    )
    .await;
    assert_eq!(rejected.unwrap_err().code(), Code::InvalidArgument);

    let result = batch(
        &service,
        vec![
            document("fresh"),
            decision("with-fresh", "platform", "0302", Some(&id("fresh"))),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        result.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    let result = batch(
        &service,
        vec![
            document_with(id("fresh-link"), link_body()),
            decision(
                "with-fresh-link",
                "platform",
                "0303",
                Some(&id("fresh-link")),
            ),
        ],
    )
    .await;
    assert!(refused(&result), "{result:?}");
    assert!(!exists(&service, pb::EntityKind::Document, id("fresh-link"), None).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn identity_is_checked_on_a_branch_and_again_at_landing() {
    let service = seeded().await;
    put(&service, document("doc-a"), None).await;
    branch(&service, "left").await;
    branch(&service, "right").await;
    put(
        &service,
        decision("on-left", "platform", "0400", Some(&id("doc-a"))),
        Some("left"),
    )
    .await;
    put(
        &service,
        decision("on-right", "platform", "0400", Some(&id("doc-a"))),
        Some("right"),
    )
    .await;
    let rejected = try_put(
        &service,
        decision("also-left", "platform", "0400", None),
        Some("left"),
    )
    .await;
    assert_eq!(rejected.unwrap_err().code(), Code::InvalidArgument);
    land(&service, "left").await.unwrap();
    let rejected = land(&service, "right").await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert!(!rejected.message().contains("on-left"), "{rejected}");
    assert!(!exists(&service, pb::EntityKind::Decision, id("on-right"), None).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn landing_refuses_a_document_that_became_a_link_on_another_branch() {
    let service = seeded().await;
    put(&service, document("doc-a"), None).await;
    branch(&service, "pins").await;
    branch(&service, "relinks").await;
    put(
        &service,
        decision("pinned", "platform", "0500", Some(&id("doc-a"))),
        Some("pins"),
    )
    .await;
    let stored = service
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(id("doc-a")),
            },
            Some("relinks"),
        ))
        .await
        .unwrap()
        .into_inner();
    let mut relinked = stored.entity.unwrap();
    if let Some(pb::entity::Kind::Document(value)) = &mut relinked.kind {
        value.body = Some(link_body());
    }
    service
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(relinked),
                if_match: stored.etag,
                ..Default::default()
            },
            Some("relinks"),
        ))
        .await
        .unwrap();
    land(&service, "relinks").await.unwrap();
    let rejected = land(&service, "pins").await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert!(!exists(&service, pb::EntityKind::Decision, id("pinned"), None).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pinned_document_is_protected_and_retarget_moves_entry_and_pin() {
    let service = seeded().await;
    put(&service, document("old"), None).await;
    put(&service, document("new"), None).await;
    put(
        &service,
        decision("pinned", "platform", "0600", Some(&id("old"))),
        None,
    )
    .await;
    let blocked = service
        .delete_entity(Request::new(pb::DeleteEntityRequest {
            kind: pb::EntityKind::Document as i32,
            id: Some(id("old")),
            mode: pb::delete_entity_request::Mode::FailIfReferenced as i32,
            ..Default::default()
        }))
        .await
        .unwrap_err();
    assert_eq!(blocked.code(), Code::FailedPrecondition, "{blocked}");
    assert!(exists(&service, pb::EntityKind::Document, id("old"), None).await);

    let reference = |slug: &str| pb::EntityRef {
        kind: pb::EntityKind::Document as i32,
        id: Some(id(slug)),
    };
    service
        .retarget_references(Request::new(pb::RetargetReferencesRequest {
            from: Some(reference("old")),
            to: Some(reference("new")),
            ..Default::default()
        }))
        .await
        .unwrap();
    let stored = service
        .get_entity(Request::new(pb::GetEntityRequest {
            kind: pb::EntityKind::Decision as i32,
            id: Some(id("pinned")),
        }))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let Some(pb::entity::Kind::Decision(value)) = &stored.kind else {
        unreachable!()
    };
    let profile = pb::RecordAnnotation::decode(value.metadata[0].value.as_slice()).unwrap();
    assert_eq!(
        profile.source.unwrap().document.unwrap().id,
        Some(id("new"))
    );
    let Some(pb::document_selection::Selection::Document(entry)) = value.documents[0]
        .document
        .as_ref()
        .unwrap()
        .selection
        .clone()
    else {
        unreachable!()
    };
    assert_eq!(entry.id, Some(id("new")));
}

#[tokio::test(flavor = "multi_thread")]
async fn retarget_to_a_link_document_is_refused() {
    let service = seeded().await;
    put(&service, document("old"), None).await;
    put(&service, document_with(id("linked"), link_body()), None).await;
    put(
        &service,
        decision("pinned", "platform", "0700", Some(&id("old"))),
        None,
    )
    .await;
    let reference = |slug: &str| pb::EntityRef {
        kind: pb::EntityKind::Document as i32,
        id: Some(id(slug)),
    };
    let rejected = service
        .retarget_references(Request::new(pb::RetargetReferencesRequest {
            from: Some(reference("old")),
            to: Some(reference("linked")),
            ..Default::default()
        }))
        .await
        .unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
}

fn person(slug: &str) -> pb::Entity {
    entity(pb::entity::Kind::Person(pb::Person {
        id: Some(id(slug)),
        title: Some(pb::DirectoryDisplayName { value: slug.into() }),
        ..Default::default()
    }))
}

fn team(slug: &str) -> pb::Entity {
    entity(pb::entity::Kind::Team(pb::Team {
        id: Some(id(slug)),
        title: Some(pb::DirectoryDisplayName { value: slug.into() }),
        ..Default::default()
    }))
}

fn person_participant(slug: &str, role: pb::ParticipantRole) -> pb::RecordParticipant {
    pb::RecordParticipant {
        assignee: Some(pb::record_participant::Assignee::Person(pb::PersonRef {
            id: Some(id(slug)),
        })),
        role: role as i32,
        ..Default::default()
    }
}

fn team_participant(slug: &str, role: pb::ParticipantRole) -> pb::RecordParticipant {
    pb::RecordParticipant {
        assignee: Some(pb::record_participant::Assignee::Team(pb::TeamRef {
            id: Some(id(slug)),
        })),
        role: role as i32,
        ..Default::default()
    }
}

fn with_participants(
    slug: &str,
    record: &str,
    participants: Vec<pb::RecordParticipant>,
) -> pb::Entity {
    let mut value = decision(slug, "people", record, None);
    let Some(pb::entity::Kind::Decision(decision)) = &mut value.kind else {
        unreachable!()
    };
    decision.metadata = vec![prost_types::Any {
        type_url: RECORD.into(),
        value: pb::RecordAnnotation {
            log: Some(pb::LogName {
                value: "people".into(),
            }),
            record_id: Some(pb::RecordId {
                value: record.into(),
            }),
            participants,
            ..Default::default()
        }
        .encode_to_vec(),
    }];
    value
}

fn actor(kind: pb::EntityKind, slug: &str) -> pb::EntityRef {
    pb::EntityRef {
        kind: kind as i32,
        id: Some(id(slug)),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn participants_must_name_an_existing_person_or_team() {
    let service = seeded().await;
    let authored = vec![person_participant("ada", pb::ParticipantRole::Author)];
    let rejected = try_put(
        &service,
        with_participants("adr", "1", authored.clone()),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    put(&service, person("ada"), None).await;
    put(&service, with_participants("adr", "1", authored), None).await;

    let informed = vec![team_participant("platform", pb::ParticipantRole::Informed)];
    assert!(try_put(
        &service,
        with_participants("adr-2", "2", informed.clone()),
        None
    )
    .await
    .is_err());
    put(&service, team("platform"), None).await;
    put(&service, with_participants("adr-2", "2", informed), None).await;

    let wrong_kind = vec![team_participant("ada", pb::ParticipantRole::Informed)];
    assert!(
        try_put(&service, with_participants("adr-3", "3", wrong_kind), None)
            .await
            .is_err(),
        "a Team ref must not resolve to a Person"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn malformed_participants_are_refused_at_admission() {
    let service = seeded().await;
    put(&service, person("ada"), None).await;
    let duplicate = vec![
        person_participant("ada", pb::ParticipantRole::Author),
        person_participant("ada", pb::ParticipantRole::Author),
    ];
    let misplaced_verdict = pb::RecordParticipant {
        verdict: pb::ReviewVerdict::Approved as i32,
        verdict_on: Some(pb::CalendarDate {
            value: "2026-03-04".into(),
        }),
        ..person_participant("ada", pb::ParticipantRole::Author)
    };
    let dateless_verdict = pb::RecordParticipant {
        verdict: pb::ReviewVerdict::Rejected as i32,
        ..person_participant("ada", pb::ParticipantRole::Reviewer)
    };
    let roleless = person_participant("ada", pb::ParticipantRole::Unspecified);
    for (index, participants) in [
        duplicate,
        vec![misplaced_verdict],
        vec![dateless_verdict],
        vec![roleless],
    ]
    .into_iter()
    .enumerate()
    {
        let rejected = try_put(
            &service,
            with_participants("adr", &index.to_string(), participants),
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(
            rejected.code(),
            Code::InvalidArgument,
            "{index}: {rejected}"
        );
    }
    let reviewed = pb::RecordParticipant {
        verdict: pb::ReviewVerdict::Approved as i32,
        verdict_on: Some(pb::CalendarDate {
            value: "2026-03-04".into(),
        }),
        ..person_participant("ada", pb::ParticipantRole::Reviewer)
    };
    put(
        &service,
        with_participants("adr", "ok", vec![reviewed]),
        None,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_participant_is_protected_and_reported_by_the_reference_tools() {
    let service = seeded().await;
    put(&service, person("ada"), None).await;
    put(&service, team("platform"), None).await;
    put(
        &service,
        with_participants(
            "adr",
            "1",
            vec![
                person_participant("ada", pb::ParticipantRole::Consulted),
                team_participant("platform", pb::ParticipantRole::Informed),
            ],
        ),
        None,
    )
    .await;
    for (kind, slug) in [
        (pb::EntityKind::Person, "ada"),
        (pb::EntityKind::Team, "platform"),
    ] {
        let blocked = service
            .delete_entity(Request::new(pb::DeleteEntityRequest {
                kind: kind as i32,
                id: Some(id(slug)),
                mode: pb::delete_entity_request::Mode::FailIfReferenced as i32,
                ..Default::default()
            }))
            .await
            .unwrap_err();
        assert_eq!(
            blocked.code(),
            Code::FailedPrecondition,
            "{slug}: {blocked}"
        );
        assert!(exists(&service, kind, id(slug), None).await);

        let incoming = service
            .get_incoming_references(Request::new(pb::GetReferencesRequest {
                kind: kind as i32,
                id: Some(id(slug)),
                page_size: 50,
                ..Default::default()
            }))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(incoming.references.len(), 1, "{slug}");
        assert!(
            incoming.references[0].from_field.contains(".participants[")
                && incoming.references[0].from_field.ends_with(match kind {
                    pb::EntityKind::Person => ".person",
                    _ => ".team",
                }),
            "{:?}",
            incoming.references[0].from_field
        );

        let impact = service
            .get_impact(Request::new(pb::GetImpactRequest {
                root: Some(actor(kind, slug)),
                ..Default::default()
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(
            impact.nodes.iter().any(|node| node
                .entity
                .as_ref()
                .and_then(|entity| entity.id.as_ref())
                .is_some_and(|node_id| node_id.slug == "adr")),
            "{slug} impact misses the record"
        );
    }
    let outgoing = service
        .get_outgoing_references(Request::new(pb::GetReferencesRequest {
            kind: pb::EntityKind::Decision as i32,
            id: Some(id("adr")),
            page_size: 50,
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        outgoing
            .references
            .iter()
            .filter(|edge| edge.from_field.contains(".participants["))
            .count(),
        2
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn retargeting_a_person_moves_the_participant() {
    let service = seeded().await;
    put(&service, person("old"), None).await;
    put(&service, person("new"), None).await;
    put(
        &service,
        with_participants(
            "adr",
            "1",
            vec![person_participant("old", pb::ParticipantRole::Author)],
        ),
        None,
    )
    .await;
    service
        .retarget_references(Request::new(pb::RetargetReferencesRequest {
            from: Some(actor(pb::EntityKind::Person, "old")),
            to: Some(actor(pb::EntityKind::Person, "new")),
            ..Default::default()
        }))
        .await
        .unwrap();
    let stored = service
        .get_entity(Request::new(pb::GetEntityRequest {
            kind: pb::EntityKind::Decision as i32,
            id: Some(id("adr")),
        }))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let Some(pb::entity::Kind::Decision(value)) = &stored.kind else {
        unreachable!()
    };
    let profile = pb::RecordAnnotation::decode(value.metadata[0].value.as_slice()).unwrap();
    assert_eq!(
        profile.participants[0].assignee,
        Some(pb::record_participant::Assignee::Person(pb::PersonRef {
            id: Some(id("new"))
        }))
    );
}

async fn stored(
    service: &EventModelServiceImpl,
    kind: pb::EntityKind,
    slug: &str,
    branch: Option<&str>,
) -> (pb::Entity, String) {
    let found = service
        .get_entity(request(
            pb::GetEntityRequest {
                kind: kind as i32,
                id: Some(id(slug)),
            },
            branch,
        ))
        .await
        .unwrap()
        .into_inner();
    (found.entity.unwrap(), found.etag)
}

/// Edits the stored row so server-assigned connection ids survive the write.
async fn linked(service: &EventModelServiceImpl, slug: &str, branch: Option<&str>) -> pb::Entity {
    let (mut value, _) = stored(service, pb::EntityKind::Document, slug, branch).await;
    if let Some(pb::entity::Kind::Document(document)) = &mut value.kind {
        document.body = Some(link_body());
    }
    value
}

async fn repointed(
    service: &EventModelServiceImpl,
    slug: &str,
    record: &str,
    source: Option<&pb::Id>,
    branch: Option<&str>,
) -> pb::Entity {
    let (mut value, _) = stored(service, pb::EntityKind::Decision, slug, branch).await;
    let fresh = decision(slug, "platform", record, source);
    if let (Some(pb::entity::Kind::Decision(target)), Some(pb::entity::Kind::Decision(fresh))) =
        (&mut value.kind, fresh.kind)
    {
        target.metadata = fresh.metadata;
        target.documents = fresh.documents;
    }
    value
}

async fn relink(
    service: &EventModelServiceImpl,
    slug: &str,
) -> Result<pb::PutEntityResponse, tonic::Status> {
    let value = linked(service, slug, None).await;
    try_put(service, value, None).await
}

#[tokio::test(flavor = "multi_thread")]
async fn relinking_a_pinned_document_alone_is_refused_until_the_pin_is_gone() {
    let service = seeded().await;
    for slug in ["doc-a", "doc-b", "doc-c", "doc-free"] {
        put(&service, document(slug), None).await;
    }
    put(
        &service,
        decision("moved", "platform", "0800", Some(&id("doc-a"))),
        None,
    )
    .await;
    put(
        &service,
        decision("dropped", "platform", "0801", Some(&id("doc-c"))),
        None,
    )
    .await;

    let rejected = relink(&service, "doc-a").await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert!(!rejected.message().contains("moved"), "{rejected}");
    let rejected = relink(&service, "doc-c").await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    relink(&service, "doc-free").await.unwrap();

    let value = repointed(&service, "moved", "0800", Some(&id("doc-b")), None).await;
    put(&service, value, None).await;
    relink(&service, "doc-a").await.unwrap();
    let value = repointed(&service, "dropped", "0801", None, None).await;
    put(&service, value, None).await;
    relink(&service, "doc-c").await.unwrap();
    let rejected = relink(&service, "doc-b").await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_pin_blocks_relinking_not_other_supporting_documents() {
    let service = seeded().await;
    for slug in ["doc-pinned", "doc-listed"] {
        put(&service, document(slug), None).await;
    }
    let mut value = decision("listing", "platform", "0802", Some(&id("doc-pinned")));
    if let Some(pb::entity::Kind::Decision(decision)) = &mut value.kind {
        let mut listed = decision.documents[0].clone();
        listed.document = Some(pb::DocumentSelection {
            selection: Some(pb::document_selection::Selection::Document(
                pb::DocumentRef {
                    id: Some(id("doc-listed")),
                },
            )),
        });
        decision.documents.push(listed);
    }
    put(&service, value, None).await;

    relink(&service, "doc-listed").await.unwrap();
    let rejected = relink(&service, "doc-pinned").await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_batch_may_relink_a_document_only_if_it_also_moves_or_drops_the_pin() {
    let service = seeded().await;
    for slug in ["doc-a", "doc-b", "doc-c", "doc-d"] {
        put(&service, document(slug), None).await;
    }
    put(
        &service,
        decision("moved", "platform", "0810", Some(&id("doc-a"))),
        None,
    )
    .await;
    put(
        &service,
        decision("dropped", "platform", "0811", Some(&id("doc-c"))),
        None,
    )
    .await;
    put(
        &service,
        decision("held", "platform", "0812", Some(&id("doc-d"))),
        None,
    )
    .await;

    let result = batch(&service, vec![linked(&service, "doc-d", None).await]).await;
    assert!(refused(&result), "{result:?}");
    let (still, _) = stored(&service, pb::EntityKind::Document, "doc-d", None).await;
    assert!(has_retained(&still));

    let result = batch(
        &service,
        vec![
            linked(&service, "doc-a", None).await,
            repointed(&service, "moved", "0810", Some(&id("doc-b")), None).await,
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        result.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    let result = batch(
        &service,
        vec![
            repointed(&service, "dropped", "0811", None, None).await,
            linked(&service, "doc-c", None).await,
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        result.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    let result = batch(&service, vec![linked(&service, "doc-b", None).await]).await;
    assert!(refused(&result), "{result:?}");
}

fn has_retained(value: &pb::Entity) -> bool {
    matches!(
        &value.kind,
        Some(pb::entity::Kind::Document(document))
            if matches!(document.body, Some(pb::document::Body::Retained(_)))
    )
}

async fn delete_decision(service: &EventModelServiceImpl, slug: &str) {
    service
        .delete_entity(Request::new(pb::DeleteEntityRequest {
            kind: pb::EntityKind::Decision as i32,
            id: Some(id(slug)),
            mode: pb::delete_entity_request::Mode::Force as i32,
            ..Default::default()
        }))
        .await
        .unwrap();
}

async fn newest_changeset(service: &EventModelServiceImpl, slug: &str) -> String {
    service
        .get_entity_history(Request::new(pb::GetEntityHistoryRequest {
            r#ref: Some(pb::EntityRef {
                kind: pb::EntityKind::Decision as i32,
                id: Some(id(slug)),
            }),
            page_token: String::new(),
            page_size: 10,
        }))
        .await
        .unwrap()
        .into_inner()
        .revisions
        .remove(0)
        .changeset_id
}

async fn revert(
    service: &EventModelServiceImpl,
    changeset: String,
) -> Result<pb::RevertChangesetResponse, tonic::Status> {
    service
        .revert_changeset(Request::new(pb::RevertChangesetRequest {
            id: changeset,
            ..Default::default()
        }))
        .await
        .map(tonic::Response::into_inner)
}

#[tokio::test(flavor = "multi_thread")]
async fn restoring_a_deleted_decision_rechecks_its_identity() {
    let service = seeded().await;
    put(
        &service,
        decision("original", "platform", "0900", None),
        None,
    )
    .await;
    delete_decision(&service, "original").await;
    let deletion = newest_changeset(&service, "original").await;
    put(&service, decision("heir", "platform", "0900", None), None).await;

    let rejected = revert(&service, deletion.clone()).await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert!(!rejected.message().contains("heir"), "{rejected}");
    assert!(!exists(&service, pb::EntityKind::Decision, id("original"), None).await);

    delete_decision(&service, "heir").await;
    revert(&service, deletion).await.unwrap();
    assert!(exists(&service, pb::EntityKind::Decision, id("original"), None).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn restoring_a_decision_whose_source_became_a_link_is_refused() {
    let service = seeded().await;
    put(&service, document("doc-a"), None).await;
    put(
        &service,
        decision("original", "platform", "0901", Some(&id("doc-a"))),
        None,
    )
    .await;
    delete_decision(&service, "original").await;
    let deletion = newest_changeset(&service, "original").await;
    relink(&service, "doc-a").await.unwrap();
    let rejected = revert(&service, deletion).await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert!(!exists(&service, pb::EntityKind::Decision, id("original"), None).await);
}

async fn resolve(
    service: &EventModelServiceImpl,
    name: &str,
    kind: pb::EntityKind,
    slug: &str,
    resolution: pb::resolve_branch_entry_request::Resolution,
) -> Result<(), tonic::Status> {
    service
        .resolve_branch_entry(Request::new(pb::ResolveBranchEntryRequest {
            name: name.into(),
            r#ref: Some(pb::EntityRef {
                kind: kind as i32,
                id: Some(id(slug)),
            }),
            resolution: resolution as i32,
            ..Default::default()
        }))
        .await
        .map(|_| ())
}

#[tokio::test(flavor = "multi_thread")]
async fn resolving_a_conflict_cannot_produce_a_duplicate_identity() {
    use pb::resolve_branch_entry_request::Resolution;
    let service = seeded().await;
    put(&service, decision("left", "platform", "1000", None), None).await;
    put(&service, decision("right", "platform", "1001", None), None).await;
    branch(&service, "resolving").await;
    let value = repointed(&service, "right", "1002", None, Some("resolving")).await;
    put(&service, value, Some("resolving")).await;
    let value = repointed(&service, "left", "1002", None, None).await;
    put(&service, value, None).await;

    let rejected = resolve(
        &service,
        "resolving",
        pb::EntityKind::Decision,
        "right",
        Resolution::KeepOurs,
    )
    .await
    .unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert!(!rejected.message().contains("left"), "{rejected}");
    resolve(
        &service,
        "resolving",
        pb::EntityKind::Decision,
        "right",
        Resolution::TakeTheirs,
    )
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn resolving_a_conflict_cannot_pin_or_relink_to_a_non_retained_document() {
    use pb::resolve_branch_entry_request::Resolution;
    let service = seeded().await;
    put(&service, document("doc-a"), None).await;
    put(&service, document("doc-b"), None).await;
    branch(&service, "pinning").await;
    put(
        &service,
        decision("on-branch", "platform", "1100", Some(&id("doc-a"))),
        Some("pinning"),
    )
    .await;
    relink(&service, "doc-a").await.unwrap();
    let rejected = resolve(
        &service,
        "pinning",
        pb::EntityKind::Decision,
        "on-branch",
        Resolution::KeepOurs,
    )
    .await
    .unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");

    branch(&service, "relinking").await;
    let value = linked(&service, "doc-b", Some("relinking")).await;
    put(&service, value, Some("relinking")).await;
    put(
        &service,
        decision("on-main", "platform", "1101", Some(&id("doc-b"))),
        None,
    )
    .await;
    let rejected = resolve(
        &service,
        "relinking",
        pb::EntityKind::Document,
        "doc-b",
        Resolution::KeepOurs,
    )
    .await
    .unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
}
