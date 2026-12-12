//! In-process gRPC tests for `GetReferenceHistory`: when a referrer started
//! and stopped pointing at a target.
//!
//! Same harness as `entity_history.rs`: a real tonic server over the shared
//! ephemeral JetStream store. Each test writes into its own namespace.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use tokio::net::TcpListener;
use tonic::{metadata::MetadataValue, transport::Channel, Code};
use trogon_atlas_proto as pb;
use trogon_atlas_proto::{
    event_model_service_client::EventModelServiceClient,
    event_model_service_server::EventModelServiceServer, field_type,
};
use trogon_atlas_server::{metrics::ServerMetrics, service::EventModelServiceImpl};

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let svc = EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();
    let grpc = EventModelServiceServer::new(svc);
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

async fn client(endpoint: &str) -> EventModelServiceClient<Channel> {
    EventModelServiceClient::connect(endpoint.to_string())
        .await
        .unwrap()
}

fn id(ns: &str, slug: &str) -> pb::Id {
    pb::Id {
        namespace: ns.into(),
        slug: slug.into(),
        version: 1,
    }
}

fn schema_ref_field(name: &str, target: pb::Id) -> pb::FieldSpec {
    pb::FieldSpec {
        name: name.into(),
        r#type: Some(pb::FieldType {
            kind: Some(field_type::Kind::Ref(field_type::RefType {
                r#ref: Some(pb::TypeRef {
                    r#ref: Some(pb::type_ref::Ref::Schema(pb::SchemaRef {
                        id: Some(target),
                    })),
                }),
            })),
        }),
        ..Default::default()
    }
}

fn string_field(name: &str) -> pb::FieldSpec {
    pb::FieldSpec {
        name: name.into(),
        r#type: Some(pb::FieldType {
            kind: Some(field_type::Kind::String(field_type::StringType {})),
        }),
        ..Default::default()
    }
}

fn schema(ns: &str, slug: &str, fields: Vec<pb::FieldSpec>) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::Schema(pb::Schema {
            id: Some(id(ns, slug)),
            title: slug.into(),
            fields,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn put_req(entity: pb::Entity) -> pb::PutEntityRequest {
    pb::PutEntityRequest {
        entity: Some(entity),
        force: true,
        ..Default::default()
    }
}

fn target(ns: &str, slug: &str) -> pb::EntityRef {
    pb::EntityRef {
        kind: pb::EntityKind::Schema as i32,
        id: Some(id(ns, slug)),
    }
}

fn as_author<T>(body: T, name: &str) -> tonic::Request<T> {
    let mut req = tonic::Request::new(body);
    req.metadata_mut().insert(
        "x-trogon-atlas-author-name",
        MetadataValue::try_from(name).unwrap(),
    );
    req
}

fn on_branch<T>(mut req: tonic::Request<T>, branch: &str) -> tonic::Request<T> {
    req.metadata_mut().insert(
        "x-trogon-atlas-branch",
        MetadataValue::try_from(branch).unwrap(),
    );
    req
}

async fn history(
    c: &mut EventModelServiceClient<Channel>,
    ns: &str,
    slug: &str,
) -> pb::GetReferenceHistoryResponse {
    c.get_reference_history(pb::GetReferenceHistoryRequest {
        target: Some(target(ns, slug)),
        scope: Some(pb::get_reference_history_request::Scope::Namespace(
            ns.into(),
        )),
        page_token: String::new(),
        page_size: 50,
    })
    .await
    .unwrap()
    .into_inner()
}

/// A field ref is added, then removed. The timeline is newest first:
/// REFERENCE_REMOVED, then REFERENCE_ADDED, each naming the referrer,
/// field path, changeset, time and author.
#[tokio::test(flavor = "multi_thread")]
async fn add_then_remove_a_reference() {
    let endpoint = start_server().await;
    let mut c = client(&endpoint).await;
    let ns = "refhist-add-remove";

    c.put_entity(as_author(
        put_req(schema(ns, "product", vec![string_field("sku")])),
        "alice",
    ))
    .await
    .unwrap();
    c.put_entity(as_author(
        put_req(schema(
            ns,
            "order",
            vec![schema_ref_field("product", id(ns, "product"))],
        )),
        "alice",
    ))
    .await
    .unwrap();
    c.put_entity(as_author(
        put_req(schema(ns, "order", vec![string_field("note")])),
        "bob",
    ))
    .await
    .unwrap();

    let page = history(&mut c, ns, "product").await;
    assert_eq!(page.events.len(), 2, "one add and one remove: {page:?}");
    assert_eq!(page.next_page_token, "");

    let removed = &page.events[0];
    assert_eq!(
        removed.kind,
        pb::reference_change_event::Kind::ReferenceRemoved as i32
    );
    assert_eq!(removed.field_path, "fields[0].ref");
    assert_eq!(removed.author, "bob");
    assert_ne!(removed.changeset_id, "");
    assert_ne!(removed.at, "");
    let referrer = removed.referrer.as_ref().unwrap();
    assert_eq!(referrer.kind, pb::EntityKind::Schema as i32);
    assert_eq!(referrer.id.as_ref().unwrap().slug, "order");

    let added = &page.events[1];
    assert_eq!(
        added.kind,
        pb::reference_change_event::Kind::ReferenceAdded as i32
    );
    assert_eq!(added.field_path, "fields[0].ref");
    assert_eq!(added.author, "alice");
    assert!(removed.changeset_id > added.changeset_id);
}

#[tokio::test(flavor = "multi_thread")]
async fn pages_one_event_at_a_time() {
    let endpoint = start_server().await;
    let mut c = client(&endpoint).await;
    let ns = "refhist-page";

    c.put_entity(put_req(schema(ns, "product", vec![string_field("sku")])))
        .await
        .unwrap();
    c.put_entity(put_req(schema(
        ns,
        "order",
        vec![schema_ref_field("product", id(ns, "product"))],
    )))
    .await
    .unwrap();
    c.put_entity(put_req(schema(ns, "order", vec![string_field("note")])))
        .await
        .unwrap();

    let first = c
        .get_reference_history(pb::GetReferenceHistoryRequest {
            target: Some(target(ns, "product")),
            scope: Some(pb::get_reference_history_request::Scope::Namespace(
                ns.into(),
            )),
            page_token: String::new(),
            page_size: 1,
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(first.events.len(), 1);
    assert_eq!(
        first.events[0].kind,
        pb::reference_change_event::Kind::ReferenceRemoved as i32
    );
    assert_ne!(first.next_page_token, "");

    let second = c
        .get_reference_history(pb::GetReferenceHistoryRequest {
            target: Some(target(ns, "product")),
            scope: Some(pb::get_reference_history_request::Scope::Namespace(
                ns.into(),
            )),
            page_token: first.next_page_token,
            page_size: 1,
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(second.events.len(), 1);
    assert_eq!(
        second.events[0].kind,
        pb::reference_change_event::Kind::ReferenceAdded as i32
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn namespace_scope_ignores_referrers_elsewhere() {
    let endpoint = start_server().await;
    let mut c = client(&endpoint).await;
    let ns = "refhist-scope";
    let other = "refhist-scope-other";

    c.put_entity(put_req(schema(ns, "product", vec![string_field("sku")])))
        .await
        .unwrap();
    c.put_entity(put_req(schema(
        other,
        "order",
        vec![schema_ref_field("product", id(ns, "product"))],
    )))
    .await
    .unwrap();

    let page = history(&mut c, ns, "product").await;
    assert_eq!(
        page.events,
        [] as [pb::ReferenceChangeEvent; 0],
        "a referrer outside the scoped namespace must not appear: {page:?}"
    );

    let other_page = c
        .get_reference_history(pb::GetReferenceHistoryRequest {
            target: Some(target(ns, "product")),
            scope: Some(pb::get_reference_history_request::Scope::Namespace(
                other.into(),
            )),
            page_token: String::new(),
            page_size: 50,
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(other_page.events.len(), 1);
    assert_eq!(
        other_page.events[0].kind,
        pb::reference_change_event::Kind::ReferenceAdded as i32
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn branch_header_and_missing_scope_are_rejected() {
    let endpoint = start_server().await;
    let mut c = client(&endpoint).await;
    let ns = "refhist-reject";

    let missing = c
        .get_reference_history(pb::GetReferenceHistoryRequest {
            target: Some(target(ns, "product")),
            scope: None,
            page_token: String::new(),
            page_size: 10,
        })
        .await
        .unwrap_err();
    assert_eq!(missing.code(), Code::InvalidArgument);

    c.create_branch(pb::CreateBranchRequest {
        name: "refhist-branch".into(),
        ..Default::default()
    })
    .await
    .unwrap();
    let branched = c
        .get_reference_history(on_branch(
            tonic::Request::new(pb::GetReferenceHistoryRequest {
                target: Some(target(ns, "product")),
                scope: Some(pb::get_reference_history_request::Scope::Namespace(
                    ns.into(),
                )),
                page_token: String::new(),
                page_size: 10,
            }),
            "refhist-branch",
        ))
        .await
        .unwrap_err();
    assert_eq!(branched.code(), Code::InvalidArgument);
}
