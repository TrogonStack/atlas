#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use rmcp::ServiceExt;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_proto::event_model_service_server::EventModelServiceServer;
use trogon_atlas_server::{metrics::ServerMetrics, service::EventModelServiceImpl};

use crate::support;

type McpClient = rmcp::service::RunningService<rmcp::RoleClient, ()>;

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let service =
        EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(EventModelServiceServer::new(service))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

async fn start_client() -> McpClient {
    let endpoint = start_server().await;
    let server = support::mcp_server(&endpoint, None);
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    let (service, client) = tokio::join!(
        server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    std::mem::forget(service.unwrap());
    client.unwrap()
}

async fn call(
    client: &McpClient,
    tool: &'static str,
    arguments: Value,
) -> rmcp::model::CallToolResult {
    client
        .call_tool(
            rmcp::model::CallToolRequestParams::new(tool)
                .with_arguments(arguments.as_object().unwrap().clone()),
        )
        .await
        .unwrap()
}

fn body(result: &rmcp::model::CallToolResult) -> Value {
    serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap()
}

const MANIFESTS: &str = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Enumeration
metadata: { namespace: mcp-enums, name: order-status }
spec:
  title: Order status
  values: [open, closed]
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Schema
metadata: { namespace: mcp-enums, name: order }
spec:
  title: Order
  fields:
    - name: status
      type: { enumeration: { ref: order-status } }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: mcp-enums, name: checkout }
spec:
  title: Checkout
  members:
    - kind: schema
      id: order
    - kind: enumeration
      id: order-status
";

#[tokio::test(flavor = "multi_thread")]
async fn mcp_authors_enumerations_and_sees_enum_refs() {
    let client = start_client().await;
    let applied = call(
        &client,
        "apply_manifests",
        json!({"manifests_yaml": MANIFESTS}),
    )
    .await;
    assert!(!applied.is_error.unwrap_or(false), "{applied:?}");

    let kinds = call(&client, "list_entity_kinds", json!({"json": true})).await;
    let kinds_text = body(&kinds).to_string();
    assert!(
        kinds_text.contains("enumeration") || kinds_text.contains("ENUMERATION"),
        "{kinds_text}"
    );

    let schema = call(&client, "get_entity_schema", json!({"kind": "enumeration"})).await;
    assert!(!schema.is_error.unwrap_or(false), "{schema:?}");
    let schema_text = body(&schema).to_string();
    assert!(schema_text.contains("values"), "{schema_text}");

    let fetched = call(
        &client,
        "get_entity",
        json!({"kind":"enumeration","namespace":"mcp-enums","slug":"order-status","version":1}),
    )
    .await;
    assert!(!fetched.is_error.unwrap_or(false), "{fetched:?}");
    let entity = {
        use base64::Engine as _;
        use prost::Message as _;
        let raw = base64::engine::general_purpose::STANDARD
            .decode(body(&fetched)["binpb_base64"].as_str().unwrap())
            .unwrap();
        trogon_atlas_proto::GetEntityResponse::decode(raw.as_slice())
            .unwrap()
            .entity
            .unwrap()
    };
    let Some(trogon_atlas_proto::entity::Kind::Enumeration(enumeration)) = entity.kind else {
        panic!("expected enumeration");
    };
    assert_eq!(enumeration.values, ["open", "closed"]);

    let incoming = call(
        &client,
        "get_incoming_references",
        json!({
            "kind":"enumeration",
            "namespace":"mcp-enums",
            "slug":"order-status",
            "version":1,
            "json": true
        }),
    )
    .await;
    assert!(!incoming.is_error.unwrap_or(false), "{incoming:?}");
    let incoming_text = body(&incoming).to_string();
    assert!(
        incoming_text.contains("enumeration.ref") || incoming_text.contains("order"),
        "{incoming_text}"
    );

    let validated = call(
        &client,
        "validate_event_model",
        json!({"namespace":"mcp-enums","slug":"checkout","version":1,"json": true}),
    )
    .await;
    assert!(!validated.is_error.unwrap_or(false), "{validated:?}");
    let validated_text = body(&validated).to_string();
    assert!(
        !validated_text.contains("ENUM_REF_MISSING"),
        "{validated_text}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_validate_reports_a_missing_enumeration() {
    let client = start_client().await;
    let applied = call(
        &client,
        "apply_manifests",
        json!({"manifests_yaml": r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Schema
metadata: { namespace: mcp-enums-missing, name: order }
spec:
  title: Order
  fields:
    - name: status
      type: { enumeration: { ref: ghost } }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: mcp-enums-missing, name: checkout }
spec:
  title: Checkout
  members:
    - kind: schema
      id: order
"}),
    )
    .await;
    assert!(!applied.is_error.unwrap_or(false), "{applied:?}");
    let validated = call(
        &client,
        "validate_event_model",
        json!({"namespace":"mcp-enums-missing","slug":"checkout","version":1,"json": true}),
    )
    .await;
    let text = body(&validated).to_string();
    assert!(
        text.contains("ENUM_REF_MISSING") || text.contains("DANGLING_REF"),
        "{text}"
    );
}
