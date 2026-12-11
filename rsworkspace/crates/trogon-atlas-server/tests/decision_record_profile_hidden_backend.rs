#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use pb::{
    event_model_service_client::EventModelServiceClient,
    event_model_service_server::EventModelServiceServer,
};
use prost::Message;
use tokio::net::TcpListener;
use tonic::{service::interceptor::InterceptedService, transport::Channel, Code, Request};
use trogon_atlas_proto as pb;
use trogon_atlas_server::{
    auth::{AuthzLayer, BearerAuth, TokenRegistry},
    metrics::ServerMetrics,
    service::EventModelServiceImpl,
};

const ADMIN: &str = "record-admin";
const LIMITED: &str = "record-limited";
const RECORD: &str = "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation";
type Client = EventModelServiceClient<Channel>;

fn request<T>(body: T, token: &str) -> Request<T> {
    let mut req = Request::new(body);
    req.metadata_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    req
}

async fn client() -> Client {
    let service = EventModelServiceImpl::try_new(
        Arc::new(trogon_atlas_testsupport::shared().await.store().await),
        ServerMetrics::default(),
    )
    .unwrap()
    .with_snapshot_cap(0);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let registry = TokenRegistry::from_file_contents(
        toml::from_str(&format!(
            r#"
[principals.admin]
role = "admin"
tokens = ["{ADMIN}"]
[principals.limited]
role = "writer"
parent = "visible"
tokens = ["{LIMITED}"]
"#
        ))
        .unwrap(),
    )
    .unwrap();
    let grpc = InterceptedService::new(
        tower::ServiceBuilder::new()
            .layer(AuthzLayer)
            .service(EventModelServiceServer::new(service)),
        BearerAuth::new(Arc::new(registry)),
    );
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    Client::connect(format!("http://{addr}")).await.unwrap()
}

async fn namespace(client: &mut Client, name: &str, parent: &str) -> String {
    client
        .register_namespace(request(
            pb::RegisterNamespaceRequest {
                name: name.into(),
                parent: parent.into(),
            },
            ADMIN,
        ))
        .await
        .unwrap()
        .into_inner()
        .namespace
        .unwrap()
        .id
}

fn id(namespace: &str, slug: &str) -> pb::Id {
    pb::Id {
        namespace: namespace.into(),
        slug: slug.into(),
        version: 1,
    }
}

fn entity(kind: pb::entity::Kind) -> pb::Entity {
    pb::Entity {
        kind: Some(kind),
        ..Default::default()
    }
}

fn text(value: &str) -> pb::CatalogText {
    pb::CatalogText {
        value: value.into(),
    }
}

fn title(value: &str) -> pb::CatalogTitle {
    pb::CatalogTitle {
        value: value.into(),
    }
}

fn subject(target: &pb::Id) -> pb::CatalogSubject {
    pb::CatalogSubject {
        selection: Some(pb::catalog_subject::Selection::Entity(pb::EntityRef {
            kind: pb::EntityKind::ReadModel as i32,
            id: Some(target.clone()),
        })),
    }
}

fn read_model(target: &pb::Id) -> pb::Entity {
    entity(pb::entity::Kind::ReadModel(pb::ReadModel {
        id: Some(target.clone()),
        title: "Subject".into(),
        ..Default::default()
    }))
}

fn document(doc_id: &pb::Id, target: &pb::Id) -> pb::Entity {
    let content = "# Record\n";
    entity(pb::entity::Kind::Document(pb::Document {
        id: Some(doc_id.clone()),
        title: Some(title(&doc_id.slug)),
        subjects: vec![pb::SubjectAssociation {
            subject: Some(subject(target)),
            ..Default::default()
        }],
        body: Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            media_type: Some(pb::MediaType {
                value: "text/markdown".into(),
            }),
            content: content.into(),
            digest: Some(trogon_atlas_core::specification::content_digest(content)),
        })),
        ..Default::default()
    }))
}

fn decision(decision_id: &pb::Id, target: &pb::Id, source: &pb::Id) -> pb::Entity {
    let option = pb::LocalValueId {
        value: uuid::Uuid::now_v7().to_string(),
    };
    entity(pb::entity::Kind::Decision(pb::Decision {
        id: Some(decision_id.clone()),
        title: Some(title("Private decision title")),
        subjects: vec![pb::SubjectAssociation {
            subject: Some(subject(target)),
            ..Default::default()
        }],
        status: pb::DecisionStatus::Proposed as i32,
        context: Some(text("Choose")),
        rationale: Some(text("Because")),
        options: vec![pb::DecisionOption {
            option_id: Some(option),
            title: Some(title("Only")),
            description: Some(text("The option")),
        }],
        metadata: vec![prost_types::Any {
            type_url: RECORD.into(),
            value: pb::RecordAnnotation {
                log: Some(pb::LogName {
                    value: "platform".into(),
                }),
                record_id: Some(pb::RecordId {
                    value: "0042".into(),
                }),
                source: Some(pb::RecordSource {
                    document: Some(pb::DocumentRef {
                        id: Some(source.clone()),
                    }),
                    digest: Some(pb::Sha256Digest {
                        value: "a".repeat(64),
                    }),
                }),
                ..Default::default()
            }
            .encode_to_vec(),
        }],
        documents: vec![pb::SupportingDocument {
            document: Some(pb::DocumentSelection {
                selection: Some(pb::document_selection::Selection::Document(
                    pb::DocumentRef {
                        id: Some(source.clone()),
                    },
                )),
            }),
            ..Default::default()
        }],
        ..Default::default()
    }))
}

async fn put(
    client: &mut Client,
    token: &str,
    value: pb::Entity,
) -> Result<pb::PutEntityResponse, tonic::Status> {
    client
        .put_entity(request(
            pb::PutEntityRequest {
                entity: Some(value),
                ..Default::default()
            },
            token,
        ))
        .await
        .map(tonic::Response::into_inner)
}

async fn relinked(client: &mut Client, source: &pb::Id) -> pb::Entity {
    let mut stored = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(source.clone()),
            },
            ADMIN,
        ))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let Some(pb::entity::Kind::Document(document)) = &mut stored.kind else {
        panic!("Document");
    };
    document.body = Some(pb::document::Body::Link(pb::ExternalDocumentLink {
        value: "https://example.test/record".into(),
    }));
    stored
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_decision_still_blocks_relinking_its_source_and_stays_unnamed() {
    let mut client = client().await;
    let visible = namespace(&mut client, "record-visible", "visible").await;
    let hidden = namespace(&mut client, "record-private", "hidden").await;
    let target = id(&visible, "subject");
    let source = id(&visible, "source-note");
    let holder = id(&hidden, "private-holder");
    put(&mut client, ADMIN, read_model(&target)).await.unwrap();
    put(&mut client, ADMIN, document(&source, &target))
        .await
        .unwrap();
    put(&mut client, ADMIN, decision(&holder, &target, &source))
        .await
        .unwrap();

    let invisible = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Decision as i32,
                id: Some(holder.clone()),
            },
            LIMITED,
        ))
        .await
        .unwrap_err();
    assert_eq!(invisible.code(), Code::NotFound, "{invisible}");

    let relink = relinked(&mut client, &source).await;
    let rejected = put(&mut client, LIMITED, relink.clone()).await.unwrap_err();
    assert_eq!(rejected.code(), Code::InvalidArgument, "{rejected}");
    assert_eq!(
        rejected.message(),
        "Record source Document must have a retained body"
    );
    let revealed = format!("{rejected:?}");
    for private in [
        "private-holder",
        "record-private",
        "Private decision title",
        "0042",
        "platform",
    ] {
        assert!(!revealed.contains(private), "{private}: {revealed}");
    }
    let stored = client
        .get_entity(request(
            pb::GetEntityRequest {
                kind: pb::EntityKind::Document as i32,
                id: Some(source.clone()),
            },
            ADMIN,
        ))
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let Some(pb::entity::Kind::Document(stored)) = stored.kind else {
        panic!("Document");
    };
    assert!(matches!(stored.body, Some(pb::document::Body::Retained(_))));

    client
        .delete_entity(request(
            pb::DeleteEntityRequest {
                kind: pb::EntityKind::Decision as i32,
                id: Some(holder),
                mode: pb::delete_entity_request::Mode::Force as i32,
                ..Default::default()
            },
            ADMIN,
        ))
        .await
        .unwrap();
    put(&mut client, LIMITED, relink).await.unwrap();
}
