#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use tokio::net::TcpListener;
use tonic::{service::interceptor::InterceptedService, transport::Channel, Code, Request};
use trogon_atlas_proto::{self as pb, event_model_service_client::EventModelServiceClient};
use trogon_atlas_server::{
    auth::{AuthzLayer, BearerAuth, TokenRegistry},
    metrics::ServerMetrics,
    service::EventModelServiceImpl,
};

type Client = EventModelServiceClient<Channel>;
const SOURCE: &str = "A purchase is a customer request accepted by the store.";

fn request<T>(body: T, identity: &str) -> Request<T> {
    let mut req = Request::new(body);
    req.metadata_mut().insert(
        "authorization",
        format!("Bearer {identity}").parse().unwrap(),
    );
    req
}

async fn client() -> Client {
    fixture_client().await.0
}

async fn fixture_client() -> (Client, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let registry = TokenRegistry::from_file_contents(
        toml::from_str(
            r#"
[principals.expert]
role = "admin"
tokens = ["glossary-fixture-expert"]
[principals.reader]
role = "reader"
tokens = ["glossary-fixture-reader"]
[principals.worker]
role = "writer"
kind = "agent"
parent = "expert"
tokens = ["glossary-fixture-worker"]
"#,
        )
        .unwrap(),
    )
    .unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let service =
        EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();
    let grpc = InterceptedService::new(
        tower::ServiceBuilder::new()
            .layer(AuthzLayer)
            .service(pb::event_model_service_server::EventModelServiceServer::new(service)),
        BearerAuth::new(Arc::new(registry)),
    );
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    let endpoint = format!("http://{address}");
    (Client::connect(endpoint.clone()).await.unwrap(), endpoint)
}

fn id(slug: &str, version: u64) -> pb::Id {
    pb::Id {
        namespace: "shop".into(),
        slug: slug.into(),
        version,
    }
}

async fn put(client: &mut Client, entity: pb::Entity, etag: &str) -> pb::PutEntityResponse {
    client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(entity),
                if_match: etag.into(),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner()
}

async fn candidate(client: &mut Client, version: u64) -> pb::PutEntityResponse {
    put(
        client,
        pb::Entity {
            kind: Some(pb::entity::Kind::Event(pb::Event {
                id: Some(id("purchase-recorded", 1)),
                title: "Purchase recorded".into(),
                ..Default::default()
            })),
            ..Default::default()
        },
        "",
    )
    .await;
    let existing_source = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(id("source", 1)),
            },
            "glossary-fixture-expert",
        ))
        .await;
    let source = if let Ok(existing) = existing_source {
        let source = existing.into_inner();
        pb::PutEntityResponse {
            entity: source.entity,
            etag: source.etag,
            ..Default::default()
        }
    } else {
        put(
            client,
            pb::Entity {
                kind: Some(pb::entity::Kind::Document(pb::Document {
                    id: Some(id("source", 1)),
                    title: Some(pb::CatalogTitle {
                        value: "Fixture source".into(),
                    }),
                    subjects: vec![pb::SubjectAssociation {
                        subject: Some(pb::CatalogSubject {
                            selection: Some(pb::catalog_subject::Selection::Entity(
                                pb::EntityRef {
                                    kind: pb::EntityKind::Event as i32,
                                    id: Some(id("purchase-recorded", 1)),
                                },
                            )),
                        }),
                        ..Default::default()
                    }],
                    body: Some(pb::document::Body::Retained(pb::RetainedDocumentText {
                        content: SOURCE.into(),
                        media_type: Some(pb::MediaType {
                            value: "text/plain".into(),
                        }),
                        digest: Some(trogon_atlas_core::specification::content_digest(SOURCE)),
                    })),
                    ..Default::default()
                })),
                ..Default::default()
            },
            "",
        )
        .await
    };
    let source_uid = source.entity.unwrap().system.unwrap().uid;
    let entity = pb::Entity {
        kind: Some(pb::entity::Kind::Term(pb::Term {
            id: Some(id("purchase", version)),
            title: "Purchase".into(),
            doc: "A customer request accepted by the store.".into(),
            embodied_by: vec![pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("purchase-recorded", 1)),
            }],
            glossary: Some(pb::GlossaryEntry {
                generation_revision: "fixture/prompt-v1".into(),
                audience: "customer".into(),
                evidence: vec![pb::GlossaryEvidence {
                    document: Some(pb::DocumentRef {
                        id: Some(id("source", 1)),
                    }),
                    owner_uid: source_uid,
                    content_digest: Some(trogon_atlas_core::specification::content_digest(SOURCE)),
                    locator: "paragraph:1".into(),
                    quote: "a customer request accepted by the store".into(),
                }],
                ..Default::default()
            }),
            ..Default::default()
        })),
        ..Default::default()
    };
    put(client, entity, "").await
}

fn navigation_term(id: pb::Id, broader: Option<pb::Id>) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::Term(pb::Term {
            title: id.slug.clone(),
            id: Some(id),
            doc: "A local definition.".into(),
            broader_term: broader.map(|id| pb::TermRef { id: Some(id) }),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn navigation_batch(entities: [pb::Entity; 2], validate_only: bool) -> pb::BatchMutateRequest {
    pb::BatchMutateRequest {
        ops: entities
            .into_iter()
            .map(|entity| pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    entity: Some(entity),
                    create_only: true,
                    ..Default::default()
                })),
            })
            .collect(),
        validate_only,
        ..Default::default()
    }
}

fn on_navigation_branch<T>(body: T, branch: &str) -> Request<T> {
    let mut req = request(body, "glossary-fixture-expert");
    req.metadata_mut()
        .insert("x-trogon-atlas-branch", branch.parse().unwrap());
    req
}

#[tokio::test]
async fn broader_terms_navigate_exact_versions_without_inheriting_parent_review() {
    let mut client = client().await;
    let parent = id("purchase", 1);
    let accepted = reviewed(&mut client).await;
    assert_eq!(accepted.evidence.len(), 1);
    let child = id("direct-purchase", 2);
    let leaf = id("online-direct-purchase", 1);
    let batch = client
        .batch_mutate(request(
            navigation_batch(
                [
                    navigation_term(leaf.clone(), Some(child.clone())),
                    navigation_term(child.clone(), Some(parent.clone())),
                ],
                false,
            ),
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        batch.status,
        pb::batch_mutate_response::Status::Applied as i32
    );

    let definition = client
        .get_glossary_definition(request(
            pb::GetGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(child.clone()),
                }),
            },
            "glossary-fixture-reader",
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        definition.broader_term,
        Some(pb::TermRef { id: Some(parent) })
    );
    assert_eq!(definition.definition, "A local definition.");
    assert!(definition.policy.is_none());
    assert_eq!(
        definition.evidence,
        Vec::<pb::GlossaryEvidenceResolution>::new()
    );
    assert_eq!(
        definition.entry.unwrap().state(),
        pb::GlossaryEntryState::Draft
    );

    let incoming = client
        .get_incoming_references(request(
            pb::GetReferencesRequest {
                kind: pb::EntityKind::Term as i32,
                id: Some(child.clone()),
                ..Default::default()
            },
            "glossary-fixture-reader",
        ))
        .await
        .unwrap()
        .into_inner()
        .references;
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].from_field, "broader_term");
    let cycle = client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(navigation_term(child.clone(), Some(leaf.clone()))),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap_err();
    assert_eq!(cycle.code(), Code::InvalidArgument);
    assert!(cycle.message().contains("broader-term cycle"), "{cycle}");
    let missing = client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(navigation_term(leaf, Some(id("direct-purchase", 1)))),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap_err();
    assert_eq!(missing.code(), Code::InvalidArgument);
}

async fn diff_term_versions(client: &mut Client, slug: &str, a: u64, b: u64) -> Vec<pb::DiffOp> {
    let reference = |version| {
        Some(pb::EntityRef {
            kind: pb::EntityKind::Term as i32,
            id: Some(id(slug, version)),
        })
    };
    client
        .diff_entities(request(
            pb::DiffEntitiesRequest {
                a: reference(a),
                b: reference(b),
            },
            "glossary-fixture-reader",
        ))
        .await
        .unwrap()
        .into_inner()
        .ops
}

#[tokio::test]
async fn diff_term_versions_preserves_label_order_and_exact_broader_targets() {
    let mut client = client().await;
    for version in [1, 2] {
        put(
            &mut client,
            navigation_term(id("transaction", version), None),
            "",
        )
        .await;
    }
    for (version, labels, target_version) in [
        (1, ["Sale", "Web order"], 1),
        (2, ["Sale", "Online order"], 1),
        (3, ["Online order", "Sale"], 1),
        (4, ["Online order", "Sale"], 2),
    ] {
        let native = pb::Term {
            id: Some(id("order", version)),
            title: "Order".into(),
            alternate_labels: labels.into_iter().map(str::to_owned).collect(),
            broader_term: Some(pb::TermRef {
                id: Some(id("transaction", target_version)),
            }),
            ..Default::default()
        };
        put(
            &mut client,
            pb::Entity {
                kind: Some(pb::entity::Kind::Term(native)),
                ..Default::default()
            },
            "",
        )
        .await;
    }
    for (a, b, path, before, after) in [
        (
            1,
            2,
            "alternate_labels",
            r#"["Sale","Web order"]"#,
            r#"["Sale","Online order"]"#,
        ),
        (
            2,
            3,
            "alternate_labels",
            r#"["Sale","Online order"]"#,
            r#"["Online order","Sale"]"#,
        ),
        (
            3,
            4,
            "broader_term",
            "shop/transaction@1",
            "shop/transaction@2",
        ),
        (
            4,
            3,
            "broader_term",
            "shop/transaction@2",
            "shop/transaction@1",
        ),
    ] {
        let diff = diff_term_versions(&mut client, "order", a, b).await;
        assert_eq!(diff.len(), 1, "versions {a} to {b}: {diff:?}");
        assert_eq!(diff[0].kind(), pb::DiffOpKind::Changed);
        assert_eq!(
            (
                diff[0].path.as_str(),
                diff[0].before.as_str(),
                diff[0].after.as_str()
            ),
            (path, before, after)
        );
    }
}

#[tokio::test]
async fn diff_term_versions_reports_property_bindings() {
    use pb::DiffOpKind::{Added, Changed, Removed};

    let mut client = client().await;
    let mut bindings = Vec::new();
    for version in [1, 2] {
        let fields = ["net", "tax"].map(|name| pb::FieldSpec {
            name: name.into(),
            r#type: Some(pb::FieldType {
                kind: Some(pb::field_type::Kind::Int(pb::field_type::IntType {})),
            }),
            ..Default::default()
        });
        let owner = put(
            &mut client,
            pb::Entity {
                kind: Some(pb::entity::Kind::Schema(pb::Schema {
                    id: Some(id("totals", version)),
                    fields: fields.to_vec(),
                    ..Default::default()
                })),
                ..Default::default()
            },
            "",
        )
        .await
        .entity
        .unwrap();
        for field in fields {
            bindings.push(
                trogon_atlas_core::term_properties::bind(
                    &owner,
                    pb::PropertyPath {
                        segments: vec![pb::PropertySegment {
                            name: field.name,
                            repeated: false,
                        }],
                    },
                    true,
                    None,
                )
                .unwrap(),
            );
        }
    }
    let net = &bindings[0];
    let tax = &bindings[1];
    let next_net = &bindings[2];
    let unpinned = pb::TermPropertyBinding {
        field_shape: None,
        ..net.clone()
    };
    for (version, properties) in [
        (1, vec![net.clone()]),
        (2, vec![tax.clone(), net.clone()]),
        (3, vec![tax.clone(), unpinned.clone()]),
        (4, vec![tax.clone(), next_net.clone()]),
        (5, vec![next_net.clone(), tax.clone()]),
        (6, vec![tax.clone()]),
    ] {
        put(
            &mut client,
            pb::Entity {
                kind: Some(pb::entity::Kind::Term(pb::Term {
                    id: Some(id("charge", version)),
                    properties,
                    ..Default::default()
                })),
                ..Default::default()
            },
            "",
        )
        .await;
    }
    let json = |binding: &pb::TermPropertyBinding| {
        trogon_atlas_core::transcode::message_json_value(
            "trogonatlas.eventmodel.v1alpha1.TermPropertyBinding",
            binding,
        )
        .unwrap()
    };
    for (a, b, expected) in [
        (1, 2, vec![(Added, 0, None, Some(tax))]),
        (2, 1, vec![(Removed, 0, Some(tax), None)]),
        (2, 3, vec![(Changed, 1, Some(net), Some(&unpinned))]),
        (
            3,
            4,
            vec![
                (Removed, 1, Some(&unpinned), None),
                (Added, 1, None, Some(next_net)),
            ],
        ),
        (4, 4, vec![]),
        (
            1,
            6,
            vec![(Removed, 0, Some(net), None), (Added, 0, None, Some(tax))],
        ),
    ] {
        let ops = diff_term_versions(&mut client, "charge", a, b).await;
        assert_eq!(ops.len(), expected.len(), "versions {a} to {b}: {ops:?}");
        let decode = |s: &str| {
            (!s.is_empty()).then(|| serde_json::from_str::<serde_json::Value>(s).unwrap())
        };
        for (kind, index, old, new) in expected {
            assert!(
                ops.iter().any(|op| op.kind() == kind
                    && op.path == format!("properties[{index}]")
                    && decode(&op.before) == old.map(json)
                    && decode(&op.after) == new.map(json)),
                "{ops:?}"
            );
        }
    }
    let reordered = diff_term_versions(&mut client, "charge", 4, 5).await;
    assert_eq!(reordered.len(), 1, "{reordered:?}");
    let order = &reordered[0];
    assert_eq!(order.kind(), Changed);
    assert_eq!(order.path, "properties.order");
    assert_eq!(order.before, "[0,1]");
    assert_eq!(order.after, "[1,0]");
}

#[tokio::test]
async fn broader_cycles_in_a_new_batch_are_rejected_atomically() {
    const EXPERT: &str = "glossary-fixture-expert";
    let mut client = client().await;
    let left = id("sale", 1);
    let right = id("order", 1);
    for validate_only in [true, false] {
        let refused = client
            .batch_mutate(request(
                navigation_batch(
                    [
                        navigation_term(left.clone(), Some(right.clone())),
                        navigation_term(right.clone(), Some(left.clone())),
                    ],
                    validate_only,
                ),
                EXPERT,
            ))
            .await
            .unwrap_err();
        assert_eq!(refused.code(), Code::InvalidArgument);
        assert!(
            refused.message().contains("broader-term cycle"),
            "{refused}"
        );
    }
    for id in [left, right] {
        let missing = client
            .get_entity(request(
                pb::GetEntityRequest {
                    kind: pb::EntityKind::Term as i32,
                    id: Some(id),
                },
                EXPERT,
            ))
            .await
            .unwrap_err();
        assert_eq!(missing.code(), Code::NotFound);
    }
}

#[tokio::test]
async fn taking_the_baseline_term_rejects_a_cycle_in_the_branch_view() {
    const BRANCH: &str = "resolve-broader";
    const EXPERT: &str = "glossary-fixture-expert";
    let mut client = client().await;
    let a = id("order", 1);
    let b = id("retail-order", 1);
    let c = id("purchase", 1);
    let original = put(&mut client, navigation_term(a.clone(), None), "").await;
    put(&mut client, navigation_term(b.clone(), None), "").await;
    put(&mut client, navigation_term(c.clone(), None), "").await;
    client
        .create_branch(request(
            pb::CreateBranchRequest {
                name: BRANCH.into(),
                ..Default::default()
            },
            EXPERT,
        ))
        .await
        .unwrap();
    for entity in [
        navigation_term(a.clone(), Some(c)),
        navigation_term(b.clone(), Some(a.clone())),
    ] {
        client
            .put_entity(on_navigation_branch(
                pb::PutEntityRequest {
                    entity: Some(entity),
                    ..Default::default()
                },
                BRANCH,
            ))
            .await
            .unwrap();
    }
    put(
        &mut client,
        navigation_term(a.clone(), Some(b)),
        &original.etag,
    )
    .await;
    let refused = client
        .resolve_branch_entry(request(
            pb::ResolveBranchEntryRequest {
                name: BRANCH.into(),
                r#ref: Some(pb::EntityRef {
                    kind: pb::EntityKind::Term as i32,
                    id: Some(a),
                }),
                resolution: pb::resolve_branch_entry_request::Resolution::TakeTheirs as i32,
                ..Default::default()
            },
            EXPERT,
        ))
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Code::InvalidArgument);
    assert!(
        refused.message().contains("broader-term cycle"),
        "{refused}"
    );
}

#[tokio::test]
async fn branch_update_and_landing_reject_a_broader_cycle_from_an_independent_baseline_edit() {
    const BRANCH: &str = "broader-navigation";
    const EXPERT: &str = "glossary-fixture-expert";
    let mut client = client().await;
    let a = id("commercial-order", 1);
    let b = id("retail-order", 1);
    let initial_a = put(&mut client, navigation_term(a.clone(), None), "").await;
    let initial_b = put(&mut client, navigation_term(b.clone(), None), "").await;
    client
        .create_branch(request(
            pb::CreateBranchRequest {
                name: BRANCH.into(),
                ..Default::default()
            },
            EXPERT,
        ))
        .await
        .unwrap();
    client
        .put_entity(on_navigation_branch(
            pb::PutEntityRequest {
                entity: Some(navigation_term(a.clone(), Some(b.clone()))),
                if_match: initial_a.etag,
                ..Default::default()
            },
            BRANCH,
        ))
        .await
        .unwrap();
    put(
        &mut client,
        navigation_term(b, Some(a.clone())),
        &initial_b.etag,
    )
    .await;
    let refused = client
        .update_branch(request(
            pb::UpdateBranchRequest {
                name: BRANCH.into(),
            },
            EXPERT,
        ))
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Code::InvalidArgument);
    assert!(
        refused.message().contains("broader-term cycle"),
        "{refused}"
    );
    for dry_run in [true, false] {
        let refused = client
            .merge_branch(request(
                pb::MergeBranchRequest {
                    name: BRANCH.into(),
                    dry_run,
                    ..Default::default()
                },
                EXPERT,
            ))
            .await
            .unwrap_err();
        assert_eq!(refused.code(), Code::InvalidArgument);
        assert!(
            refused.message().contains("broader-term cycle"),
            "{refused}"
        );
    }
    let entity = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Term as i32,
                id: Some(a),
            },
            EXPERT,
        ))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let Some(pb::entity::Kind::Term(baseline)) = entity.kind else {
        panic!("expected Term")
    };
    assert_eq!(baseline.broader_term, None);
}

fn selection(unreviewed: bool) -> pb::GlossarySelection {
    pb::GlossarySelection {
        namespaces: vec!["shop".into()],
        audience: "customer".into(),
        include_unreviewed: unreviewed,
    }
}

#[tokio::test]
async fn a_field_can_drift_while_the_review_receipt_stays_current() {
    use pb::{field_type, GlossaryBindingState as State, GlossaryReviewDisposition as Review};

    let mut client = client().await;
    let draft = candidate(&mut client, 1).await;
    let owner = |schema| pb::Entity {
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id("purchase-fields", 1)),
            schema: Some(schema),
            ..Default::default()
        })),
        ..Default::default()
    };
    let initial = trogon_atlas_core::schema::pack_fields(vec![pb::FieldSpec {
        name: "total".into(),
        r#type: Some(pb::FieldType {
            kind: Some(field_type::Kind::Int(field_type::IntType {})),
        }),
        ..Default::default()
    }]);
    let stored = put(&mut client, owner(initial), "").await;
    let binding = trogon_atlas_core::term_properties::bind(
        stored.entity.as_ref().unwrap(),
        pb::PropertyPath {
            segments: vec![pb::PropertySegment {
                name: "total".into(),
                repeated: false,
            }],
        },
        true,
        None,
    )
    .unwrap();
    let update = |mut entity: pb::Entity, property| {
        let Some(pb::entity::Kind::Term(term)) = &mut entity.kind else {
            panic!("expected Term")
        };
        term.properties = vec![property];
        entity
    };
    let term = Some(pb::TermRef {
        id: Some(id("purchase", 1)),
    });
    let review = |etag: &str, disposition: Review| {
        request(
            pb::ReviewGlossaryTermRequest {
                term: term.clone(),
                if_match: etag.into(),
                disposition: disposition as i32,
                reason: "Field carries the documented meaning".into(),
                ..Default::default()
            },
            "glossary-fixture-expert",
        )
    };
    let unpinned = pb::TermPropertyBinding {
        field_shape: None,
        ..binding.clone()
    };
    let draft = put(
        &mut client,
        update(draft.entity.unwrap(), unpinned),
        &draft.etag,
    )
    .await;
    let refused = client
        .review_glossary_term(review(&draft.etag, Review::Accepted))
        .await
        .unwrap_err();
    assert!(refused.message().contains("no shape pin"), "{refused}");
    let negative = client
        .review_glossary_term(review(&draft.etag, Review::NeedsChanges))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(negative.binding_health[0].state(), State::Unpinned);
    let pinned = put(
        &mut client,
        update(negative.entity.unwrap(), binding.clone()),
        &negative.etag,
    )
    .await;
    let accepted = client
        .review_glossary_term(review(&pinned.etag, Review::Accepted))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(accepted.binding_health[0].state(), State::Current);
    assert_eq!(accepted.binding_health[0].binding.as_ref(), Some(&binding));
    let read = || {
        request(
            pb::GetGlossaryTermRequest { term: term.clone() },
            "glossary-fixture-reader",
        )
    };
    let before = client
        .get_glossary_definition(read())
        .await
        .unwrap()
        .into_inner();
    let types = pb::TypeLibrary {
        id: Some(id("purchase.payload", 1)),
        files: vec![pb::ProtoSourceFile {
            path: "purchase/payload/value.proto".into(),
            content: r#"syntax = "proto3"; package purchase.payload;
                message Changed { string total = 1; }
                message Recursive { int32 total = 1; Recursive child = 2; }"#
                .into(),
        }],
        ..Default::default()
    };
    put(
        &mut client,
        pb::Entity {
            kind: Some(pb::entity::Kind::TypeLibrary(types)),
            ..Default::default()
        },
        "",
    )
    .await;
    let payload = |name| prost_types::Any {
        type_url: format!("type.googleapis.com/purchase.payload.{name}"),
        value: Vec::new(),
    };
    let changed = put(&mut client, owner(payload("Changed")), &stored.etag).await;
    let after = client
        .get_glossary_definition(read())
        .await
        .unwrap()
        .into_inner();
    assert_eq!(after.binding_health[0].state(), State::Stale);
    assert_ne!(after.snapshot_revision, before.snapshot_revision);
    let full = client.get_glossary_term(read()).await.unwrap().into_inner();
    assert_eq!(full.binding_health, after.binding_health);
    assert_eq!(full.entity, accepted.entity);
    assert!(full.entry.as_ref().unwrap().published);
    let reaccept = client
        .review_glossary_term(review(&full.etag, Review::Accepted))
        .await
        .unwrap_err();
    assert!(
        reaccept.message().contains("field_shape does not match"),
        "{reaccept}"
    );
    let successor = candidate(&mut client, 2).await;
    let corrected = pb::TermPropertyBinding {
        field_shape: Some(
            trogon_atlas_core::term_properties::field_shape(&pb::FieldSpec {
                name: "total".into(),
                r#type: Some(pb::FieldType {
                    kind: Some(field_type::Kind::String(field_type::StringType {})),
                }),
                ..Default::default()
            })
            .unwrap(),
        ),
        ..binding
    };
    let successor = put(
        &mut client,
        update(successor.entity.unwrap(), corrected),
        &successor.etag,
    )
    .await;
    let mut approve = review(&successor.etag, Review::Accepted);
    approve.get_mut().term = Some(pb::TermRef {
        id: Some(id("purchase", 2)),
    });
    let replacement = client
        .review_glossary_term(approve)
        .await
        .unwrap()
        .into_inner();
    assert_eq!(replacement.binding_health[0].state(), State::Current);
    let original = client.get_glossary_term(read()).await.unwrap().into_inner();
    assert_eq!(original.entity, accepted.entity);
    put(&mut client, owner(payload("Recursive")), &changed.etag).await;
    let unresolved = client.get_glossary_term(read()).await.unwrap().into_inner();
    assert!(unresolved.incomplete);
    assert_eq!(unresolved.binding_health[0].state(), State::Unevaluable);
    let refused = client
        .review_glossary_term(review(&full.etag, Review::Accepted))
        .await
        .unwrap_err();
    assert!(
        refused.message().contains("could not be resolved"),
        "{refused}"
    );
    client
        .review_glossary_term(review(&full.etag, Review::NeedsChanges))
        .await
        .unwrap();
}

#[tokio::test]
async fn reviewed_version_remains_published_while_a_newer_candidate_is_draft() {
    let mut client = client().await;
    let draft = candidate(&mut client, 1).await;
    let mut entity = draft.entity.unwrap();
    let Some(pb::entity::Kind::Term(term)) = &mut entity.kind else {
        panic!("fixture term");
    };
    let summary = "An accepted customer request.";
    term.summary = Some(summary.into());
    let draft = put(&mut client, entity, &draft.etag).await;
    let review = client
        .review_glossary_term(request(
            pb::ReviewGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(id("purchase", 1)),
                }),
                if_match: draft.etag,
                disposition: pb::GlossaryReviewDisposition::Accepted as i32,
                reason: "The fixture expert corrected and accepted this contextual definition."
                    .into(),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner();
    assert!(review.entry.unwrap().published);
    candidate(&mut client, 2).await;
    let listed = client
        .list_glossary_entries(request(
            pb::ListGlossaryEntriesRequest {
                selection: Some(selection(false)),
                ..Default::default()
            },
            "glossary-fixture-reader",
        ))
        .await
        .unwrap()
        .into_inner();
    assert!(!listed.incomplete);
    assert_eq!(listed.entries.len(), 1);
    assert_eq!(
        listed.entries[0]
            .term
            .as_ref()
            .unwrap()
            .id
            .as_ref()
            .unwrap()
            .version,
        1
    );
    assert_eq!(
        listed.entries[0].state,
        pb::GlossaryEntryState::Reviewed as i32
    );
    assert_eq!(listed.entries[0].summary.as_deref(), Some(summary));
    let mut entity = review.entity.unwrap();
    let Some(pb::entity::Kind::Term(term)) = &mut entity.kind else {
        panic!("reviewed term");
    };
    assert_eq!(term.summary.as_deref(), Some(summary));
    term.summary = Some("A customer request awaiting acceptance.".into());
    let edit = client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(entity),
                if_match: review.etag,
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await;
    let error = edit.unwrap_err();
    assert_eq!(error.code(), Code::FailedPrecondition);
    assert_eq!(
        error.message(),
        "published glossary meaning is immutable; create a new version"
    );
    let drafts = client
        .list_glossary_entries(request(
            pb::ListGlossaryEntriesRequest {
                selection: Some(selection(true)),
                ..Default::default()
            },
            "glossary-fixture-reader",
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(drafts.entries.len(), 2);
}

#[tokio::test]
async fn ordinary_native_writes_cannot_forge_an_expert_review() {
    let mut client = client().await;
    let draft = candidate(&mut client, 1).await;
    let mut entity = draft.entity.unwrap();
    let uid = entity.system.as_ref().unwrap().uid.clone();
    let Some(pb::entity::Kind::Term(term)) = &mut entity.kind else {
        panic!("term")
    };
    let digest = trogon_atlas_core::glossary::candidate_digest(term).unwrap();
    term.glossary.as_mut().unwrap().review = Some(pb::GlossaryReview {
        disposition: pb::GlossaryReviewDisposition::Accepted as i32,
        actor: "expert".into(),
        reviewed_at: "2026-11-12T00:00:00Z".into(),
        owner_uid: uid,
        reason: "forged fixture".into(),
        content_digest: Some(digest),
    });
    let result = client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(entity),
                if_match: draft.etag,
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await;
    assert_eq!(result.unwrap_err().code(), Code::InvalidArgument);
}

#[tokio::test]
async fn agent_credentials_cannot_record_user_review() {
    let mut client = client().await;
    let result = client
        .review_glossary_term(request(
            pb::ReviewGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(id("purchase", 1)),
                }),
                if_match: "not-current".into(),
                disposition: pb::GlossaryReviewDisposition::Accepted as i32,
                reason: "agent cannot assert expert identity".into(),
                ..Default::default()
            },
            "glossary-fixture-worker",
        ))
        .await;
    assert_eq!(result.unwrap_err().code(), Code::PermissionDenied);
}

#[tokio::test]
async fn generated_definition_requires_the_exact_retained_source_incarnation() {
    let mut client = client().await;
    let draft = candidate(&mut client, 1).await;
    let mut entity = draft.entity.unwrap();
    let Some(pb::entity::Kind::Term(term)) = &mut entity.kind else {
        panic!("term")
    };
    term.glossary.as_mut().unwrap().evidence[0].owner_uid =
        "019a0000-0000-7000-8000-000000000099".into();
    let result = client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(entity),
                if_match: draft.etag,
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await;
    assert_eq!(result.unwrap_err().code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "authenticated native glossary browser fixture, bounded to ten minutes"]
async fn glossary_native_fixture() {
    let (mut client, endpoint) = fixture_client().await;
    put(
        &mut client,
        pb::Entity {
            kind: Some(pb::entity::Kind::BoundedContext(pb::BoundedContext {
                id: Some(id("shop", 1)),
                title: "Shop".into(),
                doc: "Controlled glossary acceptance context.".into(),
                ..Default::default()
            })),
            ..Default::default()
        },
        "",
    )
    .await;
    let candidate = candidate(&mut client, 1).await;
    let mut with_period = candidate.entity.clone().unwrap();
    let Some(pb::entity::Kind::Term(term)) = &mut with_period.kind else {
        panic!("fixture term");
    };
    term.alternate_labels = vec!["Customer purchase".into()];
    let owner = put(
        &mut client,
        pb::Entity {
            kind: Some(pb::entity::Kind::Schema(pb::Schema {
                id: Some(id("purchase-fields", 1)),
                title: "Purchase fields".into(),
                fields: vec![pb::FieldSpec {
                    name: "total".into(),
                    r#type: Some(pb::FieldType {
                        kind: Some(pb::field_type::Kind::Int(pb::field_type::IntType {})),
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            })),
            ..Default::default()
        },
        "",
    )
    .await;
    let mut owner_entity = owner.entity.unwrap();
    term.properties.push(
        trogon_atlas_core::term_properties::bind(
            &owner_entity,
            pb::PropertyPath {
                segments: vec![pb::PropertySegment {
                    name: "total".into(),
                    repeated: false,
                }],
            },
            true,
            None,
        )
        .unwrap(),
    );
    term.glossary.as_mut().unwrap().usage_period = Some(pb::GlossaryUsagePeriod {
        valid_from: Some(pb::CalendarDate {
            value: "2026-11-01".into(),
        }),
        valid_until: Some(pb::CalendarDate {
            value: "2026-12-01".into(),
        }),
    });
    let candidate = put(&mut client, with_period, &candidate.etag).await;
    let published = client
        .review_glossary_term(request(
            pb::ReviewGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(id("purchase", 1)),
                }),
                if_match: candidate.etag,
                disposition: pb::GlossaryReviewDisposition::Accepted as i32,
                reason: "Controlled expert fixture review.".into(),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner();
    let mut draft = published.entity.clone().unwrap();
    if let Some(pb::entity::Kind::Term(term)) = &mut draft.kind {
        term.id = Some(id("purchase", 2));
        term.doc = "Proposed definition awaiting expert correction.".into();
        term.glossary.as_mut().unwrap().review = None;
    }
    draft.system = None;
    put(&mut client, draft, "").await;
    let source = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(id("source", 1)),
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner();
    let mut stale_source = source.entity.unwrap();
    stale_source.system = None;
    if let Some(pb::entity::Kind::Document(document)) = &mut stale_source.kind {
        document.id = Some(id("stale-source", 1));
        for subject in &mut document.subjects {
            subject.connection_id = None;
        }
    }
    let stale_source = put(&mut client, stale_source, "").await;
    let mut stale = published.entity.unwrap();
    stale.system = None;
    if let Some(pb::entity::Kind::Term(term)) = &mut stale.kind {
        term.id = Some(id("stale", 1));
        term.title = "Archived purchase".into();
        term.alternate_labels = vec!["Historical purchase".into()];
        term.broader_term = Some(pb::TermRef {
            id: Some(id("purchase", 1)),
        });
        term.glossary.as_mut().unwrap().review = None;
        let evidence = &mut term.glossary.as_mut().unwrap().evidence[0];
        evidence.document = Some(pb::DocumentRef {
            id: Some(id("stale-source", 1)),
        });
        evidence.owner_uid = stale_source
            .entity
            .as_ref()
            .unwrap()
            .system
            .as_ref()
            .unwrap()
            .uid
            .clone();
    }
    let stale = put(&mut client, stale, "").await;
    client
        .review_glossary_term(request(
            pb::ReviewGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(id("stale", 1)),
                }),
                if_match: stale.etag,
                disposition: pb::GlossaryReviewDisposition::Accepted as i32,
                reason: "Controlled review before source changes.".into(),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap();
    let mut changed = stale_source.entity.unwrap();
    if let Some(pb::entity::Kind::Document(document)) = &mut changed.kind {
        let content = "This source has changed since expert review.";
        document.body = Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            content: content.into(),
            media_type: Some(pb::MediaType {
                value: "text/plain".into(),
            }),
            digest: Some(trogon_atlas_core::specification::content_digest(content)),
        }));
    }
    put(&mut client, changed, &stale_source.etag).await;
    if let Some(pb::entity::Kind::Schema(schema)) = &mut owner_entity.kind {
        schema.fields[0].optional = true;
    }
    put(&mut client, owner_entity, &owner.etag).await;
    let receipt = serde_json::json!({
        "grpc_endpoint": endpoint,
        "namespace": "shop",
        "published": {"namespace":"shop", "slug":"purchase", "version":"1"},
        "draft": {"namespace":"shop", "slug":"purchase", "version":"2"},
        "stale": {"namespace":"shop", "slug":"stale", "version":"1"}
    });
    let path = std::env::var("ATLAS_BROWSER_FIXTURE_FILE").expect("fixture receipt path required");
    std::fs::write(path, serde_json::to_vec_pretty(&receipt).unwrap()).unwrap();
    tokio::select! {
        () = tokio::time::sleep(std::time::Duration::from_secs(600)) => {},
        result = tokio::signal::ctrl_c() => result.unwrap(),
    }
}

async fn reviewed(client: &mut Client) -> pb::GetGlossaryTermResponse {
    let draft = candidate(client, 1).await;
    client
        .review_glossary_term(request(
            pb::ReviewGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(id("purchase", 1)),
                }),
                if_match: draft.etag,
                disposition: pb::GlossaryReviewDisposition::Accepted as i32,
                reason: "Controlled expert review.".into(),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner()
}

#[tokio::test]
async fn refresh_detects_a_new_selected_source_version_without_destroying_old_publication() {
    let mut client = client().await;
    reviewed(&mut client).await;
    let current = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(id("source", 1)),
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner();
    let mut next = current.entity.unwrap();
    next.system = None;
    if let Some(pb::entity::Kind::Document(document)) = &mut next.kind {
        document.id = Some(id("source", 2));
        for subject in &mut document.subjects {
            subject.connection_id = None;
        }
    }
    put(&mut client, next, "").await;
    let refreshed = client
        .inspect_glossary_refresh(request(
            pb::InspectGlossaryRefreshRequest {
                selection: Some(selection(false)),
                documents: vec![pb::DocumentRef {
                    id: Some(id("source", 2)),
                }],
                generation_revision: "fixture/prompt-v1".into(),
            },
            "glossary-fixture-reader",
        ))
        .await
        .unwrap()
        .into_inner();
    assert!(!refreshed.incomplete);
    assert_eq!(refreshed.observations.len(), 1);
    assert_eq!(
        refreshed.observations[0].evidence[0].state,
        pb::GlossaryEvidenceState::Changed as i32
    );
    assert_eq!(
        refreshed.observations[0].entry.as_ref().unwrap().state,
        pb::GlossaryEntryState::SourceChanged as i32
    );
    assert!(refreshed.observations[0].entry.as_ref().unwrap().published);
    let old = client
        .get_glossary_term(request(
            pb::GetGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(id("purchase", 1)),
                }),
            },
            "glossary-fixture-reader",
        ))
        .await
        .unwrap()
        .into_inner();
    assert!(old.entry.unwrap().published);
    assert_eq!(
        old.evidence[0].state,
        pb::GlossaryEvidenceState::Current as i32
    );
}

#[tokio::test]
async fn source_projection_refuses_oversized_json_instead_of_breaking_connected_clients() {
    let mut client = client().await;
    candidate(&mut client, 1).await;
    let current = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(id("source", 1)),
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let mut references = Vec::new();
    for index in 0..10 {
        let source_id = id(&format!("escaped-source-{index}"), 1);
        let mut source = current.clone();
        source.system = None;
        if let Some(pb::entity::Kind::Document(document)) = &mut source.kind {
            document.id = Some(source_id.clone());
            for subject in &mut document.subjects {
                subject.connection_id = None;
            }
            let content = "\0".repeat(60_000);
            document.body = Some(pb::document::Body::Retained(pb::RetainedDocumentText {
                digest: Some(trogon_atlas_core::specification::content_digest(&content)),
                content,
                media_type: Some(pb::MediaType {
                    value: "text/plain".into(),
                }),
            }));
        }
        put(&mut client, source, "").await;
        references.push(pb::DocumentRef {
            id: Some(source_id),
        });
    }
    let result = client
        .inspect_glossary_sources(request(
            pb::InspectGlossarySourcesRequest {
                documents: references,
            },
            "glossary-fixture-reader",
        ))
        .await;
    match result {
        Err(error) => assert_eq!(error.code(), Code::ResourceExhausted),
        Ok(_) => panic!("oversized JSON source projection must refuse before transport"),
    }
}

#[tokio::test]
async fn oversized_review_is_refused_before_any_publication_is_applied() {
    let mut client = client().await;
    let draft = candidate(&mut client, 1).await;
    let source = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(id("source", 1)),
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner();
    let content = "\0".repeat(60_000);
    let mut source_entity = source.entity.unwrap();
    source_entity.system = None;
    if let Some(pb::entity::Kind::Document(document)) = &mut source_entity.kind {
        document.id = Some(id("large-source", 1));
        for subject in &mut document.subjects {
            subject.connection_id = None;
        }
        document.body = Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            digest: Some(trogon_atlas_core::specification::content_digest(&content)),
            content: content.clone(),
            media_type: Some(pb::MediaType {
                value: "text/plain".into(),
            }),
        }));
    }
    let retained = put(&mut client, source_entity, "").await.entity.unwrap();
    let mut entity = draft.entity.unwrap();
    entity.system = None;
    if let Some(pb::entity::Kind::Term(term)) = &mut entity.kind {
        term.id = Some(id("oversized-review", 1));
        let glossary = term.glossary.as_mut().unwrap();
        glossary.evidence = (0..32)
            .map(|index| pb::GlossaryEvidence {
                document: Some(pb::DocumentRef {
                    id: Some(id("large-source", 1)),
                }),
                owner_uid: retained.system.as_ref().unwrap().uid.clone(),
                content_digest: Some(trogon_atlas_core::specification::content_digest(&content)),
                locator: format!("declared-passage:{index}"),
                quote: "\0".repeat(16_000),
            })
            .collect();
    }
    let candidate = put(&mut client, entity, "").await;
    let result = client
        .review_glossary_term(request(
            pb::ReviewGlossaryTermRequest {
                term: Some(pb::TermRef {
                    id: Some(id("oversized-review", 1)),
                }),
                if_match: candidate.etag.clone(),
                disposition: pb::GlossaryReviewDisposition::Accepted as i32,
                reason: "Must not persist an uninspectable publication.".into(),
                ..Default::default()
            },
            "glossary-fixture-expert",
        ))
        .await;
    match result {
        Err(error) => assert_eq!(error.code(), Code::ResourceExhausted),
        Ok(_) => panic!("an oversized review response must be refused before mutation"),
    }
    let after = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Term as i32,
                id: Some(id("oversized-review", 1)),
            },
            "glossary-fixture-expert",
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(after.etag, candidate.etag);
    let Some(pb::entity::Kind::Term(term)) = after.entity.unwrap().kind else {
        panic!("term")
    };
    assert!(term.glossary.unwrap().review.is_none());
}
