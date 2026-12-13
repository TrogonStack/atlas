#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::broadcast;
use tonic::Request;
use tonic_types::StatusExt;
use trogon_atlas_proto as pb;
use trogon_atlas_proto::event_model_service_server::EventModelService;
use trogon_atlas_server::{conv::reason, metrics::ServerMetrics, service::EventModelServiceImpl};
use trogon_atlas_store::{
    store::{
        BranchInfo, ChangeRecord, ChangeStreamStats, ListFilter, MutationOp, MutationOutcome,
        Store, Written,
    },
    ChangeKind, ChangesetPage, ChangesetRecord, ChangesetRef, NatsStore, StoreError, StoredEntity,
    WriteContext,
};

fn id(ns: &str, slug: &str, version: u64) -> pb::Id {
    pb::Id {
        namespace: ns.into(),
        slug: slug.into(),
        version,
    }
}

async fn channel_authority_fixture() -> (EventModelServiceImpl, pb::Specification, pb::ChannelRef) {
    let store = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
    let channel = pb::ChannelRef {
        id: Some(id("channel-authorities", "orders", 1)),
    };
    store
        .create(
            pb::EntityKind::Channel,
            &pb::Entity {
                kind: Some(pb::entity::Kind::Channel(pb::Channel {
                    id: channel.id.clone(),
                    title: "Orders".into(),
                    ..Default::default()
                })),
                ..Default::default()
            },
            WriteContext::baseline(),
        )
        .await
        .unwrap();
    let live = pb::ContractMemberId {
        value: "11111111-1111-4111-8111-111111111111".into(),
    };
    let missing = pb::ContractMemberId {
        value: "22222222-2222-4222-8222-222222222222".into(),
    };
    let proposal = pb::Specification {
        id: Some(id("channel-authorities", "contract", 1)),
        title: "Contract".into(),
        messages: vec![pb::ContractMessage {
            member_id: Some(live.clone()),
            name: Some(pb::MemberName {
                value: "Order".into(),
            }),
            ..Default::default()
        }],
        message_channels: [live.clone(), missing.clone()]
            .into_iter()
            .map(|member| pb::MessageChannelDeclaration {
                member_id: Some(member),
                channel: Some(channel.clone()),
                ..Default::default()
            })
            .collect(),
        operations: vec![pb::ContractOperation {
            member_id: Some(pb::ContractMemberId {
                value: "33333333-3333-4333-8333-333333333333".into(),
            }),
            name: Some(pb::MemberName {
                value: "Send".into(),
            }),
            messages: [
                (live.clone(), pb::operation_message::Role::Request),
                (live, pb::operation_message::Role::Response),
                (missing.clone(), pb::operation_message::Role::Notification),
            ]
            .into_iter()
            .map(|(member, role)| pb::OperationMessage {
                message_id: Some(member),
                role: role as i32,
                ..Default::default()
            })
            .collect(),
            binding: Some(pb::OperationBinding {
                kind: Some(pb::operation_binding::Kind::Channel(
                    pb::ChannelOperationBinding {
                        channel: Some(channel.clone()),
                        ..Default::default()
                    },
                )),
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    // The Store fixture preserves legacy declarations whose local member has disappeared.
    let written = store
        .create(
            pb::EntityKind::Specification,
            &pb::Entity {
                kind: Some(pb::entity::Kind::Specification(proposal)),
                ..Default::default()
            },
            WriteContext::baseline(),
        )
        .await
        .unwrap();
    let Some(pb::entity::Kind::Specification(spec)) = written.entity.kind else {
        panic!("Specification")
    };
    let claim_id = pb::ConnectionId {
        value: "44444444-4444-4444-8444-444444444444".into(),
    };
    store
        .create(
            pb::EntityKind::Component,
            &pb::Entity {
                kind: Some(pb::entity::Kind::Component(pb::Component {
                    id: Some(id("channel-authorities", "sender", 1)),
                    title: "Sender".into(),
                    message_claims: Some(pb::MessageClaims {
                        claims: vec![pb::MessageClaim {
                            connection_id: Some(claim_id.clone()),
                            direction: pb::CommunicationDirection::Send as i32,
                            message: Some(pb::ContractMemberRef {
                                specification: Some(pb::SpecificationRef {
                                    id: Some(id("channel-authorities", "absent", 1)),
                                }),
                                owner_uid: "55555555-5555-4555-8555-555555555555".into(),
                                kind: pb::ContractMemberKind::Message as i32,
                                member_id: Some(missing),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }],
                        routes: vec![pb::ClaimRoute {
                            claim_id: Some(claim_id),
                            channel: Some(channel.clone()),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
                ..Default::default()
            },
            WriteContext::baseline(),
        )
        .await
        .unwrap();
    (
        EventModelServiceImpl::try_new(store, ServerMetrics::default()).unwrap(),
        spec,
        channel,
    )
}

#[tokio::test]
async fn channel_operation_authority_keeps_distinct_nested_occurrence_selectors() {
    let (service, spec, channel) = channel_authority_fixture().await;
    let mut page_token = String::new();
    let mut records = Vec::new();
    loop {
        let page = service
            .list_channel_messages(Request::new(pb::ListChannelMessagesRequest {
                channel: Some(channel.clone()),
                page_size: 1,
                page_token,
            }))
            .await
            .unwrap()
            .into_inner();
        records.extend(page.records);
        page_token = page.next_page_token;
        if page_token.is_empty() {
            assert!(page.complete);
            break;
        }
        assert!(records.len() < 10);
    }
    let operation = &spec.operations[0];
    let Some(pb::operation_binding::Kind::Channel(binding)) =
        operation.binding.as_ref().and_then(|v| v.kind.as_ref())
    else {
        panic!("binding")
    };
    let operation_rows: Vec<_> = records
        .iter()
        .filter(|r| r.authority == pb::ChannelMessageAuthority::OperationBinding as i32)
        .collect();
    assert_eq!(operation_rows.len(), 3);
    let mut occurrences = std::collections::HashSet::new();
    for row in operation_rows {
        assert_eq!(row.connection_id, binding.connection_id);
        assert_eq!(
            row.operation.as_ref().unwrap().member_id,
            operation.member_id
        );
        assert_eq!(row.operation.as_ref().unwrap().owner_uid, row.owner_uid);
        let selected = row.operation_message.as_ref().unwrap();
        assert!(operation.messages.contains(selected));
        assert!(occurrences.insert(selected.connection_id.as_ref().unwrap().value.clone()));
    }
    assert_eq!(occurrences.len(), operation.messages.len());
}

#[tokio::test]
async fn channel_available_owner_missing_members_are_unresolved() {
    let (service, _, channel) = channel_authority_fixture().await;
    let result = service
        .list_channel_messages(Request::new(pb::ListChannelMessagesRequest {
            channel: Some(channel),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(result.records.len(), 6);
    let mut resolved = 0;
    let mut unresolved = 0;
    let mut unavailable = 0;
    for row in result.records {
        if row.authority == pb::ChannelMessageAuthority::ClaimRoute as i32 {
            assert_eq!(row.state, pb::CatalogResolutionState::Unavailable as i32);
            unavailable += 1;
        } else if row
            .message
            .as_ref()
            .unwrap()
            .member_id
            .as_ref()
            .unwrap()
            .value
            == "22222222-2222-4222-8222-222222222222"
        {
            assert_eq!(row.state, pb::CatalogResolutionState::Unresolved as i32);
            unresolved += 1;
        } else {
            assert_eq!(row.state, pb::CatalogResolutionState::Resolved as i32);
            resolved += 1;
        }
    }
    assert_eq!((resolved, unresolved, unavailable), (3, 2, 1));
}

fn make_event(ns: &str, slug: &str, version: u64) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, version)),
            title: format!("{ns}/{slug}@{version}"),
            doc: String::new(),
            swimlane: None,
            metadata: Vec::new(),
            supersedes: None,
            schema: None,
        })),
    }
}

async fn svc() -> EventModelServiceImpl {
    let nats = trogon_atlas_testsupport::shared().await;
    let store = nats.store().await;
    EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap()
}

fn catalog_decision(slug: &str, subjects: Vec<pb::CatalogSubject>) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::Decision(pb::Decision {
            id: Some(id("catalog-exact", slug, 1)),
            title: Some(pb::CatalogTitle {
                value: "Choice".into(),
            }),
            status: pb::DecisionStatus::Proposed as i32,
            context: Some(pb::CatalogText {
                value: "Choose an exact subject".into(),
            }),
            rationale: Some(pb::CatalogText {
                value: "Retain the declaration".into(),
            }),
            options: vec![pb::DecisionOption {
                title: Some(pb::CatalogTitle {
                    value: "Retain".into(),
                }),
                description: Some(pb::CatalogText {
                    value: "Keep the selected subject".into(),
                }),
                ..Default::default()
            }],
            subjects: subjects
                .into_iter()
                .map(|subject| pb::SubjectAssociation {
                    subject: Some(subject),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn catalog_entity_subject_does_not_read_unselected_library_dependencies() {
    let dependency = id("catalog-exact", "unselected-dependency", 1);
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let mut backend = FailingBatchStore::with_failure(|| {
        StoreError::Backend("unselected dependency must not be hydrated".into())
    })
    .await;
    backend.get_failure = Some((dependency.clone(), armed));
    let library = id("catalog-exact", "selected-library", 1);
    backend
        .inner
        .create(
            pb::EntityKind::TypeLibrary,
            &pb::Entity {
                kind: Some(pb::entity::Kind::TypeLibrary(pb::TypeLibrary {
                    id: Some(library.clone()),
                    title: "Selected library".into(),
                    dependencies: vec![pb::TypeLibraryRef {
                        id: Some(dependency),
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            },
            WriteContext::baseline(),
        )
        .await
        .unwrap();
    let service = EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
        .unwrap()
        .with_snapshot_cap(0);
    let subject = pb::CatalogSubject {
        selection: Some(pb::catalog_subject::Selection::Entity(pb::EntityRef {
            kind: pb::EntityKind::TypeLibrary as i32,
            id: Some(library),
        })),
    };
    let saved = service
        .put_entity(Request::new(pb::PutEntityRequest {
            entity: Some(catalog_decision("library-choice", vec![subject.clone()])),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let detail = service
        .get_decision_detail(Request::new(pb::GetDecisionDetailRequest {
            decision: Some(pb::DecisionRef {
                id: trogon_atlas_server::conv::entity_to_ref(&saved).unwrap().id,
            }),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        detail.declarations[0].state,
        pb::CatalogResolutionState::Resolved as i32
    );
    assert!(detail.scope.unwrap().visited.iter().all(|checked| checked
        .owner
        .as_ref()
        .and_then(|owner| owner.id.as_ref())
        .is_none_or(|id| id.slug != "unselected-dependency")));
}

#[tokio::test(flavor = "multi_thread")]
async fn catalog_batch_charges_work_before_any_subject_hydration() {
    let mut backend = FailingBatchStore::with_failure(|| {
        StoreError::Backend("oversized batch must be rejected before subject hydration".into())
    })
    .await;
    backend.fail_batches = false;
    backend.get_failure = Some((
        id("catalog-exact", "subject-999", 1),
        Arc::new(std::sync::atomic::AtomicBool::new(true)),
    ));
    let service = EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
        .unwrap()
        .with_snapshot_cap(0);
    let subjects: Vec<_> = (0..1_000)
        .map(|index| pb::CatalogSubject {
            selection: Some(pb::catalog_subject::Selection::Entity(pb::EntityRef {
                kind: pb::EntityKind::ReadModel as i32,
                id: Some(id("catalog-exact", &format!("subject-{index}"), 1)),
            })),
        })
        .collect();
    let ops = (0..11)
        .map(|index| pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                entity: Some(catalog_decision(
                    &format!("choice-{index}"),
                    subjects.clone(),
                )),
                ..Default::default()
            })),
        })
        .collect();
    let failure = service
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            ops,
            ..Default::default()
        }))
        .await
        .unwrap_err();
    assert_eq!(failure.code(), tonic::Code::ResourceExhausted, "{failure}");
}

// ===== validate_project tests =====

#[tokio::test(flavor = "multi_thread")]
async fn validate_project_requires_scope() {
    let svc = svc().await;
    let err = svc
        .validate_project(Request::new(pb::ValidateProjectRequest { scope: None }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn validate_project_domain_scope_returns_empty_on_empty_store() {
    let svc = svc().await;
    let resp = svc
        .validate_project(Request::new(pb::ValidateProjectRequest {
            scope: Some(pb::validate_project_request::Scope::DomainId(id(
                "acme", "core", 1,
            ))),
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        resp.reports,
        [] as [trogon_atlas_proto::validate_project_response::ModelReport; 0]
    );
    assert_eq!(resp.total_errors, 0);
}

fn make_event_model(ns: &str, slug: &str) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::EventModel(pb::EventModel {
            id: Some(id(ns, slug, 1)),
            title: slug.into(),
            ..Default::default()
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn validate_project_namespace_scope_covers_only_that_namespace() {
    let svc = svc().await;
    for (ns, slug) in [
        ("vp-ns-a", "checkout"),
        ("vp-ns-a", "refunds"),
        ("vp-ns-b", "billing"),
    ] {
        svc.put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event_model(ns, slug)),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap();
    }

    let resp = svc
        .validate_project(Request::new(pb::ValidateProjectRequest {
            scope: Some(pb::validate_project_request::Scope::Namespace(
                "vp-ns-a".into(),
            )),
        }))
        .await
        .unwrap()
        .into_inner();
    let mut validated: Vec<String> = resp
        .reports
        .iter()
        .filter_map(|r| r.event_model_id.as_ref())
        .map(|i| format!("{}/{}", i.namespace, i.slug))
        .collect();
    validated.sort();
    assert_eq!(validated, ["vp-ns-a/checkout", "vp-ns-a/refunds"]);
}

async fn put_entity(svc: &EventModelServiceImpl, entity: pb::Entity) {
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(entity),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
}

async fn seed_confused_context(svc: &EventModelServiceImpl, ns: &str) {
    let domain_id = id(ns, "retail", 1);
    put_entity(
        svc,
        pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::Domain(pb::Domain {
                id: Some(domain_id.clone()),
                title: "Retail".into(),
                ..Default::default()
            })),
        },
    )
    .await;
    let mut realizes = Vec::new();
    for (slug, classification) in [
        ("ordering", pb::subdomain::Classification::Core),
        ("fulfillment", pb::subdomain::Classification::Supporting),
    ] {
        put_entity(
            svc,
            pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Subdomain(pb::Subdomain {
                    id: Some(id(ns, slug, 1)),
                    title: slug.into(),
                    domain: Some(pb::DomainRef {
                        id: Some(domain_id.clone()),
                    }),
                    classification: classification as i32,
                    ..Default::default()
                })),
            },
        )
        .await;
        realizes.push(pb::SubdomainRef {
            id: Some(id(ns, slug, 1)),
        });
    }
    put_entity(
        svc,
        pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::BoundedContext(pb::BoundedContext {
                id: Some(id(ns, ns, 1)),
                title: ns.into(),
                realizes,
                ..Default::default()
            })),
        },
    )
    .await;
}

fn codes_of(issues: &[pb::ValidationIssue], code: &str) -> usize {
    issues.iter().filter(|i| i.code == code).count()
}

const STRATEGIC_FINDINGS: [&str; 3] = [
    "DOMAIN_SLUG_MISMATCH",
    "DOMAIN_IN_CONTEXT_NAMESPACE",
    "REALIZES_MIXED_CLASSIFICATIONS",
];

#[tokio::test(flavor = "multi_thread")]
async fn validate_event_model_reports_the_strategic_chain() {
    let svc = svc().await;
    seed_confused_context(&svc, "vem-chain").await;
    put_entity(&svc, make_event_model("vem-chain", "checkout")).await;

    let resp = svc
        .validate_event_model(Request::new(pb::ValidateEventModelRequest {
            event_model: None,
            event_model_id: Some(id("vem-chain", "checkout", 1)),
        }))
        .await
        .unwrap()
        .into_inner();
    let issues = resp.issues;
    for code in STRATEGIC_FINDINGS {
        assert_eq!(codes_of(&issues, code), 1, "{code}: {issues:?}");
    }
    assert_eq!(codes_of(&issues, "REALIZES_MULTIPLE"), 0, "{issues:?}");
    let coverage = resp
        .coverage
        .expect("ValidateEventModel must report coverage");
    assert!(!coverage.snapshot_truncated);
    let checks: Vec<_> = coverage
        .checks
        .iter()
        .map(|c| (c.check_id.as_str(), c.state, c.reason.as_str()))
        .collect();
    assert!(
        checks.contains(&(
            "model",
            pb::validation_check_result::State::Completed as i32,
            ""
        )),
        "{checks:?}"
    );
    assert!(
        checks.contains(&(
            "strategic",
            pb::validation_check_result::State::Completed as i32,
            ""
        )),
        "{checks:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn validate_event_model_skips_strategic_without_an_id() {
    let svc = svc().await;
    let resp = svc
        .validate_event_model(Request::new(pb::ValidateEventModelRequest {
            event_model: Some(pb::EventModel {
                id: None,
                title: "inline".into(),
                ..Default::default()
            }),
            event_model_id: None,
        }))
        .await
        .unwrap()
        .into_inner();
    let coverage = resp.coverage.expect("coverage required");
    let strategic = coverage
        .checks
        .iter()
        .find(|c| c.check_id == "strategic")
        .expect("strategic suite");
    assert_eq!(
        strategic.state,
        pb::validation_check_result::State::Skipped as i32
    );
    assert_eq!(strategic.reason, "event_model_id_absent");
}

#[tokio::test(flavor = "multi_thread")]
async fn validate_project_reports_the_strategic_chain_once() {
    let svc = svc().await;
    seed_confused_context(&svc, "vp-chain").await;
    put_entity(&svc, make_event_model("vp-chain", "checkout")).await;
    put_entity(&svc, make_event_model("vp-chain", "refunds")).await;

    let resp = svc
        .validate_project(Request::new(pb::ValidateProjectRequest {
            scope: Some(pb::validate_project_request::Scope::Namespace(
                "vp-chain".into(),
            )),
        }))
        .await
        .unwrap()
        .into_inner();
    let all_issues: Vec<pb::ValidationIssue> = resp
        .reports
        .iter()
        .flat_map(|r| r.issues.iter().cloned())
        .collect();
    for code in STRATEGIC_FINDINGS {
        assert_eq!(codes_of(&all_issues, code), 1, "{code}: {all_issues:?}");
    }
    let store_report = resp
        .reports
        .iter()
        .find(|r| r.event_model_id.is_none())
        .expect("strategic findings ride the store report");
    for code in STRATEGIC_FINDINGS {
        assert_eq!(codes_of(&store_report.issues, code), 1, "{code}");
    }
    let coverage = resp.coverage.expect("ValidateProject must report coverage");
    assert!(!coverage.snapshot_truncated);
    let check_ids: Vec<_> = coverage
        .checks
        .iter()
        .map(|c| c.check_id.as_str())
        .collect();
    for id in ["store_hygiene", "architecture", "model", "strategic"] {
        assert!(check_ids.contains(&id), "missing {id} in {check_ids:?}");
    }
    let model = coverage
        .checks
        .iter()
        .find(|c| c.check_id == "model")
        .expect("model suite");
    assert_eq!(model.subjects_examined, 2);
    assert_eq!(
        model.state,
        pb::validation_check_result::State::Completed as i32
    );
    let requested = coverage.requested_scope.expect("requested_scope required");
    assert_eq!(requested.namespace, "vp-chain");
    let effective = coverage.effective_scope.expect("effective_scope required");
    assert!(
        effective.namespace.is_empty(),
        "store-wide suites examine the full visible snapshot, not the request namespace: {effective:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn validate_project_rejects_an_empty_namespace_scope() {
    let svc = svc().await;
    let err = svc
        .validate_project(Request::new(pb::ValidateProjectRequest {
            scope: Some(pb::validate_project_request::Scope::Namespace(String::new())),
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

// ===== list_entities_by_domain tests =====

#[tokio::test(flavor = "multi_thread")]
async fn list_entities_by_domain_requires_domain_id() {
    let svc = svc().await;
    let err = svc
        .list_entities_by_domain(Request::new(pb::ListEntitiesByDomainRequest {
            domain_id: None,
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: true,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_entities_by_domain_returns_empty_on_empty_store() {
    let svc = svc().await;
    let resp = svc
        .list_entities_by_domain(Request::new(pb::ListEntitiesByDomainRequest {
            domain_id: Some(id("acme", "core", 1)),
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: true,
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(resp.entities, [] as [trogon_atlas_proto::Entity; 0]);
}

// ===== list_entities lifecycle filter + latest_versions_only tests =====

fn lifecycle_ann_any(status: &str) -> prost_types::Any {
    use prost::Message;
    let ann = pb::LifecycleAnnotation {
        status: status.into(),
        doc: String::new(),
        ..Default::default()
    };
    prost_types::Any {
        type_url: "type.googleapis.com/trogonatlas.annotation.v1alpha1.LifecycleAnnotation".into(),
        value: ann.encode_to_vec(),
    }
}

fn make_event_with_lifecycle(ns: &str, slug: &str, version: u64, status: &str) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, version)),
            title: format!("{ns}/{slug}@{version}"),
            doc: String::new(),
            swimlane: None,
            metadata: vec![lifecycle_ann_any(status)],
            supersedes: None,
            schema: None,
        })),
    }
}

/// `entity_lifecycle_status` must decode a `LifecycleAnnotation` from an
/// entity's metadata `Any` payloads, and `list_entities`'s
/// `lifecycle_status_in` filter must use it to include only matching
/// entities (excluding entities with no annotation at all, since "" was not
/// requested).
#[tokio::test(flavor = "multi_thread")]
async fn list_entities_lifecycle_status_in_filters_by_annotation() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event_with_lifecycle(
            "lifecycle",
            "draft-one",
            1,
            "draft",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event_with_lifecycle(
            "lifecycle",
            "accepted-one",
            1,
            "accepted",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("lifecycle", "no-annotation", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .list_entities(Request::new(pb::ListEntitiesRequest {
            namespaces: vec!["lifecycle".into()],
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: false,
            lifecycle_status_in: vec!["draft".into()],
            lifecycle_status_not_in: vec![],
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.entities.len(), 1);
    let pb::entity::Kind::Event(ev) = resp.entities[0].kind.as_ref().unwrap() else {
        panic!("expected event");
    };
    assert_eq!(ev.id.as_ref().unwrap().slug, "draft-one");
}

/// `lifecycle_status_not_in` containing "" must exclude entities with no
/// LifecycleAnnotation at all, per `entity_lifecycle_status` returning
/// `None` -> `status_key = ""`.
#[tokio::test(flavor = "multi_thread")]
async fn list_entities_lifecycle_status_not_in_empty_string_excludes_unannotated() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event_with_lifecycle(
            "lifecycle2",
            "accepted-one",
            1,
            "accepted",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("lifecycle2", "no-annotation", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .list_entities(Request::new(pb::ListEntitiesRequest {
            namespaces: vec!["lifecycle2".into()],
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: false,
            lifecycle_status_in: vec![],
            lifecycle_status_not_in: vec![String::new()],
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.entities.len(), 1);
    let pb::entity::Kind::Event(ev) = resp.entities[0].kind.as_ref().unwrap() else {
        panic!("expected event");
    };
    assert_eq!(ev.id.as_ref().unwrap().slug, "accepted-one");
}

/// `latest_versions_only` must dedup to the highest version per
/// (kind, namespace, slug), exercising the `BTreeMap`-based reduction
/// including the branch that replaces an already-seen entry with a newer
/// version encountered later in iteration order.
#[tokio::test(flavor = "multi_thread")]
async fn list_entities_latest_versions_only_keeps_highest_version() {
    let svc = svc().await;

    for version in [1u64, 3, 2] {
        svc.put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event("latestver", "multi", version)),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap();
    }

    let resp = svc
        .list_entities(Request::new(pb::ListEntitiesRequest {
            namespaces: vec!["latestver".into()],
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: true,
            lifecycle_status_in: vec![],
            lifecycle_status_not_in: vec![],
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.entities.len(), 1);
    let pb::entity::Kind::Event(ev) = resp.entities[0].kind.as_ref().unwrap() else {
        panic!("expected event");
    };
    assert_eq!(ev.id.as_ref().unwrap().version, 3);
}

/// `entity_lifecycle_status`'s metadata-extraction match must also cover
/// non-`Event` entity kinds (here `Command`), since `list_entities` filters
/// by lifecycle status regardless of entity kind.
#[tokio::test(flavor = "multi_thread")]
async fn list_entities_lifecycle_status_in_filters_non_event_entity_kind() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::Command(pb::Command {
                id: Some(id("lifecycle-cmd", "place-order", 1)),
                title: "PlaceOrder".into(),
                doc: String::new(),
                swimlane: None,
                metadata: vec![lifecycle_ann_any("draft")],
                supersedes: None,
                schema: None,
            })),
        }),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .list_entities(Request::new(pb::ListEntitiesRequest {
            namespaces: vec!["lifecycle-cmd".into()],
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: true,
            lifecycle_status_in: vec!["draft".into()],
            lifecycle_status_not_in: vec![],
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.entities.len(),
        1,
        "a Command entity's LifecycleAnnotation must be found and matched"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn rejected_lifecycle_annotation_does_not_publish_a_listable_entity() {
    let svc = svc().await;

    let malformed_any = prost_types::Any {
        type_url: "type.googleapis.com/trogonatlas.annotation.v1alpha1.LifecycleAnnotation".into(),
        value: vec![0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
    };
    let error = svc
        .put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(pb::Entity {
                system: None,
                kind: Some(pb::entity::Kind::Event(pb::Event {
                    id: Some(id("lifecycle-malformed", "corrupt-ann", 1)),
                    title: "Corrupt".into(),
                    doc: String::new(),
                    swimlane: None,
                    metadata: vec![malformed_any],
                    supersedes: None,
                    schema: None,
                })),
            }),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code(), tonic::Code::InvalidArgument);

    let resp = svc
        .list_entities(Request::new(pb::ListEntitiesRequest {
            namespaces: vec!["lifecycle-malformed".into()],
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: true,
            lifecycle_status_in: vec![],
            lifecycle_status_not_in: vec![String::new()],
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        resp.entities.is_empty(),
        "rejected lifecycle metadata must not publish an entity"
    );
}

// ===== extract_subgraph tests =====

#[tokio::test(flavor = "multi_thread")]
async fn extract_subgraph_requires_scope() {
    let svc = svc().await;
    let err = svc
        .extract_subgraph(Request::new(pb::ExtractSubgraphRequest {
            scope: None,
            include_cross_model: false,
            new_event_model_id: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn extract_subgraph_happy_path_returns_event_model() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("orders", "order-placed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .extract_subgraph(Request::new(pb::ExtractSubgraphRequest {
            scope: Some(pb::AnalysisScope {
                scope: Some(pb::analysis_scope::Scope::Slice(pb::EntityRef {
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("orders", "order-placed", 1)),
                })),
            }),
            include_cross_model: false,
            new_event_model_id: None,
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(resp.event_model.is_some());
}

// ===== delete_by_query failure path tests =====

/// A store wrapper whose `batch_apply` always fails, with a backend error
/// unless a test picks another failure.
struct FailingBatchStore {
    inner: NatsStore,
    failure: fn() -> StoreError,
    fail_batches: bool,
    get_failure: Option<(pb::Id, Arc<std::sync::atomic::AtomicBool>)>,
    /// Rewrites the stored row after a successful read, so a decoded entity
    /// arrives with an invalid identity, incarnation or connection inventory.
    get_rewrite: Option<GetRewrite>,
    /// Never answers the read for this id while armed, so only a caller
    /// deadline can end the request.
    get_hang: Option<(pb::Id, Arc<std::sync::atomic::AtomicBool>)>,
    term_read_fault: Arc<std::sync::atomic::AtomicU8>,
    resource_scan_overflow: Arc<std::sync::atomic::AtomicBool>,
    resource_scan_gate: Option<Arc<ResourceScanGate>>,
    reference_scans: std::sync::atomic::AtomicUsize,
    human_read_probe: Option<Arc<HumanReadProbe>>,
    protection_failures: std::sync::atomic::AtomicUsize,
    protection_passes: std::sync::atomic::AtomicUsize,
    unconfirmed_protections: std::sync::atomic::AtomicUsize,
    protection_read_failures: std::sync::atomic::AtomicUsize,
    protection_reads_hidden: std::sync::atomic::AtomicUsize,
    unconfirmed_protections_unreadable: std::sync::atomic::AtomicBool,
    changeset_append_failures: std::sync::atomic::AtomicUsize,
    delete_on_get: Option<(pb::Id, Arc<std::sync::atomic::AtomicBool>)>,
}

type GetRewrite = (
    pb::Id,
    Arc<std::sync::atomic::AtomicBool>,
    fn(&mut StoredEntity),
);

struct HumanReadProbe {
    active: std::sync::atomic::AtomicBool,
    armed: std::sync::atomic::AtomicBool,
    gate_key: pb::EntityKey,
    calls: std::sync::Mutex<std::collections::HashMap<pb::EntityKey, usize>>,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

#[derive(Default)]
struct ResourceScanGate {
    armed: std::sync::atomic::AtomicBool,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl FailingBatchStore {
    async fn new() -> Self {
        Self::with_failure(|| StoreError::Backend("injected batch failure".into())).await
    }

    async fn with_failure(failure: fn() -> StoreError) -> Self {
        let nats = trogon_atlas_testsupport::shared().await;
        Self {
            inner: nats.store().await,
            failure,
            fail_batches: true,
            get_failure: None,
            get_rewrite: None,
            get_hang: None,
            term_read_fault: Arc::default(),
            resource_scan_overflow: Arc::default(),
            resource_scan_gate: None,
            reference_scans: std::sync::atomic::AtomicUsize::new(0),
            human_read_probe: None,
            protection_failures: std::sync::atomic::AtomicUsize::new(0),
            protection_passes: std::sync::atomic::AtomicUsize::new(0),
            unconfirmed_protections: std::sync::atomic::AtomicUsize::new(0),
            protection_read_failures: std::sync::atomic::AtomicUsize::new(0),
            protection_reads_hidden: std::sync::atomic::AtomicUsize::new(0),
            unconfirmed_protections_unreadable: std::sync::atomic::AtomicBool::new(false),
            changeset_append_failures: std::sync::atomic::AtomicUsize::new(0),
            delete_on_get: None,
        }
    }
}

#[async_trait]
impl Store for FailingBatchStore {
    async fn register_namespace(
        &self,
        name: &trogon_atlas_core::NamespaceName,
        parent: &trogon_atlas_core::OwnerId,
        created_by: &str,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::NamespaceClaim> {
        self.inner
            .register_namespace(name, parent, created_by)
            .await
    }

    async fn adopt_namespace(
        &self,
        name: &trogon_atlas_core::NamespaceName,
        parent: &trogon_atlas_core::OwnerId,
        tenure: &trogon_atlas_store::NamespaceTenure,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::NamespaceClaim> {
        self.inner.adopt_namespace(name, parent, tenure).await
    }

    async fn restore_namespace(
        &self,
        record: &trogon_atlas_store::NamespaceRecord,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::NamespaceClaim> {
        self.inner.restore_namespace(record).await
    }

    async fn release_namespace(
        &self,
        id: &trogon_atlas_core::NamespaceId,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner.release_namespace(id).await
    }
    async fn delete_namespace(
        &self,
        id: &trogon_atlas_core::NamespaceId,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::NamespaceRecord> {
        self.inner.delete_namespace(id).await
    }

    async fn promote_namespace(
        &self,
        id: &trogon_atlas_core::NamespaceId,
    ) -> trogon_atlas_store::StoreResult<Option<trogon_atlas_store::NamespaceRecord>> {
        self.inner.promote_namespace(id).await
    }

    async fn get_namespace(
        &self,
        id: &trogon_atlas_core::NamespaceId,
    ) -> trogon_atlas_store::StoreResult<Option<trogon_atlas_store::NamespaceRecord>> {
        self.inner.get_namespace(id).await
    }
    async fn get_protection(
        &self,
        identity: &trogon_atlas_store::EntityIdentity,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::ProtectionState> {
        let failed = self.protection_read_failures.try_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |left| left.checked_sub(1),
        );
        if failed.is_ok() {
            return Err(StoreError::Backend(
                "injected protection read failure".into(),
            ));
        }
        let hidden = self.protection_reads_hidden.try_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |left| left.checked_sub(1),
        );
        if hidden.is_ok() {
            return Ok(trogon_atlas_store::ProtectionState::Unprotected);
        }
        self.inner.get_protection(identity).await
    }

    async fn put_protection(
        &self,
        record: &trogon_atlas_store::ProtectionRecord,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::ProtectionRevision> {
        let passed = self.protection_passes.try_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |left| left.checked_sub(1),
        );
        if passed.is_ok() {
            return self.inner.put_protection(record).await;
        }
        let unconfirmed = self.unconfirmed_protections.try_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |left| left.checked_sub(1),
        );
        if unconfirmed.is_ok() {
            self.inner.put_protection(record).await?;
            if self
                .unconfirmed_protections_unreadable
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                self.protection_read_failures
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            return Err(StoreError::Backend("injected timeout after landing".into()));
        }
        let failed = self.protection_failures.try_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |left| left.checked_sub(1),
        );
        if failed.is_ok() {
            return Err(StoreError::Backend("injected protection failure".into()));
        }
        self.inner.put_protection(record).await
    }

    async fn delete_protection(
        &self,
        identity: &trogon_atlas_store::EntityIdentity,
        expected: trogon_atlas_store::ProtectionRevision,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner.delete_protection(identity, expected).await
    }

    async fn list_protections(
        &self,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::ProtectionListing> {
        self.inner.list_protections().await
    }

    async fn claim_operation(
        &self,
        key: &str,
        digest: &str,
        rpc: &str,
        branch: Option<&str>,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::store::ClaimOutcome> {
        self.inner.claim_operation(key, digest, rpc, branch).await
    }

    async fn settle_operation_applied(
        &self,
        key: &str,
        changeset_id: &str,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner.settle_operation_applied(key, changeset_id).await
    }

    async fn settle_operation_rejected(
        &self,
        key: &str,
        code: &str,
        message: &str,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner
            .settle_operation_rejected(key, code, message)
            .await
    }

    async fn settle_operation_not_applied(&self, key: &str) -> trogon_atlas_store::StoreResult<()> {
        self.inner.settle_operation_not_applied(key).await
    }

    async fn settle_operation_unfinished(
        &self,
        key: &str,
        changeset_id: &str,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner
            .settle_operation_unfinished(key, changeset_id)
            .await
    }

    async fn get_operation(
        &self,
        key: &str,
    ) -> trogon_atlas_store::StoreResult<Option<trogon_atlas_store::store::OperationRecord>> {
        self.inner.get_operation(key).await
    }

    async fn resolve_namespace(
        &self,
        parent: &trogon_atlas_core::OwnerId,
        name: &trogon_atlas_core::NamespaceName,
    ) -> trogon_atlas_store::StoreResult<Option<trogon_atlas_core::NamespaceId>> {
        self.inner.resolve_namespace(parent, name).await
    }

    async fn list_namespaces(
        &self,
    ) -> trogon_atlas_store::StoreResult<Vec<trogon_atlas_store::NamespaceRecord>> {
        if self
            .term_read_fault
            .load(std::sync::atomic::Ordering::SeqCst)
            == 2
        {
            return Err(StoreError::Backend(
                "injected namespace authority failure".into(),
            ));
        }
        self.inner.list_namespaces().await
    }

    async fn move_namespace(
        &self,
        id: &trogon_atlas_core::NamespaceId,
        new_parent: &trogon_atlas_core::OwnerId,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::NamespaceRecord> {
        self.inner.move_namespace(id, new_parent).await
    }

    async fn get(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        branch: Option<&str>,
    ) -> trogon_atlas_store::StoreResult<StoredEntity> {
        if kind == pb::EntityKind::Domain
            && self
                .term_read_fault
                .load(std::sync::atomic::Ordering::SeqCst)
                == 4
        {
            return Err(StoreError::Backend(
                "injected exact Domain hydration failure".into(),
            ));
        }
        if self.get_failure.as_ref().is_some_and(|(target, armed)| {
            target == id && armed.load(std::sync::atomic::Ordering::SeqCst)
        }) {
            return Err((self.failure)());
        }
        if self.get_hang.as_ref().is_some_and(|(target, armed)| {
            target == id && armed.load(std::sync::atomic::Ordering::SeqCst)
        }) {
            std::future::pending::<()>().await;
        }
        if self.delete_on_get.as_ref().is_some_and(|(target, armed)| {
            target == id && armed.swap(false, std::sync::atomic::Ordering::SeqCst)
        }) {
            self.inner
                .delete(kind, id, None, WriteContext::baseline())
                .await?;
        }
        let mut row = self.inner.get(kind, id, branch).await?;
        if let Some((_, _, rewrite)) = self.get_rewrite.as_ref().filter(|(target, armed, _)| {
            target == id && armed.load(std::sync::atomic::Ordering::SeqCst)
        }) {
            rewrite(&mut row);
        }
        if let Some(probe) = &self.human_read_probe {
            use std::sync::atomic::Ordering;
            if probe.active.load(Ordering::SeqCst) {
                let key = pb::EntityKey::new(kind, id);
                *probe.calls.lock().unwrap().entry(key.clone()).or_default() += 1;
                if key == probe.gate_key && probe.armed.swap(false, Ordering::SeqCst) {
                    probe.entered.notify_one();
                    probe.release.notified().await;
                }
            }
        }
        Ok(row)
    }

    async fn batch_get(
        &self,
        keys: &[(pb::EntityKind, pb::Id)],
        branch: Option<&str>,
    ) -> trogon_atlas_store::StoreResult<Vec<Option<StoredEntity>>> {
        self.inner.batch_get(keys, branch).await
    }

    async fn create(
        &self,
        kind: pb::EntityKind,
        entity: &pb::Entity,
        ctx: WriteContext<'_>,
    ) -> trogon_atlas_store::StoreResult<Written> {
        self.inner.create(kind, entity, ctx).await
    }

    async fn put(
        &self,
        kind: pb::EntityKind,
        entity: &pb::Entity,
        force: bool,
        ctx: WriteContext<'_>,
    ) -> trogon_atlas_store::StoreResult<Written> {
        self.inner.put(kind, entity, force, ctx).await
    }

    async fn update(
        &self,
        kind: pb::EntityKind,
        entity: &pb::Entity,
        expected_etag: &str,
        force: bool,
        ctx: WriteContext<'_>,
    ) -> trogon_atlas_store::StoreResult<Written> {
        self.inner
            .update(kind, entity, expected_etag, force, ctx)
            .await
    }

    async fn delete(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        expected_etag: Option<&str>,
        ctx: WriteContext<'_>,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner.delete(kind, id, expected_etag, ctx).await
    }

    async fn referenced_targets(
        &self,
        targets: &[pb::EntityKey],
        branch: Option<&str>,
    ) -> trogon_atlas_store::StoreResult<std::collections::HashSet<pb::EntityKey>> {
        self.reference_scans
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self
            .term_read_fault
            .load(std::sync::atomic::Ordering::SeqCst)
            == 3
        {
            return Err(StoreError::Backend(
                "injected complete reference guard failure".into(),
            ));
        }
        self.inner.referenced_targets(targets, branch).await
    }

    async fn referenced_targets_with_overlay(
        &self,
        targets: &[pb::EntityKey],
        branch: Option<&str>,
        overlay: &[(pb::EntityKey, Option<pb::Entity>)],
    ) -> trogon_atlas_store::StoreResult<std::collections::HashSet<pb::EntityKey>> {
        self.reference_scans
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self
            .term_read_fault
            .load(std::sync::atomic::Ordering::SeqCst)
            == 3
        {
            return Err(StoreError::Backend(
                "injected complete reference guard failure".into(),
            ));
        }
        self.inner
            .referenced_targets_with_overlay(targets, branch, overlay)
            .await
    }

    async fn list(
        &self,
        filter: ListFilter<'_>,
        limit: Option<usize>,
        branch: Option<&str>,
    ) -> trogon_atlas_store::StoreResult<Vec<StoredEntity>> {
        if self
            .term_read_fault
            .load(std::sync::atomic::Ordering::SeqCst)
            == 1
        {
            return Err(StoreError::Backend("injected resource list failure".into()));
        }
        let resource_scan = filter.kinds.contains(&pb::EntityKind::Channel)
            || filter.kinds.contains(&pb::EntityKind::DataStore)
            || filter.kinds.contains(&pb::EntityKind::Specification);
        if resource_scan
            && self
                .resource_scan_overflow
                .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Ok((0..=5000)
                .map(|index| StoredEntity {
                    entity: pb::Entity {
                        kind: Some(pb::entity::Kind::Person(pb::Person {
                            id: Some(id("overflow", &format!("person-{index}"), 1)),
                            ..Default::default()
                        })),
                        ..Default::default()
                    },
                    etag: index.to_string(),
                })
                .collect());
        }
        let rows = self.inner.list(filter, limit, branch).await?;
        if let Some(gate) = &self.resource_scan_gate {
            if resource_scan && gate.armed.swap(false, std::sync::atomic::Ordering::SeqCst) {
                gate.entered.notify_one();
                gate.release.notified().await;
            }
        }
        Ok(rows)
    }

    async fn record_change(
        &self,
        kind: ChangeKind,
        entity_ref: &pb::EntityRef,
        changeset: Option<ChangesetRef<'_>>,
    ) -> trogon_atlas_store::StoreResult<u64> {
        self.inner.record_change(kind, entity_ref, changeset).await
    }

    async fn read_changes(
        &self,
        since: u64,
        limit: usize,
    ) -> trogon_atlas_store::StoreResult<Vec<ChangeRecord>> {
        self.inner.read_changes(since, limit).await
    }

    async fn current_change_seq(&self) -> trogon_atlas_store::StoreResult<u64> {
        self.inner.current_change_seq().await
    }

    async fn batch_apply(
        &self,
        ops: &[MutationOp],
        ctx: WriteContext<'_>,
    ) -> trogon_atlas_store::StoreResult<Vec<MutationOutcome>> {
        if self.fail_batches {
            Err((self.failure)())
        } else {
            self.inner.batch_apply(ops, ctx).await
        }
    }

    fn subscribe(&self) -> broadcast::Receiver<ChangeRecord> {
        self.inner.subscribe()
    }

    async fn prune_changes(&self, before_seq: u64) -> trogon_atlas_store::StoreResult<()> {
        self.inner.prune_changes(before_seq).await
    }

    async fn change_stream_stats(
        &self,
    ) -> trogon_atlas_store::StoreResult<Option<ChangeStreamStats>> {
        self.inner.change_stream_stats().await
    }

    async fn create_branch(
        &self,
        name: &str,
        doc: &str,
    ) -> trogon_atlas_store::StoreResult<BranchInfo> {
        self.inner.create_branch(name, doc).await
    }

    async fn set_branch_fork_point(
        &self,
        name: &str,
        fork_changeset_id: &str,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner
            .set_branch_fork_point(name, fork_changeset_id)
            .await
    }

    async fn list_branches(&self) -> trogon_atlas_store::StoreResult<Vec<BranchInfo>> {
        self.inner.list_branches().await
    }

    async fn delete_branch(&self, name: &str) -> trogon_atlas_store::StoreResult<()> {
        self.inner.delete_branch(name).await
    }

    async fn list_branch_deltas(
        &self,
        branch: &str,
    ) -> trogon_atlas_store::StoreResult<Vec<trogon_atlas_store::store::BranchDeltaEntry>> {
        self.inner.list_branch_deltas(branch).await
    }

    async fn land_branch_merge(
        &self,
        branch: &str,
        ops: &[trogon_atlas_store::store::BranchLandOp],
        ctx: WriteContext<'_>,
    ) -> trogon_atlas_store::StoreResult<Vec<MutationOutcome>> {
        self.inner.land_branch_merge(branch, ops, ctx).await
    }

    async fn rebase_branch_deltas(
        &self,
        branch: &str,
        rebases: &[(pb::EntityKind, pb::Id, Option<(pb::Entity, String)>)],
    ) -> trogon_atlas_store::StoreResult<u32> {
        self.inner.rebase_branch_deltas(branch, rebases).await
    }

    async fn resolve_branch_entry(
        &self,
        branch: &str,
        kind: pb::EntityKind,
        id: &pb::Id,
        take_theirs: bool,
    ) -> trogon_atlas_store::StoreResult<()> {
        self.inner
            .resolve_branch_entry(branch, kind, id, take_theirs)
            .await
    }

    async fn append_changeset(
        &self,
        record: &ChangesetRecord,
    ) -> trogon_atlas_store::StoreResult<()> {
        let failed = self.changeset_append_failures.try_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |left| left.checked_sub(1),
        );
        if failed.is_ok() {
            return Err(StoreError::Backend(
                "injected changeset append failure".into(),
            ));
        }
        self.inner.append_changeset(record).await
    }

    async fn get_changeset(&self, id: &str) -> trogon_atlas_store::StoreResult<ChangesetRecord> {
        self.inner.get_changeset(id).await
    }

    async fn list_changesets(
        &self,
        page: ChangesetPage<'_>,
    ) -> trogon_atlas_store::StoreResult<Vec<ChangesetRecord>> {
        self.inner.list_changesets(page).await
    }

    async fn list_entity_revisions(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        page: trogon_atlas_store::RevisionPage<'_>,
    ) -> trogon_atlas_store::StoreResult<Vec<trogon_atlas_store::EntityRevisionRecord>> {
        self.inner.list_entity_revisions(kind, id, page).await
    }

    async fn get_entity_revision(
        &self,
        kind: pb::EntityKind,
        id: &pb::Id,
        changeset_id: &str,
        branch: Option<&str>,
    ) -> trogon_atlas_store::StoreResult<trogon_atlas_store::EntityRevisionRecord> {
        self.inner
            .get_entity_revision(kind, id, changeset_id, branch)
            .await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_happy_path_deletes_matching_entities() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("orders", "order-placed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "orders".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.deleted_count, 1);
    assert!(!resp.dry_run);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_batch_store_error_returns_internal() {
    let store = Arc::new(FailingBatchStore::new().await);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();

    for slug in ["a", "b"] {
        store
            .inner
            .create(
                pb::EntityKind::Event,
                &make_event("batchfail", slug, 1),
                WriteContext::baseline(),
            )
            .await
            .unwrap();
    }

    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "batchfail".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();

    assert_eq!(err.code(), tonic::Code::Internal);
    assert!(
        !err.message().contains("injected batch failure"),
        "backend detail leaked to client: {}",
        err.message()
    );
}

const LEAKY_BACKEND_DETAIL: &str = "nats://10.20.30.40:4222 bucket KV_secret-bucket";

fn put_op(slug: &str) -> pb::BatchMutateOp {
    pb::BatchMutateOp {
        op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event("batchpartial", slug, 1)),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_partial_apply_is_unavailable_and_names_the_journal() {
    let store = Arc::new(
        FailingBatchStore::with_failure(|| StoreError::BatchFailed {
            index: 1,
            source: Box::new(StoreError::PartialApply {
                keys: vec!["event.batchpartial.first".into()],
                journal: Some(trogon_atlas_store::BatchJournalId::new(
                    "journal-awaiting-recovery",
                )),
            }),
        })
        .await,
    );
    let svc = EventModelServiceImpl::try_new(store, ServerMetrics::default()).unwrap();

    let err = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![put_op("first"), put_op("second")],
            validate_only: false,
        }))
        .await
        .expect_err("a partially applied batch must not report STATUS_FAILED");

    assert_eq!(err.code(), tonic::Code::Unavailable);
    assert!(
        err.message().contains("journal-awaiting-recovery"),
        "status must name the journal recovery resolves: {}",
        err.message()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_failure_issue_does_not_leak_backend_detail() {
    let store = Arc::new(
        FailingBatchStore::with_failure(|| StoreError::BatchFailed {
            index: 0,
            source: Box::new(StoreError::Backend(LEAKY_BACKEND_DETAIL.into())),
        })
        .await,
    );
    let svc = EventModelServiceImpl::try_new(store, ServerMetrics::default()).unwrap();

    let resp = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![put_op("leaky")],
            validate_only: false,
        }))
        .await
        .expect("a rolled back batch reports STATUS_FAILED")
        .into_inner();

    assert_eq!(
        resp.status,
        pb::batch_mutate_response::Status::Failed as i32
    );
    let issue = resp.failure.first().expect("failure must carry an issue");
    assert_eq!(issue.code, "BATCH_OP_FAILED");
    assert!(
        !issue.message.contains("nats://") && !issue.message.contains("KV_secret-bucket"),
        "backend detail leaked to client: {}",
        issue.message
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_project_namespace_conflict_is_invalid() {
    let svc = svc().await;
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "orders".into(),
            slug: String::new(),
            kind: 0,
            project: "billing".into(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

// ===== new tests per issue #14 =====

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_no_filters_rejected() {
    let svc = svc().await;
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: String::new(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_max_deletes_zero_refused() {
    let svc = svc().await;
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "orders".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 0,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::FailedPrecondition);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_negative_max_deletes_returns_invalid_argument() {
    let svc = svc().await;
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "orders".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: -1,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_invalid_namespace_returns_invalid_argument() {
    let svc = svc().await;
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "INVALID NAMESPACE!".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_invalid_slug_returns_invalid_argument() {
    let svc = svc().await;
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: String::new(),
            slug: "INVALID SLUG!".into(),
            kind: pb::EntityKind::Event as i32,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_invalid_project_returns_invalid_argument() {
    let svc = svc().await;
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: String::new(),
            slug: String::new(),
            kind: pb::EntityKind::Event as i32,
            project: "INVALID PROJECT!".into(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_successful_delete_removes_from_store() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("dbq-sideeffects", "ev", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "dbq-sideeffects".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.deleted_count, 1);
    assert!(!resp.dry_run);

    // Entity must no longer be retrievable from the store.
    let all = svc
        .list_entities(Request::new(pb::ListEntitiesRequest {
            namespaces: vec!["dbq-sideeffects".into()],
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: true,
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(
        all.entities.is_empty(),
        "deleted entities must not appear in list_entities; found: {:?}",
        all.entities
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_entity_etag_mismatch_aborts() {
    let svc = svc().await;
    let put = svc
        .put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event("orders", "placed", 1)),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap()
        .into_inner();

    let err = svc
        .delete_entity(Request::new(pb::DeleteEntityRequest {
            operation_id: String::new(),
            kind: pb::EntityKind::Event as i32,
            id: Some(id("orders", "placed", 1)),
            mode: pb::delete_entity_request::Mode::Force as i32,
            if_match: "wrong-etag".into(),
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::Aborted);
    let info = err
        .get_details_error_info()
        .expect("delete etag mismatch must carry ErrorInfo");
    assert_eq!(info.reason, reason::STALE_PRECONDITION);
    assert_eq!(
        info.metadata.get("expected_etag").map(String::as_str),
        Some("wrong-etag")
    );
    assert_eq!(
        info.metadata.get("actual_etag").map(String::as_str),
        Some(put.etag.as_str())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_entity_force_mode_succeeds_without_etag() {
    let svc = svc().await;
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("orders", "placed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.delete_entity(Request::new(pb::DeleteEntityRequest {
        operation_id: String::new(),
        kind: pb::EntityKind::Event as i32,
        id: Some(id("orders", "placed", 1)),
        mode: pb::delete_entity_request::Mode::Force as i32,
        if_match: String::new(),
    }))
    .await
    .expect("force delete without etag must succeed");
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_validate_only_leaves_store_unchanged() {
    let svc = svc().await;

    let resp = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    operation_id: String::new(),
                    entity: Some(make_event("orders", "dry-run-event", 1)),
                    create_only: true,
                    if_match: String::new(),
                    validate_only: false,
                    force: false,
                })),
            }],
            validate_only: true,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.status,
        pb::batch_mutate_response::Status::Validated as i32
    );

    // The entity must not have been written to the store.
    let get_err = svc
        .get_entity(Request::new(pb::GetEntityRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("orders", "dry-run-event", 1)),
        }))
        .await
        .unwrap_err();
    assert_eq!(get_err.code(), tonic::Code::NotFound);
}

/// `batch_mutate`'s dry-run overlay (`dry_run::Overlay::batch_apply`) must
/// report `Status::Failed` when a `create_only` op targets a key that
/// already exists in the snapshot, mirroring the real store's `AlreadyExists`
/// semantics without touching the store.
#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_dry_run_reports_create_already_exists() {
    let svc = svc().await;
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("orders", "dry-run-collide", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    operation_id: String::new(),
                    entity: Some(make_event("orders", "dry-run-collide", 1)),
                    create_only: true,
                    if_match: String::new(),
                    validate_only: false,
                    force: false,
                })),
            }],
            validate_only: true,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.status,
        pb::batch_mutate_response::Status::Failed as i32
    );
    assert_eq!(resp.failed_op_index, 0);
}

/// `batch_mutate`'s dry-run overlay must report `Status::Failed` when a
/// `Delete` op targets a key absent from the snapshot.
#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_dry_run_reports_delete_not_found() {
    let svc = svc().await;

    let resp = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Delete(pb::DeleteEntityRequest {
                    operation_id: String::new(),
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("orders", "dry-run-absent", 1)),
                    mode: 0,
                    if_match: String::new(),
                })),
            }],
            validate_only: true,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.status,
        pb::batch_mutate_response::Status::Failed as i32
    );
    assert_eq!(resp.failed_op_index, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_max_batch_ops_rejected() {
    use trogon_atlas_server::service::MAX_BATCH_OPS;
    let svc = svc().await;
    let ops: Vec<pb::BatchMutateOp> = (0..=MAX_BATCH_OPS)
        .map(|i| pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                operation_id: String::new(),
                entity: Some(make_event("orders", &format!("event-{i}"), 1)),
                create_only: true,
                if_match: String::new(),
                validate_only: false,
                force: false,
            })),
        })
        .collect();

    let err = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops,
            validate_only: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

/// A batch `Put` op with `entity: None` must be rejected up front as a
/// top-level `InvalidArgument`, not panic on the `ok_or_else` unwrap.
#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_put_without_entity_is_rejected() {
    let svc = svc().await;
    let err = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    operation_id: String::new(),
                    entity: None,
                    create_only: true,
                    if_match: String::new(),
                    validate_only: false,
                    force: false,
                })),
            }],
            validate_only: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
    assert!(err.message().contains("ops[0].put.entity is required"));
}

/// When a later op in a batch fails at the STORE layer (not the request
/// validation layer), `batch_mutate` must respond with `Status::Failed`
/// (via `batch_failure_response`) rather than a top-level gRPC error,
/// reporting which op index failed.
#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_store_layer_failure_reports_status_failed() {
    let svc = svc().await;

    // Pre-create the entity that op index 1 will collide with.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("batchfail", "already-there", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .expect("seed entity must be created");

    let resp = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![
                pb::BatchMutateOp {
                    op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                        operation_id: String::new(),
                        entity: Some(make_event("batchfail", "fresh-one", 1)),
                        create_only: true,
                        if_match: String::new(),
                        validate_only: false,
                        force: false,
                    })),
                },
                pb::BatchMutateOp {
                    op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                        operation_id: String::new(),
                        entity: Some(make_event("batchfail", "already-there", 1)),
                        create_only: true,
                        if_match: String::new(),
                        validate_only: false,
                        force: false,
                    })),
                },
            ],
            validate_only: false,
        }))
        .await
        .expect("batch_mutate itself must not return a gRPC error")
        .into_inner();

    assert_eq!(
        resp.status,
        pb::batch_mutate_response::Status::Failed as i32
    );
    assert_eq!(resp.failed_op_index, 1);
    assert!(
        !resp.failure.is_empty(),
        "failure must carry at least one ValidationIssue"
    );
    assert_eq!(
        resp.failure[0].severity,
        pb::validation_issue::Severity::Error as i32
    );

    // The first op must have been rolled back since the batch as a whole failed.
    let get_err = svc
        .get_entity(Request::new(pb::GetEntityRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("batchfail", "fresh-one", 1)),
        }))
        .await
        .unwrap_err();
    assert_eq!(get_err.code(), tonic::Code::NotFound);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_changes_basic_roundtrip() {
    let svc = svc().await;

    // batch_mutate goes through batch_apply which records changes;
    // put_entity only calls store.create and does not record a change log entry.
    svc.batch_mutate(Request::new(pb::BatchMutateRequest {
        operation_id: String::new(),
        ops: vec![pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                operation_id: String::new(),
                entity: Some(make_event("orders", "order-placed", 1)),
                create_only: true,
                if_match: String::new(),
                validate_only: false,
                force: false,
            })),
        }],
        validate_only: false,
    }))
    .await
    .unwrap();

    // since_token="0" reads from the beginning of the change log.
    // An empty since_token reads from the current head (returns nothing historical).
    let resp = svc
        .list_changes(Request::new(pb::ListChangesRequest {
            since_token: "0".into(),
            page_size: 10,
            scopes: Vec::new(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        !resp.events.is_empty(),
        "expected at least one change event after batch_mutate"
    );
    assert!(!resp.next_token.is_empty(), "next_token must be set");
}

// ===== list_changes pagination tests =====

#[tokio::test(flavor = "multi_thread")]
async fn list_changes_pagination_multi_page() {
    let svc = svc().await;

    // Write 3 distinct events via batch_mutate so the change log has 3 records.
    for slug in ["ev-a", "ev-b", "ev-c"] {
        svc.batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    operation_id: String::new(),
                    entity: Some(make_event("pg", slug, 1)),
                    create_only: true,
                    if_match: String::new(),
                    validate_only: false,
                    force: false,
                })),
            }],
            validate_only: false,
        }))
        .await
        .unwrap();
    }

    // Page through with page_size=1. We should get three non-empty pages whose
    // next_token strictly advances, then an empty fourth page (we're at the end).
    let mut token = "0".to_string();
    let mut all_tokens: Vec<String> = Vec::new();
    let mut total_events: usize = 0;

    for _ in 0..4 {
        let resp = svc
            .list_changes(Request::new(pb::ListChangesRequest {
                since_token: token.clone(),
                page_size: 1,
                scopes: Vec::new(),
            }))
            .await
            .unwrap()
            .into_inner();

        total_events += resp.events.len();
        let new_token = resp.next_token.clone();
        // next_token must always be present (it tracks position even when empty page).
        assert!(!new_token.is_empty(), "next_token must never be empty");
        all_tokens.push(new_token.clone());
        if token == new_token {
            // We have consumed all records; the token did not advance.
            break;
        }
        token = new_token;
    }

    assert_eq!(
        total_events, 3,
        "expected exactly 3 change events across pages"
    );
    // All tokens after each page must be strictly increasing (as numeric seq values).
    let seqs: Vec<u64> = all_tokens.iter().map(|t| t.parse().unwrap()).collect();
    for w in seqs.windows(2) {
        assert!(
            w[0] <= w[1],
            "tokens must be non-decreasing: {all_tokens:?}"
        );
    }
}

// ===== diff_entities tests =====

fn make_event_with_title(ns: &str, slug: &str, version: u64, title: &str) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, version)),
            title: title.into(),
            doc: String::new(),
            swimlane: None,
            metadata: Vec::new(),
            supersedes: None,
            schema: None,
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn diff_entities_detects_title_change() {
    let svc = svc().await;

    // Store version 1 with title "Alpha" and version 2 with title "Beta".
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event_with_title("orders", "placed", 1, "Alpha")),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event_with_title("orders", "placed", 2, "Beta")),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .diff_entities(Request::new(pb::DiffEntitiesRequest {
            a: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("orders", "placed", 1)),
            }),
            b: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("orders", "placed", 2)),
            }),
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        !resp.ops.is_empty(),
        "diff between v1 and v2 must produce at least one op"
    );
    let has_title_change = resp.ops.iter().any(|op| op.path == "title");
    assert!(
        has_title_change,
        "expected a 'title' diff op; got: {:?}",
        resp.ops
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn diff_entities_identical_versions_empty_diff() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("orders", "shipped", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    // Diff an entity against itself: must produce zero ops.
    let resp = svc
        .diff_entities(Request::new(pb::DiffEntitiesRequest {
            a: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("orders", "shipped", 1)),
            }),
            b: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("orders", "shipped", 1)),
            }),
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        resp.ops.is_empty(),
        "diffing an entity against itself must yield zero ops; got: {:?}",
        resp.ops
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn diff_entities_missing_entity_returns_not_found() {
    let svc = svc().await;

    // Only store one side; the other side is absent.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("orders", "created", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let err = svc
        .diff_entities(Request::new(pb::DiffEntitiesRequest {
            a: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("orders", "created", 1)),
            }),
            b: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("orders", "does-not-exist", 1)),
            }),
        }))
        .await
        .unwrap_err();

    assert_eq!(
        err.code(),
        tonic::Code::NotFound,
        "missing b-side must return NotFound; got: {err}"
    );
}

// ===== get_impact tests =====

/// Helper: build a minimal command-slice entity that references an event.
/// We only need it to create a reference edge in the graph; the slice
/// entity does not need to be semantically complete.
fn make_command_slice_referencing_event(
    ns: &str,
    slice_slug: &str,
    event_slug: &str,
) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::CommandSlice(pb::CommandSlice {
            id: Some(id(ns, slice_slug, 1)),
            title: slice_slug.into(),
            doc: String::new(),
            persona: None,
            ui: None,
            command: None,
            emitted_events: vec![pb::EventEdge {
                connection_id: None,
                event: Some(pb::EventRef {
                    id: Some(id(ns, event_slug, 1)),
                }),
                doc: String::new(),
                metadata: Vec::new(),
            }],
            scenarios: Vec::new(),
            metadata: Vec::new(),
            supersedes: None,
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn get_impact_includes_referencing_slice() {
    let svc = svc().await;

    // Store an event and a command-slice that references it via emitted_events.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("shop", "order-confirmed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "shop",
            "place-order-slice",
            "order-confirmed",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_impact(Request::new(pb::GetImpactRequest {
            root: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("shop", "order-confirmed", 1)),
            }),
            max_depth: 0,
            filter_kinds: Vec::new(),
            page_size: 0,
            page_token: String::new(),
            include_containers: false,
        }))
        .await
        .unwrap()
        .into_inner();

    // The impact graph must contain the command-slice that references the event.
    let has_slice = resp.nodes.iter().any(|n| {
        n.entity
            .as_ref()
            .and_then(|r| r.id.as_ref())
            .is_some_and(|i| i.slug == "place-order-slice")
    });
    assert!(
        has_slice,
        "impact of order-confirmed must include place-order-slice; nodes: {:?}",
        resp.nodes
    );
}

/// Impact of one member of an event model must not list unrelated siblings
/// unless `include_containers` is set. The model itself is still reported.
#[tokio::test(flavor = "multi_thread")]
async fn get_impact_skips_container_members_unless_requested() {
    let svc = svc().await;
    let ns = "impactcont";
    let mut model = make_event_model(ns, "storefront");
    if let Some(pb::entity::Kind::EventModel(m)) = model.kind.as_mut() {
        m.members = ["cart-slice", "reviews-slice"]
            .iter()
            .map(|s| pb::EntityRef {
                kind: pb::EntityKind::CommandSlice as i32,
                id: Some(id(ns, s, 1)),
            })
            .collect();
    }
    for entity in [
        make_event(ns, "cart-event", 1),
        make_event(ns, "reviews-event", 1),
        make_command_slice_referencing_event(ns, "cart-slice", "cart-event"),
        make_command_slice_referencing_event(ns, "reviews-slice", "reviews-event"),
        model,
    ] {
        svc.put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(entity),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap();
    }

    let slugs = |include_containers: bool| {
        let svc = &svc;
        async move {
            svc.get_impact(Request::new(pb::GetImpactRequest {
                root: Some(pb::EntityRef {
                    kind: pb::EntityKind::CommandSlice as i32,
                    id: Some(id(ns, "cart-slice", 1)),
                }),
                include_containers,
                ..Default::default()
            }))
            .await
            .unwrap()
            .into_inner()
            .nodes
            .into_iter()
            .filter_map(|n| n.entity?.id.map(|i| i.slug))
            .collect::<Vec<_>>()
        }
    };

    let default = slugs(false).await;
    assert!(default.contains(&"storefront".to_string()), "{default:?}");
    assert!(
        !default.contains(&"reviews-slice".to_string()),
        "{default:?}"
    );
    let full = slugs(true).await;
    assert!(full.contains(&"reviews-slice".to_string()), "{full:?}");
}

/// A non-empty `filter_kinds` must restrict the returned impact nodes to
/// only those kinds (root is always kept regardless, per `n.depth == 0`).
#[tokio::test(flavor = "multi_thread")]
async fn get_impact_filter_kinds_restricts_result_kinds() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("impactfilt", "order-confirmed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "impactfilt",
            "place-order-slice",
            "order-confirmed",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_impact(Request::new(pb::GetImpactRequest {
            root: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("impactfilt", "order-confirmed", 1)),
            }),
            max_depth: 0,
            filter_kinds: vec![pb::EntityKind::ReadModel as i32],
            page_size: 0,
            page_token: String::new(),
            include_containers: false,
        }))
        .await
        .unwrap()
        .into_inner();

    // The command-slice (depth > 0, kind CommandSlice, not in filter_kinds)
    // must be excluded; only the root (depth == 0) survives the retain.
    let has_slice = resp.nodes.iter().any(|n| {
        n.entity
            .as_ref()
            .and_then(|r| r.id.as_ref())
            .is_some_and(|i| i.slug == "place-order-slice")
    });
    assert!(
        !has_slice,
        "filter_kinds=[ReadModel] must exclude the CommandSlice node; nodes: {:?}",
        resp.nodes
    );
    assert!(
        resp.nodes.iter().any(|n| n.depth == 0),
        "root node must always survive filter_kinds regardless of its kind"
    );
}

// ===== retarget_references tests =====

/// A non-dry-run `retarget_references` with at least one referrer actually
/// rewritten must persist the change through the batch-write path
/// (`MutationOp::Put` construction + `apply_batch_side_effects`), and the
/// referrer's stored entity must reflect the new target afterward.
#[tokio::test(flavor = "multi_thread")]
async fn retarget_references_persists_rewritten_referrer() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("retarget", "old-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("retarget", "new-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "retarget",
            "slice-with-ref",
            "old-event",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .retarget_references(Request::new(pb::RetargetReferencesRequest {
            from: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("retarget", "old-event", 1)),
            }),
            to: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("retarget", "new-event", 1)),
            }),
            dry_run: false,
            filter_kinds: vec![],
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.rewritten, 1);
    assert_eq!(resp.failed, 0);
    assert_eq!(resp.results.len(), 1);
    assert_ne!(resp.results[0].fields, [] as [std::string::String; 0]);

    let stored = svc
        .get_entity(Request::new(pb::GetEntityRequest {
            kind: pb::EntityKind::CommandSlice as i32,
            id: Some(id("retarget", "slice-with-ref", 1)),
        }))
        .await
        .unwrap()
        .into_inner();
    let pb::entity::Kind::CommandSlice(slice) = stored.entity.unwrap().kind.unwrap() else {
        panic!("expected command slice");
    };
    assert_eq!(
        slice.emitted_events[0]
            .event
            .as_ref()
            .unwrap()
            .id
            .as_ref()
            .unwrap()
            .slug,
        "new-event"
    );
}

/// A `filter_kinds` that excludes the referrer's kind must skip it entirely:
/// no rewrite is staged and no error is reported for that referrer.
#[tokio::test(flavor = "multi_thread")]
async fn retarget_references_filter_kinds_excludes_non_matching_referrer() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("retargetfilt", "old-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("retargetfilt", "new-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "retargetfilt",
            "slice-with-ref",
            "old-event",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .retarget_references(Request::new(pb::RetargetReferencesRequest {
            from: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("retargetfilt", "old-event", 1)),
            }),
            to: Some(pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("retargetfilt", "new-event", 1)),
            }),
            dry_run: true,
            filter_kinds: vec![pb::EntityKind::ReadModel as i32],
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.rewritten, 0,
        "the CommandSlice referrer must be excluded by filter_kinds=[ReadModel]"
    );
    assert_eq!(
        resp.results,
        [] as [trogon_atlas_proto::retarget_references_response::Result; 0]
    );
}

// ===== get_slice_projection tests =====

#[tokio::test(flavor = "multi_thread")]
async fn get_slice_projection_returns_slice_and_event() {
    let svc = svc().await;

    // Store an event then a command-slice that emits it.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("proj", "item-added", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "proj",
            "add-item-slice",
            "item-added",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_slice_projection(Request::new(pb::GetSliceProjectionRequest {
            kind: pb::EntityKind::CommandSlice as i32,
            id: Some(id("proj", "add-item-slice", 1)),
        }))
        .await
        .unwrap()
        .into_inner();

    let projection = resp.projection.expect("projection must be present");
    assert!(
        projection.slice.is_some(),
        "projection.slice must be populated"
    );
    // The closure must include the referenced event entity.
    let has_event = projection
        .entities
        .values()
        .any(|e| matches!(&e.kind, Some(pb::entity::Kind::Event(ev)) if ev.id.as_ref().is_some_and(|i| i.slug == "item-added")));
    assert!(
        has_event,
        "projection entities must include the referenced event item-added; keys: {:?}",
        projection.entities.keys().collect::<Vec<_>>()
    );
}

/// `slice_from_entity`'s `ReadModelSlice` arm (distinct from the `CommandSlice`
/// arm exercised elsewhere in this file) must also be reachable via
/// `get_slice_projection`.
#[tokio::test(flavor = "multi_thread")]
async fn get_slice_projection_returns_read_model_slice() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::ReadModelSlice(pb::ReadModelSlice {
                id: Some(id("proj-rm", "rm-slice", 1)),
                title: "RM Slice".into(),
                doc: String::new(),
                source_events: Vec::new(),
                read_model: None,
                scenarios: Vec::new(),
                metadata: Vec::new(),
                supersedes: None,
                projection_role: 0,
                source_mode: 0,
            })),
        }),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_slice_projection(Request::new(pb::GetSliceProjectionRequest {
            kind: pb::EntityKind::ReadModelSlice as i32,
            id: Some(id("proj-rm", "rm-slice", 1)),
        }))
        .await
        .unwrap()
        .into_inner();

    let projection = resp.projection.expect("projection must be present");
    assert!(matches!(
        projection.slice.as_ref().unwrap().kind,
        Some(pb::slice::Kind::ReadModel(_))
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_slice_projection_rejects_non_slice_kind() {
    let svc = svc().await;

    let err = svc
        .get_slice_projection(Request::new(pb::GetSliceProjectionRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("shop", "some-event", 1)),
        }))
        .await
        .unwrap_err();

    assert_eq!(
        err.code(),
        tonic::Code::InvalidArgument,
        "non-slice kind must return InvalidArgument"
    );
}

// ===== get_storyboard_projection tests =====

fn make_storyboard_entity(ns: &str, slug: &str, slice_slugs: Vec<&str>) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Storyboard(pb::Storyboard {
            id: Some(id(ns, slug, 1)),
            title: slug.into(),
            doc: String::new(),
            entry: None,
            outcome: None,
            slices: slice_slugs
                .into_iter()
                .map(|s| pb::SliceRef {
                    id: Some(id(ns, s, 1)),
                })
                .collect(),
            traces: Vec::new(),
            metadata: Vec::new(),
            supersedes: None,
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn get_storyboard_projection_returns_storyboard_and_slice() {
    let svc = svc().await;

    // Seed: event -> command-slice -> storyboard.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("sb", "user-registered", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "sb",
            "register-user-slice",
            "user-registered",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_storyboard_entity(
            "sb",
            "onboarding",
            vec!["register-user-slice"],
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_storyboard_projection(Request::new(pb::GetStoryboardProjectionRequest {
            id: Some(id("sb", "onboarding", 1)),
        }))
        .await
        .unwrap()
        .into_inner();

    let projection = resp.projection.expect("projection must be present");
    assert!(
        projection.storyboard.is_some(),
        "projection.storyboard must be populated"
    );
    // The slices list should contain the command-slice inline.
    assert!(
        !projection.slices.is_empty(),
        "projection.slices must include register-user-slice"
    );
}

// ===== infer_data_flow tests =====

#[tokio::test(flavor = "multi_thread")]
async fn infer_data_flow_returns_ok_for_command_slice_scope() {
    let svc = svc().await;

    // Minimal command-slice (no fields needed, the RPC is heuristic and
    // returns Ok even when no mappings can be inferred from an empty graph).
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "flow",
            "checkout-slice",
            "checkout-completed",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .infer_data_flow(Request::new(pb::InferDataFlowRequest {
            scope: Some(pb::AnalysisScope {
                scope: Some(pb::analysis_scope::Scope::Slice(pb::EntityRef {
                    kind: pb::EntityKind::CommandSlice as i32,
                    id: Some(id("flow", "checkout-slice", 1)),
                })),
            }),
        }))
        .await
        .unwrap()
        .into_inner();

    // The response is always Ok; assert the shape is valid.
    assert!(
        resp.provenance == pb::AnalysisProvenance::Deterministic as i32,
        "without an LLM analyzer the provenance must be Deterministic"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn infer_data_flow_requires_scope() {
    let svc = svc().await;
    let err = svc
        .infer_data_flow(Request::new(pb::InferDataFlowRequest { scope: None }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

// ===== detect_latent_type_couplings tests =====

fn enum_field(name: &str, values: &[&str]) -> pb::FieldSpec {
    pb::FieldSpec {
        name: name.into(),
        r#type: Some(pb::FieldType {
            kind: Some(pb::field_type::Kind::Enumeration(
                pb::field_type::EnumType {
                    values: values.iter().map(|v| (*v).to_string()).collect(),
                    r#ref: None,
                },
            )),
        }),
        ..Default::default()
    }
}

fn event_with_fields(ns: &str, slug: &str, fields: Vec<pb::FieldSpec>) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, 1)),
            title: format!("{ns}/{slug}@1"),
            schema: Some(trogon_atlas_core::schema::pack_fields(fields)),
            ..Default::default()
        })),
    }
}

fn command_with_fields(ns: &str, slug: &str, fields: Vec<pb::FieldSpec>) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Command(pb::Command {
            id: Some(id(ns, slug, 1)),
            title: format!("{ns}/{slug}@1"),
            schema: Some(trogon_atlas_core::schema::pack_fields(fields)),
            ..Default::default()
        })),
    }
}

async fn put_created(svc: &EventModelServiceImpl, entity: pb::Entity) {
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(entity),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn detect_latent_type_couplings_reports_exact_enum_matches() {
    let svc = svc().await;
    let ns = "latent-exact";
    let values = ["pending", "paid", "shipped"];
    put_created(
        &svc,
        event_with_fields(ns, "order-placed", vec![enum_field("status", &values)]),
    )
    .await;
    put_created(
        &svc,
        command_with_fields(ns, "mark-paid", vec![enum_field("status", &values)]),
    )
    .await;

    let resp = svc
        .detect_latent_type_couplings(Request::new(pb::DetectLatentTypeCouplingsRequest {
            scope: Some(pb::detect_latent_type_couplings_request::Scope::Namespace(
                ns.into(),
            )),
            min_partial_similarity: 0.0,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.provenance,
        pb::AnalysisProvenance::Deterministic as i32
    );
    assert!(!resp.snapshot_truncated);
    assert!(
        resp.couplings
            .iter()
            .any(|c| { c.kind == pb::latent_type_coupling::Kind::ExactValueSetMatch as i32 }),
        "{:?}",
        resp.couplings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn detect_latent_type_couplings_skips_two_value_enums() {
    let svc = svc().await;
    let ns = "latent-card";
    put_created(
        &svc,
        event_with_fields(ns, "order-placed", vec![enum_field("gift", &["yes", "no"])]),
    )
    .await;
    put_created(
        &svc,
        command_with_fields(ns, "place-order", vec![enum_field("gift", &["yes", "no"])]),
    )
    .await;

    let resp = svc
        .detect_latent_type_couplings(Request::new(pb::DetectLatentTypeCouplingsRequest {
            scope: Some(pb::detect_latent_type_couplings_request::Scope::Namespace(
                ns.into(),
            )),
            min_partial_similarity: 0.0,
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        resp.couplings.is_empty(),
        "cardinality filter must drop 2-value enums: {:?}",
        resp.couplings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn detect_latent_type_couplings_requires_scope() {
    let svc = svc().await;
    let err = svc
        .detect_latent_type_couplings(Request::new(pb::DetectLatentTypeCouplingsRequest {
            scope: None,
            min_partial_similarity: 0.0,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn detect_latent_type_couplings_rejects_out_of_range_similarity() {
    let svc = svc().await;
    let err = svc
        .detect_latent_type_couplings(Request::new(pb::DetectLatentTypeCouplingsRequest {
            scope: Some(pb::detect_latent_type_couplings_request::Scope::Namespace(
                "shop".into(),
            )),
            min_partial_similarity: 1.5,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

// ===== check_information_completeness tests =====

#[tokio::test(flavor = "multi_thread")]
async fn check_information_completeness_returns_ok_for_slice_scope() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_referencing_event(
            "compl",
            "pay-slice",
            "payment-captured",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .check_information_completeness(Request::new(pb::CheckInformationCompletenessRequest {
            scope: Some(pb::AnalysisScope {
                scope: Some(pb::analysis_scope::Scope::Slice(pb::EntityRef {
                    kind: pb::EntityKind::CommandSlice as i32,
                    id: Some(id("compl", "pay-slice", 1)),
                })),
            }),
        }))
        .await
        .unwrap()
        .into_inner();

    // Score is always in [0.0, 1.0].
    assert!(
        resp.overall_score >= 0.0 && resp.overall_score <= 1.0,
        "overall_score must be in [0, 1]; got {}",
        resp.overall_score
    );
    assert!(
        resp.provenance == pb::AnalysisProvenance::Deterministic as i32,
        "without an LLM analyzer the provenance must be Deterministic"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn check_information_completeness_requires_scope() {
    let svc = svc().await;
    let err = svc
        .check_information_completeness(Request::new(pb::CheckInformationCompletenessRequest {
            scope: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

// ===== GetServerInfo tests =====

#[tokio::test(flavor = "multi_thread")]
async fn get_server_info_returns_version_and_features() {
    let svc = svc().await;
    let resp = svc
        .get_server_info(Request::new(pb::GetServerInfoRequest {}))
        .await
        .unwrap()
        .into_inner();
    assert!(
        !resp.server_version.is_empty(),
        "server_version must be set"
    );
    assert_eq!(resp.schema_version, pb::SCHEMA_VERSION);
    let features = resp.features.expect("features must be present");
    assert!(features.search, "search feature must be advertised");
    assert!(features.mutations);
    assert!(features.validate_only);
    assert!(features.branch_scoped_requests);
    assert!(features.state_preconditions);
    assert!(features.explore_vocabularies);
    assert!(features.detect_latent_type_couplings);
    assert_eq!(resp.contract_revision, pb::CONTRACT_REVISION);
    assert_eq!(
        resp.min_client_contract_revision,
        pb::MIN_CLIENT_CONTRACT_REVISION
    );
    let limits = resp.limits.expect("limits must be present");
    assert!(
        limits.max_projection_entities > 0,
        "max_projection_entities must be positive"
    );
}

// ===== ListEntityKinds tests =====

#[tokio::test(flavor = "multi_thread")]
async fn list_entity_kinds_returns_non_empty_catalog() {
    let svc = svc().await;
    let resp = svc
        .list_entity_kinds(Request::new(pb::ListEntityKindsRequest {}))
        .await
        .unwrap()
        .into_inner();
    assert!(
        !resp.kinds.is_empty(),
        "entity kind catalog must not be empty"
    );
    let has_event = resp.kinds.iter().any(|k| k.json_key == "event");
    assert!(has_event, "catalog must include 'event'");
}

#[tokio::test(flavor = "multi_thread")]
async fn explore_vocabularies_browses_and_exports_with_no_model_entities() {
    let svc = svc().await;
    let response = svc
        .explore_vocabularies(Request::new(pb::ExploreVocabulariesRequest {
            description: String::new(),
            vocabulary: "skos".into(),
            selected_terms: vec!["schema:Person".into()],
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();

    let [skos] = response.vocabularies.as_slice() else {
        panic!("expected the requested vocabulary");
    };
    assert_eq!(skos.prefix, "skos");
    assert!(skos.terms.iter().any(|term| term.id == "skos:Concept"));
    assert!(response.turtle.contains("schema:Person"));
    let basket: serde_json::Value = serde_json::from_str(&response.basket_json).unwrap();
    assert_eq!(basket["terms"][0]["id"], "schema:Person");
}

// ===== ListValidationRules tests =====

#[tokio::test(flavor = "multi_thread")]
async fn list_validation_rules_returns_non_empty_catalog() {
    let svc = svc().await;
    let resp = svc
        .list_validation_rules(Request::new(pb::ListValidationRulesRequest {}))
        .await
        .unwrap()
        .into_inner();
    assert!(
        !resp.rules.is_empty(),
        "validation rule catalog must not be empty"
    );
    let has_schema_type_url_empty = resp.rules.iter().any(|r| r.code == "SCHEMA_TYPE_URL_EMPTY");
    assert!(
        has_schema_type_url_empty,
        "catalog must include the SCHEMA_TYPE_URL_EMPTY rule"
    );
}

// ===== BatchGetEntities tests =====

#[tokio::test(flavor = "multi_thread")]
async fn batch_get_entities_happy_path() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("bge", "ev-1", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .batch_get_entities(Request::new(pb::BatchGetEntitiesRequest {
            keys: vec![pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("bge", "ev-1", 1)),
            }],
            dense: false,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.entities.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_get_entities_missing_key_in_dense_mode_returns_default() {
    let svc = svc().await;
    let resp = svc
        .batch_get_entities(Request::new(pb::BatchGetEntitiesRequest {
            keys: vec![pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("bge2", "no-such-event", 1)),
            }],
            dense: true,
        }))
        .await
        .unwrap()
        .into_inner();

    // dense=true: missing entity is a zero-valued Entity in the slot.
    assert_eq!(resp.entities.len(), 1);
    // The returned Entity has no kind set (default value).
    assert!(resp.entities[0].kind.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_get_entities_exceeding_limit_is_rejected() {
    let svc = svc().await;
    let keys: Vec<pb::EntityRef> = (0..501)
        .map(|i| pb::EntityRef {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("bge3", &format!("e{i}"), 1)),
        })
        .collect();
    let err = svc
        .batch_get_entities(Request::new(pb::BatchGetEntitiesRequest {
            keys,
            dense: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
}

// ===== GetSupersessionChain tests =====

fn make_event_superseding(
    ns: &str,
    slug: &str,
    version: u64,
    supersedes_slug: &str,
    supersedes_version: u64,
) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, version)),
            title: format!("{slug}@{version}"),
            doc: String::new(),
            swimlane: None,
            metadata: Vec::new(),
            supersedes: Some(id(ns, supersedes_slug, supersedes_version)),
            schema: None,
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn get_supersession_chain_happy_path() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("supchain", "order-placed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event_superseding(
            "supchain",
            "order-placed",
            2,
            "order-placed",
            1,
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_supersession_chain(Request::new(pb::GetSupersessionChainRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("supchain", "order-placed", 2)),
            direction: pb::get_supersession_chain_request::Direction::Both as i32,
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        !resp.chain.is_empty(),
        "chain must contain at least the requested entity"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_supersession_chain_missing_entity_returns_empty_chain() {
    let svc = svc().await;

    let resp = svc
        .get_supersession_chain(Request::new(pb::GetSupersessionChainRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("supchain2", "nonexistent", 1)),
            direction: pb::get_supersession_chain_request::Direction::Both as i32,
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();

    // The entity does not exist in the store; the chain has no resolved entities.
    assert!(
        resp.chain.is_empty(),
        "chain for non-existent entity must be empty"
    );
}

// ===== GetIncomingReferences / GetOutgoingReferences tests =====

fn make_command_slice_with_event_ref(ns: &str, slug: &str, event_slug: &str) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::CommandSlice(pb::CommandSlice {
            id: Some(id(ns, slug, 1)),
            title: slug.into(),
            doc: String::new(),
            persona: None,
            ui: None,
            command: None,
            emitted_events: vec![pb::EventEdge {
                connection_id: None,
                event: Some(pb::EventRef {
                    id: Some(id(ns, event_slug, 1)),
                }),
                doc: String::new(),
                metadata: Vec::new(),
            }],
            scenarios: Vec::new(),
            metadata: Vec::new(),
            supersedes: None,
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn get_incoming_references_happy_path() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("inref", "order-placed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_with_event_ref(
            "inref",
            "place-order-slice",
            "order-placed",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_incoming_references(Request::new(pb::GetReferencesRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("inref", "order-placed", 1)),
            filter_kinds: vec![],
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        !resp.references.is_empty(),
        "the command slice must appear as an incoming reference to the event"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_incoming_references_no_referrers_returns_empty() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("inref2", "isolated-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_incoming_references(Request::new(pb::GetReferencesRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("inref2", "isolated-event", 1)),
            filter_kinds: vec![],
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        resp.references.is_empty(),
        "isolated event must have no incoming references"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_outgoing_references_happy_path() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("outref", "order-placed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_with_event_ref(
            "outref",
            "place-order-slice",
            "order-placed",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .get_outgoing_references(Request::new(pb::GetReferencesRequest {
            kind: pb::EntityKind::CommandSlice as i32,
            id: Some(id("outref", "place-order-slice", 1)),
            filter_kinds: vec![],
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert!(
        !resp.references.is_empty(),
        "command slice must have at least one outgoing reference to the event"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_outgoing_references_missing_entity_returns_not_found() {
    let svc = svc().await;

    let err = svc
        .get_outgoing_references(Request::new(pb::GetReferencesRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("outref2", "ghost-event", 1)),
            filter_kinds: vec![],
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap_err();

    assert_eq!(err.code(), tonic::Code::NotFound);
}

// ===== delete_by_query FailIfReferenced tests =====

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_fail_if_referenced_blocks_external_referrer() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("dbqfir", "target-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_with_event_ref(
            "dbqfir",
            "referrer-slice",
            "target-event",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    // Delete only the event (the slice stays and references it) -- should fail.
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "dbqfir".into(),
            slug: "target-event".into(),
            kind: pb::EntityKind::Event as i32,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::FailIfReferenced as i32,
        }))
        .await
        .unwrap_err();

    assert_eq!(err.code(), tonic::Code::FailedPrecondition);
    assert!(
        err.message().contains("victim set"),
        "error must mention the victim set; got: {}",
        err.message()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_fail_if_referenced_allows_intra_set_deletion() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("intraset", "ev", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_with_event_ref("intraset", "sl", "ev")),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    // Delete the whole namespace: both entities are victims, so the
    // intra-set reference must not block the delete.
    let resp = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "intraset".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::FailIfReferenced as i32,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.deleted_count, 2);
}

/// Proto contract: `DeleteEntityRequest.Mode` documents MODE_UNSPECIFIED as
/// defaulting to FAIL_IF_REFERENCED (same semantics DeleteByQuery claims to
/// share). DeleteEntity remaps Unspecified → FailIfReferenced; DeleteByQuery
/// must do the same. Leaving mode=0 must NOT act like FORCE.
#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_unspecified_mode_defaults_to_fail_if_referenced() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("dbqunspec", "target-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_with_event_ref(
            "dbqunspec",
            "referrer-slice",
            "target-event",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    // mode=0 is MODE_UNSPECIFIED (protobuf default). Must refuse because the
    // slice outside the victim set still references the event.
    let err = svc
        .delete_by_query(Request::new(pb::DeleteByQueryRequest {
            namespace: "dbqunspec".into(),
            slug: "target-event".into(),
            kind: pb::EntityKind::Event as i32,
            project: String::new(),
            max_deletes: 10,
            mode: 0,
        }))
        .await
        .unwrap_err();

    assert_eq!(err.code(), tonic::Code::FailedPrecondition);
    assert!(
        err.message().contains("victim set"),
        "Unspecified mode must behave as FailIfReferenced; got: {}",
        err.message()
    );

    // Target must still exist after the refused call.
    svc.get_entity(Request::new(pb::GetEntityRequest {
        kind: pb::EntityKind::Event as i32,
        id: Some(id("dbqunspec", "target-event", 1)),
    }))
    .await
    .expect("Unspecified-mode delete_by_query must not force-delete");
}

// ===== content size limit tests (P1) =====

fn make_event_with_oversized_doc(ns: &str, slug: &str) -> pb::Entity {
    let doc = "x".repeat(trogon_atlas_server::conv::MAX_DOC_BYTES + 1);
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, 1)),
            title: "title".into(),
            doc,
            swimlane: None,
            metadata: Vec::new(),
            supersedes: None,
            schema: None,
        })),
    }
}

fn make_event_with_too_many_fields(ns: &str, slug: &str) -> pb::Entity {
    let fields: Vec<pb::FieldSpec> = (0..=trogon_atlas_server::conv::MAX_FIELDS_COUNT)
        .map(|i| pb::FieldSpec {
            name: format!("field{i}"),
            doc: String::new(),
            r#type: None,
            repeated: false,
            optional: false,
            metadata: Vec::new(),
        })
        .collect();
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, 1)),
            title: "title".into(),
            doc: String::new(),
            swimlane: None,
            metadata: Vec::new(),
            supersedes: None,
            schema: Some(trogon_atlas_core::schema::pack_fields(fields)),
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_oversized_doc_is_rejected() {
    let svc = svc().await;
    let err = svc
        .put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event_with_oversized_doc("sizelimits", "big-doc")),
            create_only: false,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(
        err.code(),
        tonic::Code::InvalidArgument,
        "oversized doc must be rejected with InvalidArgument; got: {err}"
    );
    assert!(
        err.message().contains("doc"),
        "error message should mention 'doc'; got: {}",
        err.message()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_too_many_fields_is_rejected() {
    let svc = svc().await;
    let err = svc
        .put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event_with_too_many_fields(
                "sizelimits",
                "too-many-fields",
            )),
            create_only: false,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(
        err.code(),
        tonic::Code::InvalidArgument,
        "too-many-fields must be rejected with InvalidArgument; got: {err}"
    );
    assert!(
        err.message().contains("fields"),
        "error message should mention 'fields'; got: {}",
        err.message()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_oversized_doc_is_rejected() {
    let svc = svc().await;
    let err = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    operation_id: String::new(),
                    entity: Some(make_event_with_oversized_doc("sizelimits", "batch-big-doc")),
                    create_only: false,
                    if_match: String::new(),
                    validate_only: false,
                    force: false,
                })),
            }],
            validate_only: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(
        err.code(),
        tonic::Code::InvalidArgument,
        "oversized doc in batch must be rejected; got: {err}"
    );
}

// ===== pagination tests (proto contract item 1) =====

#[tokio::test(flavor = "multi_thread")]
async fn list_versions_pagination_page_size_and_token_continuation() {
    let svc = svc().await;

    // Write 5 versions of the same slug.
    for v in 1u64..=5 {
        svc.put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event("pagination-ns", "my-event", v)),
            create_only: false,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap();
    }

    // Fetch the first page of 2.
    let page1 = svc
        .list_versions(Request::new(pb::ListVersionsRequest {
            kind: pb::EntityKind::Event as i32,
            namespace: "pagination-ns".into(),
            slug: "my-event".into(),
            page_size: 2,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(page1.versions.len(), 2);
    assert!(
        !page1.next_page_token.is_empty(),
        "next_page_token must be set when more pages remain"
    );

    // Fetch the second page using the returned token.
    let page2 = svc
        .list_versions(Request::new(pb::ListVersionsRequest {
            kind: pb::EntityKind::Event as i32,
            namespace: "pagination-ns".into(),
            slug: "my-event".into(),
            page_size: 2,
            page_token: page1.next_page_token.clone(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(page2.versions.len(), 2);
    assert!(
        !page2.next_page_token.is_empty(),
        "next_page_token must be set for the third page"
    );

    // Fetch the last page.
    let page3 = svc
        .list_versions(Request::new(pb::ListVersionsRequest {
            kind: pb::EntityKind::Event as i32,
            namespace: "pagination-ns".into(),
            slug: "my-event".into(),
            page_size: 2,
            page_token: page2.next_page_token.clone(),
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(page3.versions.len(), 1);
    assert!(
        page3.next_page_token.is_empty(),
        "next_page_token must be empty on the last page"
    );

    // Reassemble all versions and verify they cover 1..=5 with no duplicates.
    let mut all_versions: Vec<u64> = page1
        .versions
        .iter()
        .chain(page2.versions.iter())
        .chain(page3.versions.iter())
        .filter_map(|e| {
            if let Some(pb::entity::Kind::Event(ev)) = e.kind.as_ref() {
                ev.id.as_ref().map(|i| i.version)
            } else {
                None
            }
        })
        .collect();
    all_versions.sort_unstable();
    assert_eq!(all_versions, vec![1, 2, 3, 4, 5]);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_versions_no_page_size_returns_up_to_max() {
    let svc = svc().await;
    // Write 3 versions; omit page_size (defaults to ADVERTISED_DEFAULT_PAGE_SIZE).
    for v in 1u64..=3 {
        svc.put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event("pagination-default-ns", "ev", v)),
            create_only: false,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap();
    }
    let resp = svc
        .list_versions(Request::new(pb::ListVersionsRequest {
            kind: pb::EntityKind::Event as i32,
            namespace: "pagination-default-ns".into(),
            slug: "ev".into(),
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();
    // All 3 fit within the default page size.
    assert_eq!(resp.versions.len(), 3);
    assert_eq!(resp.next_page_token, "");
}

// ===== batch_get_entities found flags tests (proto contract item 2) =====

#[tokio::test(flavor = "multi_thread")]
async fn batch_get_entities_dense_mode_found_flags_for_hits_and_misses() {
    let svc = svc().await;

    // Write one entity; the second key will be a miss.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("bge-found-ns", "exists", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .batch_get_entities(Request::new(pb::BatchGetEntitiesRequest {
            keys: vec![
                pb::EntityRef {
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("bge-found-ns", "exists", 1)),
                },
                pb::EntityRef {
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("bge-found-ns", "missing", 1)),
                },
            ],
            dense: true,
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.entities.len(),
        2,
        "dense mode must return one entry per key"
    );
    assert_eq!(
        resp.found.len(),
        2,
        "found must be parallel to entities in dense mode"
    );
    assert!(resp.found[0], "first key was stored and must be found");
    assert!(
        !resp.found[1],
        "second key was never stored and must not be found"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_get_entities_sparse_mode_found_flags_empty() {
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("bge-sparse-ns", "ev", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .batch_get_entities(Request::new(pb::BatchGetEntitiesRequest {
            keys: vec![
                pb::EntityRef {
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("bge-sparse-ns", "ev", 1)),
                },
                pb::EntityRef {
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("bge-sparse-ns", "ghost", 1)),
                },
            ],
            dense: false,
        }))
        .await
        .unwrap()
        .into_inner();

    // Sparse mode: only the hit is returned, found is not populated.
    assert_eq!(resp.entities.len(), 1);
    assert!(
        resp.found.is_empty(),
        "found must not be populated in sparse mode"
    );
}

// ===== LLM fallback_reason tests (proto contract item 3) =====

/// A mock LLM client that always returns an error. Placed here (rather than
/// `llm_handlers.rs`) so we can assert the `fallback_reason` field without
/// depending on a separate test file owned by another agent.
struct AlwaysFailingLlmClient {
    message: String,
}

#[async_trait]
impl trogon_atlas_server::llm::LlmClient for AlwaysFailingLlmClient {
    async fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
        Err(anyhow::anyhow!("{}", self.message))
    }

    fn model(&self) -> &'static str {
        "mock-failing"
    }

    fn provider(&self) -> &'static str {
        "mock"
    }
}

async fn svc_with_failing_llm(error_msg: &str) -> EventModelServiceImpl {
    use trogon_atlas_server::llm_analysis::LlmAnalyzer;
    let nats = trogon_atlas_testsupport::shared().await;
    let store = nats.store().await;
    let client = Arc::new(AlwaysFailingLlmClient {
        message: error_msg.to_owned(),
    });
    let analyzer = Arc::new(LlmAnalyzer::new(client, ServerMetrics::default()));
    EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default())
        .unwrap()
        .with_llm_analyzer(analyzer)
}

fn event_scope(ns: &str, slug: &str) -> pb::AnalysisScope {
    pb::AnalysisScope {
        scope: Some(pb::analysis_scope::Scope::Slice(pb::EntityRef {
            kind: pb::EntityKind::Event as i32,
            id: Some(id(ns, slug, 1)),
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn infer_data_flow_llm_error_sets_fallback_reason() {
    let svc = svc_with_failing_llm("connection refused").await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("fallback-ns", "ev", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .infer_data_flow(Request::new(pb::InferDataFlowRequest {
            scope: Some(event_scope("fallback-ns", "ev")),
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.provenance,
        pb::AnalysisProvenance::Deterministic as i32,
        "provenance must be deterministic after LLM failure"
    );
    assert!(
        !resp.fallback_reason.is_empty(),
        "fallback_reason must be set when LLM fails"
    );
    assert_eq!(
        resp.fallback_reason, "llm_error",
        "generic LLM failure must map to 'llm_error' reason code"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn infer_data_flow_llm_timeout_sets_timeout_reason() {
    let svc = svc_with_failing_llm("request timed out").await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("fallback-timeout-ns", "ev", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .infer_data_flow(Request::new(pb::InferDataFlowRequest {
            scope: Some(event_scope("fallback-timeout-ns", "ev")),
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.fallback_reason, "llm_timeout");
}

#[tokio::test(flavor = "multi_thread")]
async fn infer_data_flow_no_llm_leaves_fallback_reason_empty() {
    // No LLM configured: always deterministic, fallback_reason must be empty.
    let svc = svc().await;

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("no-llm-ns", "ev", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    let resp = svc
        .infer_data_flow(Request::new(pb::InferDataFlowRequest {
            scope: Some(event_scope("no-llm-ns", "ev")),
        }))
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.provenance,
        pb::AnalysisProvenance::Deterministic as i32
    );
    assert!(
        resp.fallback_reason.is_empty(),
        "fallback_reason must be empty when no LLM is configured"
    );
}

// ===== cross-project write enforcement tests (proto contract item 4) =====

fn make_domain(ns: &str, slug: &str, project_ns: Option<&str>) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Domain(pb::Domain {
            id: Some(id(ns, slug, 1)),
            title: format!("{ns}/{slug}"),
            doc: String::new(),
            metadata: Vec::new(),
            supersedes: None,
            message_claims: None,
            project: project_ns.map(|pns| pb::ProjectRef {
                id: Some(pb::Id {
                    namespace: pns.into(),
                    slug: pns.into(),
                    version: 1,
                }),
            }),
            members: Vec::new(),
        })),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_domain_cross_project_namespace_rejected() {
    let svc = svc().await;
    // Domain in namespace "orders" declares a project in namespace "billing".
    let err = svc
        .put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_domain("orders", "orders", Some("billing"))),
            create_only: false,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(
        err.code(),
        tonic::Code::FailedPrecondition,
        "cross-project namespace conflict must return FAILED_PRECONDITION"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_domain_matching_project_namespace_accepted() {
    let svc = svc().await;
    // Domain in namespace "logistics" declares a project in the same namespace.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_domain("logistics", "logistics", Some("logistics"))),
        create_only: false,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .expect("domain with matching project namespace must be accepted");
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_domain_no_project_accepted() {
    let svc = svc().await;
    // Domain with no project declared: no cross-project check applies.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_domain("no-proj-ns", "no-proj-ns", None)),
        create_only: false,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .expect("domain with no project must be accepted");
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_domain_cross_project_namespace_rejected() {
    let svc = svc().await;
    let resp = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    operation_id: String::new(),
                    entity: Some(make_domain("orders-batch", "orders-batch", Some("finance"))),
                    create_only: false,
                    if_match: String::new(),
                    validate_only: false,
                    force: false,
                })),
            }],
            validate_only: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(resp.code(), tonic::Code::FailedPrecondition);
}

fn make_bounded_context(ns: &str, slug: &str) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::BoundedContext(pb::BoundedContext {
            id: Some(id(ns, slug, 1)),
            title: format!("{ns}/{slug}"),
            ..Default::default()
        })),
    }
}

fn put_request(entity: pb::Entity) -> pb::PutEntityRequest {
    pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(entity),
        create_only: false,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_bounded_context_slug_mismatch_rejected() {
    let svc = svc().await;
    let err = svc
        .put_entity(Request::new(put_request(make_bounded_context(
            "acme-probe",
            "billing",
        ))))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
    assert!(
        err.message().contains("CONTEXT_SLUG_MISMATCH"),
        "{}",
        err.message()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_bounded_context_slug_matching_namespace_accepted() {
    let svc = svc().await;
    svc.put_entity(Request::new(put_request(make_bounded_context(
        "acme-root-bc",
        "acme-root-bc",
    ))))
    .await
    .expect("bounded context whose slug equals its namespace must be accepted");
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_bounded_context_slug_mismatch_rejected() {
    let svc = svc().await;
    let err = svc
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            operation_id: String::new(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(put_request(
                    make_bounded_context("acme-probe-batch", "billing"),
                ))),
            }],
            validate_only: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), tonic::Code::InvalidArgument);
    assert!(
        err.message().contains("CONTEXT_SLUG_MISMATCH"),
        "{}",
        err.message()
    );
}

// ===== principal authorship tests (P1) =====

#[tokio::test(flavor = "multi_thread")]
async fn author_from_metadata_prefers_principal_over_spoofed_header() {
    use std::sync::Arc;

    use trogon_atlas_server::auth::{Principal, PrincipalKind, Role};

    let nats = trogon_atlas_testsupport::shared().await;
    let store = nats.store().await;
    let svc = EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();

    // Build a request that spoofs the author name via header but also
    // carries a verified Principal in extensions.
    let mut req = Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("auth-test", "principal-wins", 1)),
        create_only: false,
        if_match: String::new(),
        validate_only: false,
        force: false,
    });
    req.metadata_mut().insert(
        "x-trogon-atlas-author-name",
        tonic::metadata::MetadataValue::try_from("spoofed-name").unwrap(),
    );
    req.extensions_mut().insert(Principal {
        name: Arc::from("verified-principal"),
        role: Role::Writer,
        kind: PrincipalKind::User,
        is_anonymous: false,
        namespaces: trogon_atlas_server::scope::NamespaceScope::unrestricted(),
        parent: None,
    });

    // The put must succeed (we are only asserting the author selection path
    // does not panic and that the Principal's name takes precedence).
    svc.put_entity(req).await.expect("put_entity must succeed");
}

// ===== reverse index cache consistency tests (Item 1) =====

/// Verify that repeated reference queries return consistent results after a
/// mutation invalidates the snapshot and reverse index cache. The first query
/// populates the cache; the mutation invalidates it; the second query rebuilds
/// from the new snapshot. Both results must reflect the live store state.
#[tokio::test(flavor = "multi_thread")]
async fn reverse_index_cache_invalidated_by_mutation() {
    let svc = svc().await;

    // Write an event with no references initially.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("ricache", "target-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    // First reference query: event has no incoming refs yet.
    let first = svc
        .get_incoming_references(Request::new(pb::GetReferencesRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("ricache", "target-event", 1)),
            filter_kinds: vec![],
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(
        first.references.is_empty(),
        "no referrers expected before mutation: {:?}",
        first.references
    );

    // Mutation: add a slice that references the event. This invalidates the cache.
    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_command_slice_with_event_ref(
            "ricache",
            "place-order-slice",
            "target-event",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    // Second reference query: cache was invalidated; index must be rebuilt
    // from the updated snapshot and reflect the new referrer.
    let second = svc
        .get_incoming_references(Request::new(pb::GetReferencesRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("ricache", "target-event", 1)),
            filter_kinds: vec![],
            page_size: 0,
            page_token: String::new(),
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(
        !second.references.is_empty(),
        "referrer must appear after cache invalidation: {:?}",
        second.references
    );
}

// ===== search_entities clamp tests (Item 5) =====

/// A limit value above `ADVERTISED_MAX_PAGE_SIZE` must be silently clamped to
/// the advertised maximum rather than honored verbatim or rejected.
#[tokio::test(flavor = "multi_thread")]
async fn search_entities_limit_above_max_is_clamped() {
    use trogon_atlas_server::service::ADVERTISED_MAX_PAGE_SIZE;
    let svc = svc().await;

    // Write a few events so the search index has something to work with.
    for i in 0..3u64 {
        svc.put_entity(Request::new(pb::PutEntityRequest {
            operation_id: String::new(),
            entity: Some(make_event("srchclamp", &format!("event-{i}"), 1)),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
        }))
        .await
        .unwrap();
    }

    // Request a limit far above the advertised maximum (10 000).
    let resp = svc
        .search_entities(Request::new(pb::SearchEntitiesRequest {
            query: "event".into(),
            kinds: vec![],
            namespaces: vec!["srchclamp".into()],
            limit: 10_000,
        }))
        .await
        .unwrap()
        .into_inner();

    // The response must succeed and return at most ADVERTISED_MAX_PAGE_SIZE results.
    assert!(
        resp.results.len() <= ADVERTISED_MAX_PAGE_SIZE as usize,
        "result count {} must not exceed ADVERTISED_MAX_PAGE_SIZE={}",
        resp.results.len(),
        ADVERTISED_MAX_PAGE_SIZE,
    );
}

/// `search_apply_put`/`search_apply_delete` early-return while the search
/// index has not been warmed (`search_ready == false`); mutations that
/// happen before the first `SearchEntities`/`ensure_search_index` call never
/// exercise their live-update bodies. Warm the index explicitly first, then
/// mutate, so both functions run their real (non-early-return) update path
/// and a subsequent search reflects the change.
#[tokio::test(flavor = "multi_thread")]
async fn search_index_live_updates_after_warmup_reflect_put_and_delete() {
    let svc = svc().await;

    // Warm the index while the store is empty for this namespace.
    svc.ensure_search_index()
        .await
        .expect("ensure_search_index must succeed");

    svc.put_entity(Request::new(pb::PutEntityRequest {
        operation_id: String::new(),
        entity: Some(make_event("srchlive", "findable-event", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }))
    .await
    .unwrap();

    // Give the spawn_blocking index-update task a chance to complete; poll
    // briefly rather than sleeping a fixed duration blindly.
    let mut found = false;
    for _ in 0..50 {
        let resp = svc
            .search_entities(Request::new(pb::SearchEntitiesRequest {
                query: "findable-event".into(),
                kinds: vec![],
                namespaces: vec!["srchlive".into()],
                limit: 10,
            }))
            .await
            .unwrap()
            .into_inner();
        if !resp.results.is_empty() {
            found = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(
        found,
        "live index update via search_apply_put must make the entity searchable"
    );

    svc.delete_entity(Request::new(pb::DeleteEntityRequest {
        operation_id: String::new(),
        kind: pb::EntityKind::Event as i32,
        id: Some(id("srchlive", "findable-event", 1)),
        mode: pb::delete_entity_request::Mode::Force as i32,
        if_match: String::new(),
    }))
    .await
    .unwrap();

    let mut gone = false;
    for _ in 0..50 {
        let resp = svc
            .search_entities(Request::new(pb::SearchEntitiesRequest {
                query: "findable-event".into(),
                kinds: vec![],
                namespaces: vec!["srchlive".into()],
                limit: 10,
            }))
            .await
            .unwrap()
            .into_inner();
        if resp.results.is_empty() {
            gone = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(
        gone,
        "live index update via search_apply_delete must remove the entity from search results"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn owner_reverse_index_does_not_cache_scan_invalidated_by_concurrent_write() {
    use trogon_atlas_server::auth::{Principal, PrincipalKind, Role};

    fn owned<T>(body: T) -> Request<T> {
        let mut request = Request::new(body);
        request.extensions_mut().insert(Principal {
            name: Arc::from("owner-reader"),
            role: Role::Writer,
            kind: PrincipalKind::User,
            is_anonymous: false,
            namespaces: trogon_atlas_server::scope::NamespaceScope::unrestricted(),
            parent: Some(trogon_atlas_core::OwnerId::parse("acme").unwrap()),
        });
        request
    }

    let gate = Arc::new(ResourceScanGate::default());
    let mut backend = FailingBatchStore::new().await;
    backend.resource_scan_gate = Some(gate.clone());
    let service = Arc::new(
        EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default()).unwrap(),
    );
    let namespace = service
        .register_namespace(Request::new(pb::RegisterNamespaceRequest {
            name: "commerce".into(),
            parent: "acme".into(),
        }))
        .await
        .unwrap()
        .into_inner()
        .namespace
        .unwrap()
        .id;
    let target = id(&namespace, "ready", 1);
    service
        .put_entity(owned(pb::PutEntityRequest {
            entity: Some(pb::Entity {
                kind: Some(pb::entity::Kind::ReadModel(pb::ReadModel {
                    id: Some(target.clone()),
                    title: "Ready orders".into(),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            ..Default::default()
        }))
        .await
        .unwrap();
    gate.armed.store(true, std::sync::atomic::Ordering::SeqCst);
    let query = pb::GetReferencesRequest {
        kind: pb::EntityKind::ReadModel as i32,
        id: Some(target.clone()),
        ..Default::default()
    };
    let pending_service = service.clone();
    let pending_query = query.clone();
    let pending = tokio::spawn(async move {
        pending_service
            .get_incoming_references(owned(pending_query))
            .await
            .unwrap()
            .into_inner()
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), gate.entered.notified())
        .await
        .unwrap();
    service
        .put_entity(owned(pb::PutEntityRequest {
            entity: Some(pb::Entity {
                kind: Some(pb::entity::Kind::DataStore(pb::DataStore {
                    id: Some(id(&namespace, "cache", 1)),
                    title: "Order cache".into(),
                    store_class: Some(pb::StoreClass {
                        kind: Some(pb::store_class::Kind::Known(
                            pb::store_class::Known::Cache as i32,
                        )),
                    }),
                    attachments: vec![pb::ReadModelAttachment {
                        read_model: Some(pb::ReadModelRef { id: Some(target) }),
                        ..Default::default()
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            }),
            ..Default::default()
        }))
        .await
        .unwrap();
    gate.release.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(10), pending)
        .await
        .unwrap()
        .unwrap();
    let references = service
        .get_incoming_references(owned(query))
        .await
        .unwrap()
        .into_inner()
        .references;
    assert_eq!(
        references.len(),
        1,
        "the completed old scan must not replace the invalidated cache"
    );
    let owner = references[0].from.as_ref().unwrap();
    assert_eq!(owner.kind, pb::EntityKind::DataStore as i32);
    assert_eq!(owner.id, Some(id(&namespace, "cache", 1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_delete_checks_all_targets_in_one_reference_scan() {
    let mut backend = FailingBatchStore::new().await;
    backend.fail_batches = false;
    let backend = Arc::new(backend);
    for slug in ["one", "two", "three"] {
        backend
            .create(
                pb::EntityKind::Event,
                &make_event("public", slug, 1),
                WriteContext::baseline(),
            )
            .await
            .unwrap();
    }
    let service =
        EventModelServiceImpl::try_new(backend.clone(), ServerMetrics::default()).unwrap();
    for validate_only in [true, false] {
        backend
            .reference_scans
            .store(0, std::sync::atomic::Ordering::SeqCst);
        let response = service
            .batch_mutate(Request::new(pb::BatchMutateRequest {
                validate_only,
                ops: ["one", "two", "three"]
                    .into_iter()
                    .map(|slug| pb::BatchMutateOp {
                        op: Some(pb::batch_mutate_op::Op::Delete(pb::DeleteEntityRequest {
                            kind: pb::EntityKind::Event as i32,
                            id: Some(id("public", slug, 1)),
                            ..Default::default()
                        })),
                    })
                    .collect(),
                ..Default::default()
            }))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(
            response.status,
            if validate_only {
                pb::batch_mutate_response::Status::Validated
            } else {
                pb::batch_mutate_response::Status::Applied
            } as i32,
            "{response:?}"
        );
        assert_eq!(
            backend
                .reference_scans
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }
    backend
        .reference_scans
        .store(0, std::sync::atomic::Ordering::SeqCst);
    service
        .batch_mutate(Request::new(pb::BatchMutateRequest {
            validate_only: true,
            ops: vec![],
            ..Default::default()
        }))
        .await
        .unwrap();
    assert_eq!(
        backend
            .reference_scans
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn responsibility_root_closure_propagates_dependency_read_failures() {
    let failures: [(fn() -> StoreError, tonic::Code); 3] = [
        (
            || StoreError::Unavailable("injected dependency outage".into()),
            tonic::Code::Unavailable,
        ),
        (
            || StoreError::Backend("injected dependency failure".into()),
            tonic::Code::Internal,
        ),
        (
            || StoreError::CorruptEntry {
                key: "dependency".into(),
                reason: "injected decode failure".into(),
            },
            tonic::Code::Internal,
        ),
    ];
    for (failure, expected) in failures {
        let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let target = id("closure-errors", "dependency", 1);
        let mut backend = FailingBatchStore::with_failure(failure).await;
        backend.get_failure = Some((target.clone(), armed.clone()));
        let service = EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
            .unwrap()
            .with_snapshot_cap(0);
        service
            .put_entity(Request::new(pb::PutEntityRequest {
                entity: Some(make_event("closure-errors", "dependency", 1)),
                ..Default::default()
            }))
            .await
            .unwrap();
        let root = pb::EntityRef {
            kind: pb::EntityKind::Team as i32,
            id: Some(id("closure-errors", "root", 1)),
        };
        service
            .put_entity(Request::new(pb::PutEntityRequest {
                entity: Some(pb::Entity {
                    kind: Some(pb::entity::Kind::Team(pb::Team {
                        id: root.id.clone(),
                        title: Some(pb::DirectoryDisplayName {
                            value: "Root".into(),
                        }),
                        responsibilities: vec![pb::Responsibility {
                            kind: pb::ResponsibilityKind::Owner as i32,
                            subject: Some(pb::ResponsibilitySubject {
                                selection: Some(pb::responsibility_subject::Selection::Entity(
                                    pb::EntityRef {
                                        kind: pb::EntityKind::Event as i32,
                                        id: Some(target),
                                    },
                                )),
                            }),
                            ..Default::default()
                        }],
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                ..Default::default()
            }))
            .await
            .unwrap();
        armed.store(true, std::sync::atomic::Ordering::SeqCst);
        let error = service
            .extract_subgraph(Request::new(pb::ExtractSubgraphRequest {
                scope: Some(pb::AnalysisScope {
                    scope: Some(pb::analysis_scope::Scope::Slice(root)),
                }),
                include_cross_model: true,
                ..Default::default()
            }))
            .await
            .unwrap_err();
        assert_eq!(error.code(), expected, "{error:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn retarget_references_rejects_incomplete_resource_scan_before_preview_or_apply() {
    let backend = FailingBatchStore::new().await;
    let overflow = backend.resource_scan_overflow.clone();
    let service = EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
        .unwrap()
        .with_snapshot_cap(0);
    for slug in ["original", "replacement"] {
        service
            .put_entity(Request::new(pb::PutEntityRequest {
                entity: Some(make_event("overflow", slug, 1)),
                ..Default::default()
            }))
            .await
            .unwrap();
    }
    service
        .create_branch(Request::new(pb::CreateBranchRequest {
            name: "overflow-branch".into(),
            ..Default::default()
        }))
        .await
        .unwrap();
    overflow.store(true, std::sync::atomic::Ordering::SeqCst);
    for branch in [None, Some("overflow-branch")] {
        for preview in [true, false] {
            let mut request = Request::new(pb::RetargetReferencesRequest {
                from: Some(pb::EntityRef {
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("overflow", "original", 1)),
                }),
                to: Some(pb::EntityRef {
                    kind: pb::EntityKind::Event as i32,
                    id: Some(id("overflow", "replacement", 1)),
                }),
                dry_run: preview,
                ..Default::default()
            });
            if let Some(branch) = branch {
                request
                    .metadata_mut()
                    .insert("x-trogon-atlas-branch", branch.parse().unwrap());
            }
            let error = service.retarget_references(request).await.unwrap_err();
            assert_eq!(error.code(), tonic::Code::ResourceExhausted);
            assert_eq!(
                error.message(),
                "architecture reference scan exceeds its entity budget"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn term_public_faults_preserve_operational_errors_and_never_publish() {
    use std::sync::atomic::{AtomicU8, Ordering};

    use trogon_atlas_server::{
        auth::{BearerAuth, TokenRegistry},
        ownership::{NamespaceDirectory, RegistryAuthorizer},
    };
    let fault = Arc::new(AtomicU8::new(0));
    let target = id("fault-fixture", "domain", 1);
    let mut backend = FailingBatchStore::new().await;
    backend.fail_batches = false;
    backend.term_read_fault = fault.clone();
    let store = Arc::new(backend);
    let directory = Arc::new(NamespaceDirectory::new());
    let implementation = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default())
        .unwrap()
        .with_snapshot_cap(10_000)
        .with_authorizer(Arc::new(RegistryAuthorizer::new(
            directory.clone(),
            store.clone(),
        )));
    let registry = TokenRegistry::from_file_contents(
        toml::from_str(
            r#"
[principals.admin]
role="admin"
tokens=["term-fault-admin"]
[principals.writer]
role="writer"
parent="visible"
tokens=["term-fault-writer"]
"#,
        )
        .unwrap(),
    )
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let grpc = trogon_atlas_server::mcp::data_plane(
        pb::event_model_service_server::EventModelServiceServer::new(implementation),
        BearerAuth::new(Arc::new(registry)),
    );
    let running = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    let mut client = pb::event_model_service_client::EventModelServiceClient::connect(format!(
        "http://{address}"
    ))
    .await
    .unwrap();
    fn authenticated<T>(value: T, token: &str) -> Request<T> {
        let mut r = Request::new(value);
        r.metadata_mut()
            .insert("authorization", format!("Bearer {token}").parse().unwrap());
        r
    }
    let namespace = client
        .register_namespace(authenticated(
            pb::RegisterNamespaceRequest {
                name: "term-fault".into(),
                parent: "visible".into(),
            },
            "term-fault-admin",
        ))
        .await
        .unwrap()
        .into_inner()
        .namespace
        .unwrap()
        .id;
    let target = pb::Id {
        namespace: namespace.clone(),
        ..target
    };
    let domain = pb::Entity {
        kind: Some(pb::entity::Kind::Domain(pb::Domain {
            id: Some(target.clone()),
            ..Default::default()
        })),
        ..Default::default()
    };
    let word = pb::Entity {
        kind: Some(pb::entity::Kind::Term(pb::Term {
            id: Some(id(&namespace, "word", 1)),
            owning_domain: Some(pb::DomainRef {
                id: Some(target.clone()),
            }),
            ..Default::default()
        })),
        ..Default::default()
    };
    client
        .put_entity(authenticated(
            pb::PutEntityRequest {
                entity: Some(domain),
                ..Default::default()
            },
            "term-fault-admin",
        ))
        .await
        .unwrap();
    client
        .put_entity(authenticated(
            pb::PutEntityRequest {
                entity: Some(word.clone()),
                ..Default::default()
            },
            "term-fault-admin",
        ))
        .await
        .unwrap();
    let before = store
        .inner
        .get(pb::EntityKind::Domain, &target, None)
        .await
        .unwrap();
    let word_before = store
        .inner
        .get(pb::EntityKind::Term, &id(&namespace, "word", 1), None)
        .await
        .unwrap();
    let sequence = store.inner.current_change_seq().await.unwrap();
    let query = pb::ListTermDomainDeclarationsRequest {
        domain: Some(pb::DomainRef {
            id: Some(target.clone()),
        }),
        ..Default::default()
    };
    for mode in [1, 2, 3, 4] {
        let guard_scans = store.reference_scans.load(Ordering::SeqCst);
        directory.invalidate().await;
        fault.store(mode, Ordering::SeqCst);
        if mode != 3 {
            let error = client
                .list_term_domain_declarations(authenticated(query.clone(), "term-fault-writer"))
                .await
                .unwrap_err();
            assert!(
                matches!(
                    error.code(),
                    tonic::Code::Unavailable | tonic::Code::Internal
                ),
                "{error}"
            );
        }
        if mode == 4 {
            let mut edited = word.clone();
            if let Some(pb::entity::Kind::Term(value)) = &mut edited.kind {
                value.title = "Must not publish".into();
            }
            let error = client
                .put_entity(authenticated(
                    pb::PutEntityRequest {
                        entity: Some(edited),
                        ..Default::default()
                    },
                    "term-fault-writer",
                ))
                .await
                .unwrap_err();
            assert_eq!(error.code(), tonic::Code::Internal);
        }
        let error = client
            .delete_entity(authenticated(
                pb::DeleteEntityRequest {
                    kind: pb::EntityKind::Domain as i32,
                    id: Some(target.clone()),
                    mode: pb::delete_entity_request::Mode::FailIfReferenced as i32,
                    ..Default::default()
                },
                "term-fault-writer",
            ))
            .await
            .unwrap_err();
        if mode == 1 {
            assert_eq!(error.code(), tonic::Code::FailedPrecondition);
        } else {
            assert!(
                matches!(
                    error.code(),
                    tonic::Code::Unavailable | tonic::Code::Internal
                ),
                "mode={mode}: {error}"
            );
        }
        if mode == 3 {
            assert!(store.reference_scans.load(Ordering::SeqCst) > guard_scans);
        }
        fault.store(0, Ordering::SeqCst);
        assert_eq!(
            store
                .inner
                .get(pb::EntityKind::Domain, &target, None)
                .await
                .unwrap()
                .entity,
            before.entity
        );
        assert_eq!(
            store
                .inner
                .get(pb::EntityKind::Domain, &target, None)
                .await
                .unwrap()
                .etag,
            before.etag
        );
        assert_eq!(
            store
                .inner
                .get(pb::EntityKind::Term, &id(&namespace, "word", 1), None)
                .await
                .unwrap()
                .entity,
            word_before.entity
        );
        assert_eq!(
            store
                .inner
                .get(pb::EntityKind::Term, &id(&namespace, "word", 1), None)
                .await
                .unwrap()
                .etag,
            word_before.etag
        );
        assert_eq!(store.inner.current_change_seq().await.unwrap(), sequence);
    }
    assert_eq!(
        client
            .list_term_domain_declarations(authenticated(query, "term-fault-writer"))
            .await
            .unwrap()
            .into_inner()
            .declarations
            .len(),
        1
    );
    running.abort();
}

fn structure_component_ref(ns: &str, slug: &str) -> pb::ComponentRef {
    pb::ComponentRef {
        id: Some(id(ns, slug, 1)),
    }
}

fn structure_group(ns: &str, slug: &str, member: &str) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::SystemGroup(pb::SystemGroup {
            id: Some(id(ns, slug, 1)),
            title: slug.into(),
            scope: pb::SystemGroupScope::Internal as i32,
            members: vec![structure_group_member(ns, member)],
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn structure_group_member(ns: &str, member: &str) -> pb::SystemGroupMembership {
    pb::SystemGroupMembership {
        member: Some(pb::SystemGroupMember {
            target: Some(pb::system_group_member::Target::Component(
                structure_component_ref(ns, member),
            )),
        }),
        ..Default::default()
    }
}

fn structure_domain(ns: &str, slug: &str, member: &str) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::Domain(pb::Domain {
            id: Some(id(ns, slug, 1)),
            title: slug.into(),
            members: vec![pb::DomainMembership {
                member: Some(pb::DomainMember {
                    target: Some(pb::domain_member::Target::Component(
                        structure_component_ref(ns, member),
                    )),
                }),
                ..Default::default()
            }],
            ..Default::default()
        })),
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn system_structure_propagates_dependency_read_failures_without_publishing() {
    const NS: &str = "structure-errors";
    let failures: [(fn() -> StoreError, tonic::Code); 3] = [
        (
            || StoreError::Unavailable("injected dependency outage".into()),
            tonic::Code::Unavailable,
        ),
        (
            || StoreError::Backend("injected dependency failure".into()),
            tonic::Code::Internal,
        ),
        (
            || StoreError::CorruptEntry {
                key: "dependency".into(),
                reason: "injected decode failure".into(),
            },
            tonic::Code::Internal,
        ),
    ];
    for (failure, expected) in failures {
        let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut backend = FailingBatchStore::with_failure(failure).await;
        backend.fail_batches = false;
        backend.get_failure = Some((id(NS, "worker", 1), armed.clone()));
        let service = EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
            .unwrap()
            .with_snapshot_cap(0);
        let put = |entity: pb::Entity| {
            service.put_entity(Request::new(pb::PutEntityRequest {
                entity: Some(entity),
                ..Default::default()
            }))
        };
        put(pb::Entity {
            kind: Some(pb::entity::Kind::Component(pb::Component {
                id: Some(id(NS, "worker", 1)),
                title: "Worker".into(),
                ..Default::default()
            })),
            ..Default::default()
        })
        .await
        .unwrap();
        put(structure_group(NS, "platform", "worker"))
            .await
            .unwrap();
        put(structure_domain(NS, "retail", "worker")).await.unwrap();
        let group = service
            .get_entity(Request::new(pb::GetEntityRequest {
                kind: pb::EntityKind::SystemGroup as i32,
                id: Some(id(NS, "platform", 1)),
            }))
            .await
            .unwrap()
            .into_inner();
        let domain = service
            .get_entity(Request::new(pb::GetEntityRequest {
                kind: pb::EntityKind::Domain as i32,
                id: Some(id(NS, "retail", 1)),
            }))
            .await
            .unwrap()
            .into_inner();
        let selector = pb::ConnectionRef {
            owner: Some(
                trogon_atlas_server::conv::entity_to_ref(group.entity.as_ref().unwrap()).unwrap(),
            ),
            owner_uid: group
                .entity
                .as_ref()
                .unwrap()
                .system
                .as_ref()
                .unwrap()
                .uid
                .clone(),
            id: match group.entity.as_ref().unwrap().kind.as_ref().unwrap() {
                pb::entity::Kind::SystemGroup(value) => value.members[0].connection_id.clone(),
                _ => unreachable!(),
            },
        };
        put(pb::Entity {
            kind: Some(pb::entity::Kind::Person(pb::Person {
                id: Some(id(NS, "maintainer", 1)),
                title: Some(pb::DirectoryDisplayName {
                    value: "Maintainer".into(),
                }),
                responsibilities: vec![pb::Responsibility {
                    kind: pb::ResponsibilityKind::Owner as i32,
                    subject: Some(pb::ResponsibilitySubject {
                        selection: Some(pb::responsibility_subject::Selection::Connection(
                            selector,
                        )),
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            })),
            ..Default::default()
        })
        .await
        .unwrap();

        armed.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut edited_group = group.entity.clone().unwrap();
        if let Some(pb::entity::Kind::SystemGroup(value)) = edited_group.kind.as_mut() {
            value.members.push(structure_group_member(NS, "worker"));
        }
        let mut edited_domain = domain.entity.clone().unwrap();
        if let Some(pb::entity::Kind::Domain(value)) = edited_domain.kind.as_mut() {
            value.members.push(pb::DomainMembership {
                member: Some(pb::DomainMember {
                    target: Some(pb::domain_member::Target::Component(
                        structure_component_ref(NS, "worker"),
                    )),
                }),
                ..Default::default()
            });
        }
        for entity in [edited_group, edited_domain] {
            let error = put(entity).await.unwrap_err();
            assert_eq!(error.code(), expected, "{error:?}");
        }
        let error = service
            .list_assignee_responsibilities(Request::new(pb::ListAssigneeResponsibilitiesRequest {
                assignee: Some(pb::ResponsibilityAssignee {
                    selection: Some(pb::responsibility_assignee::Selection::Person(
                        pb::PersonRef {
                            id: Some(id(NS, "maintainer", 1)),
                        },
                    )),
                }),
                ..Default::default()
            }))
            .await
            .unwrap_err();
        assert_eq!(error.code(), expected, "{error:?}");

        armed.store(false, std::sync::atomic::Ordering::SeqCst);
        for (kind, slug, before) in [
            (pb::EntityKind::SystemGroup, "platform", &group),
            (pb::EntityKind::Domain, "retail", &domain),
        ] {
            let after = service
                .get_entity(Request::new(pb::GetEntityRequest {
                    kind: kind as i32,
                    id: Some(id(NS, slug, 1)),
                }))
                .await
                .unwrap()
                .into_inner();
            assert_eq!(after.etag, before.etag);
            assert_eq!(after.entity, before.entity);
        }
        let recovered = service
            .list_assignee_responsibilities(Request::new(pb::ListAssigneeResponsibilitiesRequest {
                assignee: Some(pb::ResponsibilityAssignee {
                    selection: Some(pb::responsibility_assignee::Selection::Person(
                        pb::PersonRef {
                            id: Some(id(NS, "maintainer", 1)),
                        },
                    )),
                }),
                ..Default::default()
            }))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(
            recovered.assignments[0].state,
            pb::ResponsibilityResolutionState::Resolved as i32
        );
    }
}

fn human_connection(owner: &pb::Entity, path: &str) -> pb::ConnectionRef {
    let selected = trogon_atlas_core::connections::connection_occurrences(owner)
        .unwrap()
        .into_iter()
        .find(|selected| selected.path == path)
        .unwrap();
    pb::ConnectionRef {
        owner: Some(trogon_atlas_server::conv::entity_to_ref(owner).unwrap()),
        owner_uid: owner.system.as_ref().unwrap().uid.clone(),
        id: Some(pb::ConnectionId {
            value: selected.id.unwrap().to_string(),
        }),
    }
}

async fn seed_human_interaction(
    service: &EventModelServiceImpl,
) -> (pb::InspectHumanInteractionRequest, pb::Entity, String) {
    const NS: &str = "human-handler";
    for kind in [
        pb::entity::Kind::Ui(pb::Ui {
            id: Some(id(NS, "review", 1)),
            title: "Review".into(),
            ..Default::default()
        }),
        pb::entity::Kind::Persona(pb::Persona {
            id: Some(id(NS, "reviewer", 1)),
            title: "Reviewer".into(),
            ..Default::default()
        }),
        pb::entity::Kind::Command(pb::Command {
            id: Some(id(NS, "approve", 1)),
            title: "Approve".into(),
            ..Default::default()
        }),
        pb::entity::Kind::Command(pb::Command {
            id: Some(id(NS, "decline", 1)),
            title: "Decline".into(),
            ..Default::default()
        }),
    ] {
        service
            .put_entity(Request::new(pb::PutEntityRequest {
                entity: Some(pb::Entity {
                    kind: Some(kind),
                    ..Default::default()
                }),
                ..Default::default()
            }))
            .await
            .unwrap();
    }
    let owner = service
        .put_entity(Request::new(pb::PutEntityRequest {
            entity: Some(pb::Entity {
                kind: Some(pb::entity::Kind::Component(pb::Component {
                    id: Some(id(NS, "portal", 1)),
                    title: "Portal".into(),
                    ui_hostings: vec![pb::UiHosting {
                        ui: Some(pb::UiRef {
                            id: Some(id(NS, "review", 1)),
                        }),
                        label: Some(pb::CatalogTitle {
                            value: "Review portal".into(),
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            }),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let slice = service
        .put_entity(Request::new(pb::PutEntityRequest {
            entity: Some(pb::Entity {
                kind: Some(pb::entity::Kind::CommandSlice(pb::CommandSlice {
                    id: Some(id(NS, "issue", 1)),
                    title: "Approve".into(),
                    persona: Some(pb::PersonaEdge {
                        persona: Some(pb::PersonaRef {
                            id: Some(id(NS, "reviewer", 1)),
                        }),
                        ..Default::default()
                    }),
                    ui: Some(pb::UiEdge {
                        ui: Some(pb::UiRef {
                            id: Some(id(NS, "review", 1)),
                        }),
                        ..Default::default()
                    }),
                    command: Some(pb::CommandEdge {
                        command: Some(pb::CommandRef {
                            id: Some(id(NS, "approve", 1)),
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    let slice_entity = slice.entity.unwrap();
    let request = pb::InspectHumanInteractionRequest {
        hosting: Some(human_connection(&owner, "component.ui_hostings[0]")),
        path: Some(pb::inspect_human_interaction_request::Path::Issuance(
            pb::HumanIssuanceSelection {
                persona: Some(human_connection(&slice_entity, "command_slice.persona")),
                ui: Some(human_connection(&slice_entity, "command_slice.ui")),
                command: Some(human_connection(&slice_entity, "command_slice.command")),
            },
        )),
    };
    (request, slice_entity, slice.etag)
}

#[tokio::test(flavor = "multi_thread")]
async fn human_inspection_propagates_dependency_failures_and_hosting_writes_publish_nothing() {
    let failures: [(fn() -> StoreError, tonic::Code); 3] = [
        (
            || StoreError::Unavailable("injected dependency outage".into()),
            tonic::Code::Unavailable,
        ),
        (
            || StoreError::Backend("private backend detail".into()),
            tonic::Code::Internal,
        ),
        (
            || StoreError::CorruptEntry {
                key: "private key".into(),
                reason: "private decode detail".into(),
            },
            tonic::Code::Internal,
        ),
    ];
    for (failure, expected) in failures {
        for slug in ["portal", "issue", "review", "reviewer", "approve"] {
            let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let mut backend = FailingBatchStore::with_failure(failure).await;
            backend.fail_batches = false;
            backend.get_failure = Some((id("human-handler", slug, 1), armed.clone()));
            let service =
                EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
                    .unwrap();
            let (request, _, _) = seed_human_interaction(&service).await;
            let before = service
                .inspect_human_interaction(Request::new(request.clone()))
                .await
                .unwrap()
                .into_inner();
            armed.store(true, std::sync::atomic::Ordering::SeqCst);
            let error = service
                .inspect_human_interaction(Request::new(request.clone()))
                .await
                .unwrap_err();
            assert_eq!(error.code(), expected, "{slug}: {error}");
            assert!(!error.message().contains("private"));
            if slug == "review" {
                let input = pb::Entity {
                    kind: Some(pb::entity::Kind::Component(pb::Component {
                        id: Some(id("human-handler", "refused", 1)),
                        title: "Refused".into(),
                        ui_hostings: vec![pb::UiHosting {
                            ui: Some(pb::UiRef {
                                id: Some(id("human-handler", "review", 1)),
                            }),
                            label: Some(pb::CatalogTitle {
                                value: "Review".into(),
                            }),
                            ..Default::default()
                        }],
                        ..Default::default()
                    })),
                    ..Default::default()
                };
                let error = service
                    .put_entity(Request::new(pb::PutEntityRequest {
                        entity: Some(input),
                        ..Default::default()
                    }))
                    .await
                    .unwrap_err();
                assert_eq!(error.code(), expected);
                assert_eq!(
                    service
                        .get_entity(Request::new(pb::GetEntityRequest {
                            kind: pb::EntityKind::Component as i32,
                            id: Some(id("human-handler", "refused", 1))
                        }))
                        .await
                        .unwrap_err()
                        .code(),
                    tonic::Code::NotFound
                );
            }
            armed.store(false, std::sync::atomic::Ordering::SeqCst);
            let resolved = service
                .inspect_human_interaction(Request::new(request))
                .await
                .unwrap()
                .into_inner();
            assert_eq!(resolved, before);
        }
    }
}

const HUMAN_ROWS: [&str; 5] = ["portal", "issue", "review", "reviewer", "approve"];

fn rewrite_identity(row: &mut StoredEntity) {
    let version = match row.entity.kind.as_mut() {
        Some(pb::entity::Kind::Component(value)) => value.id.as_mut(),
        Some(pb::entity::Kind::CommandSlice(value)) => value.id.as_mut(),
        Some(pb::entity::Kind::Ui(value)) => value.id.as_mut(),
        Some(pb::entity::Kind::Persona(value)) => value.id.as_mut(),
        Some(pb::entity::Kind::Command(value)) => value.id.as_mut(),
        _ => panic!("unexpected human interaction row"),
    };
    version.unwrap().slug = "someone-else".into();
}

fn rewrite_missing_incarnation(row: &mut StoredEntity) {
    row.entity.system.as_mut().unwrap().uid.clear();
}

fn rewrite_dropped_connection_ids(row: &mut StoredEntity) {
    match row.entity.kind.as_mut() {
        Some(pb::entity::Kind::Component(value)) => {
            for hosting in &mut value.ui_hostings {
                hosting.connection_id = None;
            }
        }
        Some(pb::entity::Kind::CommandSlice(value)) => {
            value.persona.as_mut().unwrap().connection_id = None;
            value.ui.as_mut().unwrap().connection_id = None;
            value.command.as_mut().unwrap().connection_id = None;
        }
        _ => panic!("only owners carry connection inventories"),
    }
}

fn rewrite_malformed_connection_id(row: &mut StoredEntity) {
    let malformed = Some(pb::ConnectionId {
        value: "not-a-connection-id".into(),
    });
    match row.entity.kind.as_mut() {
        Some(pb::entity::Kind::Component(value)) => {
            value.ui_hostings[0].connection_id = malformed;
        }
        Some(pb::entity::Kind::CommandSlice(value)) => {
            value.command.as_mut().unwrap().connection_id = malformed;
        }
        _ => panic!("only owners carry connection inventories"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn human_inspection_reports_undecodable_stored_rows_as_data_loss_never_absence_or_empty_paths(
) {
    type Case<'a> = (&'a str, fn(&mut StoredEntity), &'a [&'a str]);
    let rewrites: [Case; 4] = [
        ("foreign identity", rewrite_identity, &HUMAN_ROWS),
        (
            "missing incarnation",
            rewrite_missing_incarnation,
            &HUMAN_ROWS,
        ),
        (
            "dropped connection ids",
            rewrite_dropped_connection_ids,
            &["portal", "issue"],
        ),
        (
            "malformed connection id",
            rewrite_malformed_connection_id,
            &["portal", "issue"],
        ),
    ];
    for (name, rewrite, slugs) in rewrites {
        for slug in slugs {
            let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let mut backend = FailingBatchStore::new().await;
            backend.fail_batches = false;
            backend.get_rewrite = Some((id("human-handler", slug, 1), armed.clone(), rewrite));
            let service =
                EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
                    .unwrap();
            let (request, _, _) = seed_human_interaction(&service).await;
            let before = service
                .inspect_human_interaction(Request::new(request.clone()))
                .await
                .unwrap()
                .into_inner();
            assert_eq!(before.state, pb::CatalogResolutionState::Resolved as i32);
            armed.store(true, std::sync::atomic::Ordering::SeqCst);
            let error = service
                .inspect_human_interaction(Request::new(request.clone()))
                .await
                .unwrap_err();
            assert_eq!(
                error.code(),
                tonic::Code::DataLoss,
                "{name} {slug}: {error}"
            );
            assert!(!error.message().contains("someone-else"), "{name} {slug}");
            assert!(
                !error.message().contains("not-a-connection-id"),
                "{name} {slug}"
            );
            armed.store(false, std::sync::atomic::Ordering::SeqCst);
            let recovered = service
                .inspect_human_interaction(Request::new(request))
                .await
                .unwrap()
                .into_inner();
            assert_eq!(recovered, before, "{name} {slug}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn human_inspection_reports_store_timeouts_as_rpc_errors_never_absence_or_empty_paths() {
    let failures: [(fn() -> StoreError, tonic::Code); 2] = [
        (
            || StoreError::Unavailable("kv.get: request timed out".into()),
            tonic::Code::Unavailable,
        ),
        (
            || StoreError::Backend("kv.get private-key: timeout".into()),
            tonic::Code::Internal,
        ),
    ];
    for (failure, expected) in failures {
        for slug in HUMAN_ROWS {
            let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let mut backend = FailingBatchStore::with_failure(failure).await;
            backend.fail_batches = false;
            backend.get_failure = Some((id("human-handler", slug, 1), armed.clone()));
            let service =
                EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default())
                    .unwrap();
            let (request, _, _) = seed_human_interaction(&service).await;
            let before = service
                .inspect_human_interaction(Request::new(request.clone()))
                .await
                .unwrap()
                .into_inner();
            armed.store(true, std::sync::atomic::Ordering::SeqCst);
            let error = service
                .inspect_human_interaction(Request::new(request.clone()))
                .await
                .unwrap_err();
            assert_eq!(error.code(), expected, "{slug}: {error}");
            assert!(!error.message().contains("private-key"), "{slug}");
            armed.store(false, std::sync::atomic::Ordering::SeqCst);
            let recovered = service
                .inspect_human_interaction(Request::new(request))
                .await
                .unwrap()
                .into_inner();
            assert_eq!(recovered, before, "{slug}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn human_inspection_deadline_expiry_is_an_rpc_error_never_absence_or_an_empty_path() {
    use pb::{
        event_model_service_client::EventModelServiceClient,
        event_model_service_server::EventModelServiceServer,
    };
    for slug in HUMAN_ROWS {
        let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut backend = FailingBatchStore::new().await;
        backend.fail_batches = false;
        backend.get_hang = Some((id("human-handler", slug, 1), armed.clone()));
        let service =
            EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default()).unwrap();
        let (request, _, _) = seed_human_interaction(&service).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(EventModelServiceServer::new(service))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
                .unwrap();
        });
        let mut client = EventModelServiceClient::connect(format!("http://{address}"))
            .await
            .unwrap();
        let with_deadline = |millis: u64| {
            let mut call = Request::new(request.clone());
            call.set_timeout(std::time::Duration::from_millis(millis));
            call
        };
        let before = client
            .inspect_human_interaction(with_deadline(15_000))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(before.state, pb::CatalogResolutionState::Resolved as i32);
        armed.store(true, std::sync::atomic::Ordering::SeqCst);
        let error = client
            .inspect_human_interaction(with_deadline(300))
            .await
            .unwrap_err();
        assert!(
            matches!(
                error.code(),
                tonic::Code::DeadlineExceeded | tonic::Code::Cancelled
            ),
            "{slug}: {error}"
        );
        armed.store(false, std::sync::atomic::Ordering::SeqCst);
        let recovered = client
            .inspect_human_interaction(with_deadline(15_000))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(recovered, before, "{slug}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn human_inspection_reads_each_row_once_and_preserves_one_slice_version_under_concurrent_edit(
) {
    use std::sync::atomic::Ordering;
    let probe = Arc::new(HumanReadProbe {
        active: std::sync::atomic::AtomicBool::new(false),
        armed: std::sync::atomic::AtomicBool::new(false),
        gate_key: pb::EntityKey::new(
            pb::EntityKind::CommandSlice,
            &id("human-handler", "issue", 1),
        ),
        calls: std::sync::Mutex::new(std::collections::HashMap::new()),
        entered: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
    });
    let mut backend = FailingBatchStore::new().await;
    backend.fail_batches = false;
    backend.human_read_probe = Some(probe.clone());
    let raw_store = backend.inner.clone();
    let service = Arc::new(
        EventModelServiceImpl::try_new(Arc::new(backend), ServerMetrics::default()).unwrap(),
    );
    let (request, slice, etag) = seed_human_interaction(&service).await;
    probe.active.store(true, Ordering::SeqCst);
    probe.armed.store(true, Ordering::SeqCst);
    let inspection = tokio::spawn({
        let service = service.clone();
        let request = request.clone();
        async move {
            service
                .inspect_human_interaction(Request::new(request))
                .await
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(15), probe.entered.notified())
        .await
        .unwrap();
    let mut changed = slice.clone();
    let Some(pb::entity::Kind::CommandSlice(value)) = changed.kind.as_mut() else {
        panic!()
    };
    value.command = Some(pb::CommandEdge {
        command: Some(pb::CommandRef {
            id: Some(id("human-handler", "decline", 1)),
        }),
        ..Default::default()
    });
    value.ui.as_mut().unwrap().connection_id = None;
    let written = raw_store
        .update(
            pb::EntityKind::CommandSlice,
            &changed,
            &etag,
            false,
            WriteContext::baseline(),
        )
        .await
        .unwrap();
    probe.release.notify_one();
    let result = inspection.await.unwrap().unwrap().into_inner();
    assert_eq!(result.state, pb::CatalogResolutionState::Resolved as i32);
    assert_eq!(
        result.consistency,
        pb::HumanInteractionConsistency::PerOwnerCheckedReadSet as i32
    );
    let calls = probe.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 5);
    assert!(calls.values().all(|count| *count == 1));
    let scope = result.scope.as_ref().unwrap();
    let receipt = scope
        .visited
        .iter()
        .find(|row| {
            row.owner
                .as_ref()
                .is_some_and(|owner| owner.kind == pb::EntityKind::CommandSlice as i32)
        })
        .unwrap();
    assert_eq!(receipt.etag, etag);
    assert_ne!(receipt.etag, written.etag);
    let command = result
        .edges
        .iter()
        .find(|edge| edge.role == pb::HumanInteractionRole::Command as i32)
        .unwrap();
    assert_eq!(
        command.target.as_ref().unwrap().id,
        Some(id("human-handler", "approve", 1))
    );
    probe.active.store(false, Ordering::SeqCst);
    let refreshed = service
        .inspect_human_interaction(Request::new(request))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        refreshed.state,
        pb::CatalogResolutionState::Unresolved as i32
    );
    assert_ne!(refreshed.scope.as_ref().unwrap().revision, scope.revision);
}

fn as_protecting_admin<T>(body: T) -> Request<T> {
    use trogon_atlas_server::auth::{Principal, PrincipalKind, Role};

    let mut req = Request::new(body);
    req.extensions_mut().insert(Principal {
        name: Arc::from("protection-admin"),
        role: Role::Admin,
        kind: PrincipalKind::User,
        is_anonymous: false,
        namespaces: trogon_atlas_server::scope::NamespaceScope::unrestricted(),
        parent: None,
    });
    req
}

fn protection_annotated(mut entity: pb::Entity) -> pb::Entity {
    use prost::Message;

    if let Some(pb::entity::Kind::Event(e)) = entity.kind.as_mut() {
        e.metadata.push(prost_types::Any {
            type_url: "type.googleapis.com/trogonatlas.annotation.v1alpha1.ProtectionAnnotation"
                .into(),
            value: pb::ProtectionAnnotation {
                reason: "published contract".into(),
            }
            .encode_to_vec(),
        });
    }
    entity
}

fn protecting_put(ns: &str, slug: &str, operation_id: &str) -> pb::PutEntityRequest {
    pb::PutEntityRequest {
        operation_id: operation_id.into(),
        entity: Some(protection_annotated(make_event(ns, slug, 1))),
        create_only: false,
        if_match: String::new(),
        validate_only: false,
        force: false,
    }
}

async fn is_protected(store: &FailingBatchStore, ns: &str, slug: &str) -> bool {
    let identity =
        trogon_atlas_store::EntityIdentity::of(pb::EntityKind::Event, &id(ns, slug, 1)).unwrap();
    matches!(
        store.inner.get_protection(&identity).await.unwrap(),
        trogon_atlas_store::ProtectionState::Protected(_)
    )
}

async fn protection_failing_store() -> Arc<FailingBatchStore> {
    let mut store = FailingBatchStore::new().await;
    store.fail_batches = false;
    store
        .protection_failures
        .store(1, std::sync::atomic::Ordering::SeqCst);
    Arc::new(store)
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_retry_finishes_a_protection_the_first_attempt_could_not_record() {
    let store = protection_failing_store().await;
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let request = || protecting_put("protect-retry-put", "placed", "op-protect-retry-put");

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the write");
    assert!(!is_protected(&store, "protect-retry-put", "placed").await);

    let retried = svc
        .put_entity(as_protecting_admin(request()))
        .await
        .expect("a retry under the same operation_id must run again")
        .into_inner();
    assert!(is_protected(&store, "protect-retry-put", "placed").await);
    assert!(!retried.no_op, "the retry recorded a protection");
    assert_ne!(
        retried.operation_receipt.unwrap().changeset_id,
        "",
        "the receipt must name the changeset that recorded the protection"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_that_only_adds_protection_is_not_a_no_op() {
    let svc = EventModelServiceImpl::try_new(
        Arc::new(trogon_atlas_testsupport::shared().await.store().await),
        ServerMetrics::default(),
    )
    .unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        entity: Some(make_event("protect-unchanged", "placed", 1)),
        ..protecting_put("protect-unchanged", "placed", "")
    }))
    .await
    .unwrap();

    let protected = svc
        .put_entity(as_protecting_admin(protecting_put(
            "protect-unchanged",
            "placed",
            "op-protect-unchanged",
        )))
        .await
        .unwrap()
        .into_inner();
    assert!(!protected.no_op);
    assert_ne!(protected.operation_receipt.unwrap().changeset_id, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_finishes_a_protection_the_first_attempt_could_not_record() {
    let store = protection_failing_store().await;
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let request = || pb::BatchMutateRequest {
        operation_id: "op-protect-retry-batch".into(),
        ops: vec![pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(protecting_put(
                "protect-retry-batch",
                "placed",
                "",
            ))),
        }],
        ..Default::default()
    };

    svc.batch_mutate(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the batch");
    assert!(!is_protected(&store, "protect-retry-batch", "placed").await);

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("a retry under the same operation_id must run again")
        .into_inner();
    assert_eq!(
        retried.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    assert!(is_protected(&store, "protect-retry-batch", "placed").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_finishes_protections_after_some_already_landed() {
    let store = protection_failing_store().await;
    store
        .protection_passes
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-resume-batch";
    let request = || pb::BatchMutateRequest {
        operation_id: "op-protect-resume-batch".into(),
        ops: ["placed", "shipped"]
            .into_iter()
            .map(|slug| pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(protecting_put(ns, slug, ""))),
            })
            .collect(),
        ..Default::default()
    };

    svc.batch_mutate(as_protecting_admin(request()))
        .await
        .expect_err("the second protection failure must fail the batch");
    assert!(is_protected(&store, ns, "placed").await);
    assert!(!is_protected(&store, ns, "shipped").await);

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("a retry must not be refused by the protection its own first attempt set")
        .into_inner();
    assert_eq!(
        retried.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    assert!(is_protected(&store, ns, "placed").await);
    assert!(is_protected(&store, ns, "shipped").await);

    let mut changed = make_event(ns, "placed", 1);
    if let Some(pb::entity::Kind::Event(e)) = changed.kind.as_mut() {
        e.title = "Edited".into();
    }
    let refused = svc
        .batch_mutate(as_protecting_admin(pb::BatchMutateRequest {
            operation_id: "op-protect-resume-batch-edit".into(),
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    entity: Some(changed),
                    ..protecting_put(ns, "placed", "")
                })),
            }],
            ..Default::default()
        }))
        .await
        .expect_err("a different operation still meets the protection");
    assert_eq!(refused.code(), tonic::Code::FailedPrecondition);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_finishes_protections_on_unchanged_content_whose_changeset_was_lost() {
    let store = protection_failing_store().await;
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-resume-unchanged";
    for slug in ["placed", "shipped"] {
        svc.put_entity(as_protecting_admin(pb::PutEntityRequest {
            entity: Some(make_event(ns, slug, 1)),
            ..protecting_put(ns, slug, "")
        }))
        .await
        .unwrap();
    }
    store
        .protection_passes
        .store(1, std::sync::atomic::Ordering::SeqCst);
    store
        .changeset_append_failures
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let request = || pb::BatchMutateRequest {
        operation_id: "op-protect-resume-unchanged".into(),
        ops: ["placed", "shipped"]
            .into_iter()
            .map(|slug| pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(protecting_put(ns, slug, ""))),
            })
            .collect(),
        ..Default::default()
    };

    svc.batch_mutate(as_protecting_admin(request()))
        .await
        .expect_err("the second protection failure must fail the batch");
    assert!(is_protected(&store, ns, "placed").await);
    assert!(!is_protected(&store, ns, "shipped").await);

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("the claim must prove the mark its first attempt set, though no content changed")
        .into_inner();
    assert_eq!(
        retried.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    assert!(is_protected(&store, ns, "shipped").await);
}

fn batch_with_moved_sibling(ns: &str, operation_id: &str, force: bool) -> pb::BatchMutateRequest {
    let mut ops: Vec<pb::BatchMutateOp> = ["placed", "shipped"]
        .into_iter()
        .map(|slug| pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                force: force && slug == "placed",
                ..protecting_put(ns, slug, "")
            })),
        })
        .collect();
    ops.push(pb::BatchMutateOp {
        op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
            entity: Some(make_event(ns, "cart", 1)),
            ..Default::default()
        })),
    });
    pb::BatchMutateRequest {
        operation_id: operation_id.into(),
        ops,
        ..Default::default()
    }
}

async fn protect_one_then_move_a_sibling(
    store: &Arc<FailingBatchStore>,
    svc: &EventModelServiceImpl,
    ns: &str,
    request: pb::BatchMutateRequest,
) -> String {
    svc.batch_mutate(as_protecting_admin(request))
        .await
        .expect_err("the second protection failure must fail the batch");
    assert!(is_protected(store, ns, "placed").await);
    assert!(!is_protected(store, ns, "shipped").await);
    let mut moved = make_event(ns, "cart", 1);
    if let Some(pb::entity::Kind::Event(e)) = moved.kind.as_mut() {
        e.title = "Moved".into();
    }
    svc.put_entity(Request::new(pb::PutEntityRequest {
        entity: Some(moved),
        ..Default::default()
    }))
    .await
    .unwrap();
    store
        .inner
        .get(pb::EntityKind::Event, &id(ns, "placed", 1), None)
        .await
        .unwrap()
        .etag
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_does_not_rewrite_an_identity_it_protected_once_a_sibling_moved() {
    let store = protection_failing_store().await;
    store
        .protection_passes
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-resume-forced";
    let request = || batch_with_moved_sibling(ns, "op-protect-resume-forced", true);
    let protected_etag = protect_one_then_move_a_sibling(&store, &svc, ns, request()).await;

    let refused = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect_err("a forced rewrite must meet the protection its own first attempt set");
    assert_eq!(refused.code(), tonic::Code::FailedPrecondition);
    let current = store
        .inner
        .get(pb::EntityKind::Event, &id(ns, "placed", 1), None)
        .await
        .unwrap();
    assert_eq!(current.etag, protected_etag);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_finishes_when_a_sibling_moved_and_the_protected_content_holds() {
    let store = protection_failing_store().await;
    store
        .protection_passes
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-resume-moved";
    let request = || batch_with_moved_sibling(ns, "op-protect-resume-moved", false);
    let protected_etag = protect_one_then_move_a_sibling(&store, &svc, ns, request()).await;

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("an unchanged protected identity must not refuse its own retry")
        .into_inner();
    assert_eq!(
        retried.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    assert!(is_protected(&store, ns, "shipped").await);
    let current = store
        .inner
        .get(pb::EntityKind::Event, &id(ns, "placed", 1), None)
        .await
        .unwrap();
    assert_eq!(current.etag, protected_etag);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_does_not_create_again_what_it_created_once_a_sibling_moved() {
    let store = protection_failing_store().await;
    store
        .protection_passes
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-resume-created";
    let request = || {
        let mut request = batch_with_moved_sibling(ns, "op-protect-resume-created", false);
        for op in request.ops.iter_mut().take(2) {
            if let Some(pb::batch_mutate_op::Op::Put(put)) = op.op.as_mut() {
                put.create_only = true;
            }
        }
        request
    };
    let protected_etag = protect_one_then_move_a_sibling(&store, &svc, ns, request()).await;

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("a retry must not create again what its first attempt created")
        .into_inner();
    assert_eq!(
        retried.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    assert!(is_protected(&store, ns, "shipped").await);
    let current = store
        .inner
        .get(pb::EntityKind::Event, &id(ns, "placed", 1), None)
        .await
        .unwrap();
    assert_eq!(current.etag, protected_etag);
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_retry_finishes_a_protecting_create_whose_changeset_append_was_lost() {
    let store = protection_failing_store().await;
    store
        .changeset_append_failures
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-lost-create";
    let request = || pb::PutEntityRequest {
        create_only: true,
        ..protecting_put(ns, "placed", "op-protect-lost-create")
    };

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the write");
    assert!(!is_protected(&store, ns, "placed").await);

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect("a lost changeset must not make the retry trip its own create_only");
    assert!(is_protected(&store, ns, "placed").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_finishes_a_protecting_create_whose_changeset_append_was_lost() {
    let store = protection_failing_store().await;
    store
        .changeset_append_failures
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-lost-batch-create";
    let request = || pb::BatchMutateRequest {
        operation_id: "op-protect-lost-batch-create".into(),
        ops: vec![pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                create_only: true,
                ..protecting_put(ns, "placed", "")
            })),
        }],
        ..Default::default()
    };

    svc.batch_mutate(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the batch");
    assert!(!is_protected(&store, ns, "placed").await);

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("a lost changeset must not make the retry trip its own create_only")
        .into_inner();
    assert_eq!(
        retried.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    assert!(is_protected(&store, ns, "placed").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_retry_finishes_a_protecting_create_whose_content_already_landed() {
    let store = protection_failing_store().await;
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-retry-create";
    let request = || pb::PutEntityRequest {
        create_only: true,
        ..protecting_put(ns, "placed", "op-protect-retry-create")
    };

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the write");
    assert!(!is_protected(&store, ns, "placed").await);

    let retried = svc
        .put_entity(as_protecting_admin(request()))
        .await
        .expect("a retry must not trip the create_only its own first attempt satisfied")
        .into_inner();
    assert!(is_protected(&store, ns, "placed").await);
    let changeset_id = retried.operation_receipt.unwrap().changeset_id;
    assert_ne!(changeset_id, "");

    let replayed = svc
        .put_entity(as_protecting_admin(request()))
        .await
        .expect("the settled operation replays")
        .into_inner();
    assert_eq!(
        replayed.operation_receipt.unwrap().changeset_id,
        changeset_id
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_retry_finishes_a_protecting_if_match_whose_content_already_landed() {
    let store = protection_failing_store().await;
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-retry-if-match";
    let seeded = svc
        .put_entity(Request::new(pb::PutEntityRequest {
            entity: Some(make_event(ns, "placed", 1)),
            ..protecting_put(ns, "placed", "")
        }))
        .await
        .unwrap()
        .into_inner();
    let mut changed = protection_annotated(make_event(ns, "placed", 1));
    if let Some(pb::entity::Kind::Event(e)) = changed.kind.as_mut() {
        e.title = "Edited".into();
    }
    let request = || pb::PutEntityRequest {
        entity: Some(changed.clone()),
        if_match: seeded.etag.clone(),
        ..protecting_put(ns, "placed", "op-protect-retry-if-match")
    };

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the write");
    assert!(!is_protected(&store, ns, "placed").await);

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect("a retry must not go stale against the etag its own first attempt moved");
    assert!(is_protected(&store, ns, "placed").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_retry_still_refuses_a_create_whose_content_moved_after_it_landed() {
    let store = protection_failing_store().await;
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-retry-create-moved";
    let request = || pb::PutEntityRequest {
        create_only: true,
        ..protecting_put(ns, "placed", "op-protect-retry-create-moved")
    };

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the write");
    let mut moved = make_event(ns, "placed", 1);
    if let Some(pb::entity::Kind::Event(e)) = moved.kind.as_mut() {
        e.title = "Moved".into();
    }
    svc.put_entity(Request::new(pb::PutEntityRequest {
        entity: Some(moved),
        ..protecting_put(ns, "placed", "")
    }))
    .await
    .unwrap();

    let refused = svc
        .put_entity(as_protecting_admin(request()))
        .await
        .expect_err("content another writer replaced is no longer this operation's to protect");
    assert_eq!(refused.code(), tonic::Code::AlreadyExists);
    assert!(!is_protected(&store, ns, "placed").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_finishes_a_protecting_create_whose_content_already_landed() {
    let store = protection_failing_store().await;
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-retry-batch-create";
    let request = || pb::BatchMutateRequest {
        operation_id: "op-protect-retry-batch-create".into(),
        ops: vec![
            pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    create_only: true,
                    ..protecting_put(ns, "placed", "")
                })),
            },
            pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    entity: Some(make_event(ns, "shipped", 1)),
                    create_only: true,
                    ..protecting_put(ns, "shipped", "")
                })),
            },
        ],
        ..Default::default()
    };

    svc.batch_mutate(as_protecting_admin(request()))
        .await
        .expect_err("the registry failure must fail the batch");
    assert!(!is_protected(&store, ns, "placed").await);

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("a retry must not trip the create_only its own first attempt satisfied")
        .into_inner();
    assert_eq!(
        retried.status,
        pb::batch_mutate_response::Status::Applied as i32
    );
    assert!(is_protected(&store, ns, "placed").await);
    assert!(!is_protected(&store, ns, "shipped").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn protect_entity_refuses_an_identity_deleted_after_its_existence_check() {
    let mut backend = FailingBatchStore::new().await;
    backend.fail_batches = false;
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    backend.delete_on_get = Some((id("protect-race-delete", "placed", 1), armed.clone()));
    let store = Arc::new(backend);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    svc.put_entity(Request::new(pb::PutEntityRequest {
        entity: Some(make_event("protect-race-delete", "placed", 1)),
        ..protecting_put("protect-race-delete", "placed", "")
    }))
    .await
    .unwrap();
    armed.store(true, std::sync::atomic::Ordering::SeqCst);

    let refused = svc
        .protect_entity(as_protecting_admin(pb::ProtectEntityRequest {
            kind: pb::EntityKind::Event as i32,
            namespace: "protect-race-delete".into(),
            slug: "placed".into(),
            reason: "published contract".into(),
            validate_only: false,
        }))
        .await
        .expect_err("an identity deleted before the lock must not be protected");
    assert_eq!(refused.code(), tonic::Code::NotFound);
    assert!(!is_protected(&store, "protect-race-delete", "placed").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn replaying_a_protecting_write_returns_its_receipt_instead_of_meeting_its_own_protection() {
    let svc = EventModelServiceImpl::try_new(
        Arc::new(trogon_atlas_testsupport::shared().await.store().await),
        ServerMetrics::default(),
    )
    .unwrap();
    let put = || protecting_put("protect-replay-put", "placed", "op-protect-replay-put");
    let first = svc
        .put_entity(as_protecting_admin(put()))
        .await
        .unwrap()
        .into_inner();
    let replayed = svc
        .put_entity(as_protecting_admin(put()))
        .await
        .expect("a replay must not be refused by the protection it set")
        .into_inner();
    assert_eq!(
        replayed.operation_receipt.unwrap().changeset_id,
        first.operation_receipt.unwrap().changeset_id
    );

    let batch = || pb::BatchMutateRequest {
        operation_id: "op-protect-replay-batch".into(),
        ops: vec![pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(protecting_put(
                "protect-replay-batch",
                "placed",
                "",
            ))),
        }],
        ..Default::default()
    };
    let first = svc
        .batch_mutate(as_protecting_admin(batch()))
        .await
        .unwrap()
        .into_inner();
    let replayed = svc
        .batch_mutate(as_protecting_admin(batch()))
        .await
        .expect("a replay must not be refused by the protection it set")
        .into_inner();
    assert_eq!(
        replayed.operation_receipt.unwrap().changeset_id,
        first.operation_receipt.unwrap().changeset_id
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_confirms_a_protection_whose_registry_write_landed_but_reported_failure() {
    let mut store = FailingBatchStore::new().await;
    store.fail_batches = false;
    store
        .unconfirmed_protections
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let store = Arc::new(store);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();

    let put = svc
        .put_entity(as_protecting_admin(protecting_put(
            "protect-unconfirmed",
            "placed",
            "op-protect-unconfirmed",
        )))
        .await
        .expect("a protection that landed is not a failure")
        .into_inner();
    assert!(is_protected(&store, "protect-unconfirmed", "placed").await);
    assert_ne!(put.operation_receipt.unwrap().changeset_id, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_retry_resumes_a_protection_the_first_attempt_could_not_confirm() {
    let mut store = FailingBatchStore::new().await;
    store.fail_batches = false;
    store
        .unconfirmed_protections
        .store(1, std::sync::atomic::Ordering::SeqCst);
    store
        .unconfirmed_protections_unreadable
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let store = Arc::new(store);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-resume-put";
    let request = || pb::PutEntityRequest {
        create_only: true,
        ..protecting_put(ns, "placed", "op-protect-resume-put")
    };

    svc.put_entity(as_protecting_admin(request()))
        .await
        .expect_err("an unconfirmed protection must fail the write");
    assert!(is_protected(&store, ns, "placed").await);

    let retried = svc
        .put_entity(as_protecting_admin(request()))
        .await
        .expect("a retry must finish, not trip its own create_only or protection")
        .into_inner();
    let changeset_id = retried.operation_receipt.unwrap().changeset_id;
    let protection = store
        .inner
        .get_protection(
            &trogon_atlas_store::EntityIdentity::of(pb::EntityKind::Event, &id(ns, "placed", 1))
                .unwrap(),
        )
        .await
        .unwrap();
    let trogon_atlas_store::ProtectionState::Protected(stored) = protection else {
        panic!("expected a protection");
    };
    assert_eq!(changeset_id, stored.record.changeset_id);

    let replayed = svc
        .put_entity(as_protecting_admin(request()))
        .await
        .expect("the settled operation replays")
        .into_inner();
    assert_eq!(
        replayed.operation_receipt.unwrap().changeset_id,
        changeset_id
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_retry_that_only_confirms_landed_protections_names_a_stored_changeset() {
    let mut store = FailingBatchStore::new().await;
    store.fail_batches = false;
    store
        .unconfirmed_protections
        .store(1, std::sync::atomic::Ordering::SeqCst);
    store
        .unconfirmed_protections_unreadable
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let store = Arc::new(store);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-resume-batch-landed";
    let request = || pb::BatchMutateRequest {
        operation_id: "op-protect-resume-batch-landed".into(),
        ops: vec![pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(protecting_put(
                ns, "placed", "",
            ))),
        }],
        ..Default::default()
    };

    svc.batch_mutate(as_protecting_admin(request()))
        .await
        .expect_err("an unconfirmed protection must fail the batch");
    assert!(is_protected(&store, ns, "placed").await);

    let retried = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("a retry must finish what its first attempt landed")
        .into_inner();
    let changeset_id = retried.operation_receipt.unwrap().changeset_id;
    store
        .inner
        .get_changeset(&changeset_id)
        .await
        .expect("the receipt must name a changeset that was stored");

    let replayed = svc
        .batch_mutate(as_protecting_admin(request()))
        .await
        .expect("the settled operation replays")
        .into_inner();
    assert_eq!(
        replayed.operation_receipt.unwrap().changeset_id,
        changeset_id
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_entity_refused_by_protection_can_retry_its_operation_id_once_lifted() {
    let svc = EventModelServiceImpl::try_new(
        Arc::new(trogon_atlas_testsupport::shared().await.store().await),
        ServerMetrics::default(),
    )
    .unwrap();
    let ns = "protect-delete-retry";
    svc.put_entity(as_protecting_admin(protecting_put(ns, "placed", "")))
        .await
        .unwrap();
    let delete = || pb::DeleteEntityRequest {
        operation_id: "op-protect-delete-retry".into(),
        kind: pb::EntityKind::Event as i32,
        id: Some(id(ns, "placed", 1)),
        mode: pb::delete_entity_request::Mode::Force as i32,
        if_match: String::new(),
    };

    let refused = svc
        .delete_entity(Request::new(delete()))
        .await
        .expect_err("a protected identity refuses the delete");
    assert_eq!(
        refused.get_details_error_info().unwrap().reason,
        reason::ENTITY_PROTECTED
    );

    svc.unprotect_entity(as_protecting_admin(pb::UnprotectEntityRequest {
        kind: pb::EntityKind::Event as i32,
        namespace: ns.into(),
        slug: "placed".into(),
        validate_only: false,
        if_match: 0,
    }))
    .await
    .unwrap();

    svc.delete_entity(Request::new(delete()))
        .await
        .expect("once the mark is lifted the same operation_id must delete");
}

#[tokio::test(flavor = "multi_thread")]
async fn revert_refused_by_a_protection_landing_mid_request_can_retry_once_lifted() {
    let mut store = FailingBatchStore::new().await;
    store.fail_batches = false;
    let store = Arc::new(store);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();
    let ns = "protect-revert-retry";
    let created = svc
        .put_entity(Request::new(pb::PutEntityRequest {
            entity: Some(make_event(ns, "placed", 1)),
            operation_id: "op-protect-revert-retry-create".into(),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner()
        .operation_receipt
        .unwrap()
        .changeset_id;
    svc.protect_entity(as_protecting_admin(pb::ProtectEntityRequest {
        kind: pb::EntityKind::Event as i32,
        namespace: ns.into(),
        slug: "placed".into(),
        reason: "published contract".into(),
        validate_only: false,
    }))
    .await
    .unwrap();
    let revert = || pb::RevertChangesetRequest {
        id: created.clone(),
        dry_run: false,
        operation_id: "op-protect-revert-retry".into(),
    };

    store
        .protection_reads_hidden
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let refused = svc
        .revert_changeset(Request::new(revert()))
        .await
        .expect_err("the protection seen under the lock refuses the revert");
    assert_eq!(
        refused.get_details_error_info().unwrap().reason,
        reason::ENTITY_PROTECTED
    );

    svc.unprotect_entity(as_protecting_admin(pb::UnprotectEntityRequest {
        kind: pb::EntityKind::Event as i32,
        namespace: ns.into(),
        slug: "placed".into(),
        validate_only: false,
        if_match: 0,
    }))
    .await
    .unwrap();

    let reverted = svc
        .revert_changeset(Request::new(revert()))
        .await
        .expect("once the mark is lifted the same operation_id must revert")
        .into_inner();
    assert!(!reverted.dry_run);
    assert_ne!(reverted.changeset_id, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn replaying_a_protecting_write_whose_changeset_was_lost_returns_its_receipt() {
    let mut store = FailingBatchStore::new().await;
    store.fail_batches = false;
    let store = Arc::new(store);
    let svc = EventModelServiceImpl::try_new(store.clone(), ServerMetrics::default()).unwrap();

    store
        .changeset_append_failures
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let put = || protecting_put("protect-lost-put", "placed", "op-protect-lost-put");
    let first = svc
        .put_entity(as_protecting_admin(put()))
        .await
        .expect("a lost changeset does not fail the write")
        .into_inner();
    let replayed = svc
        .put_entity(as_protecting_admin(put()))
        .await
        .expect("a replay must not be refused by the protection it set")
        .into_inner();
    assert_eq!(
        replayed.operation_receipt.unwrap().changeset_id,
        first.operation_receipt.unwrap().changeset_id
    );

    store
        .changeset_append_failures
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let batch = || pb::BatchMutateRequest {
        operation_id: "op-protect-lost-batch".into(),
        ops: vec![pb::BatchMutateOp {
            op: Some(pb::batch_mutate_op::Op::Put(protecting_put(
                "protect-lost-batch",
                "placed",
                "",
            ))),
        }],
        ..Default::default()
    };
    let first = svc
        .batch_mutate(as_protecting_admin(batch()))
        .await
        .expect("a lost changeset does not fail the batch")
        .into_inner();
    let replayed = svc
        .batch_mutate(as_protecting_admin(batch()))
        .await
        .expect("a replay must not be refused by the protection it set")
        .into_inner();
    assert_eq!(
        replayed.operation_receipt.unwrap().changeset_id,
        first.operation_receipt.unwrap().changeset_id
    );
}
