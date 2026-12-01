#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    sync::{atomic::AtomicI64, Arc},
    time::Duration,
};

use rmcp::{
    model::CallToolRequestParams,
    transport::{
        streamable_http_client::StreamableHttpClientTransportConfig, StreamableHttpClientTransport,
    },
    ServiceExt,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_proto::event_model_service_server::EventModelServiceServer;
use trogon_atlas_server::{
    auth::{BearerAuth, TokenRegistry},
    mcp::{data_plane, mcp_router},
    metrics::ServerMetrics,
    service::EventModelServiceImpl,
    telemetry::{InflightLayer, RpcMetricsLayer},
};

const WRITER: &str = "term-property-writer-fixture";
const READER: &str = "term-property-reader-fixture";
type McpClient = rmcp::service::RunningService<rmcp::RoleClient, ()>;

async fn serve() -> String {
    let registry = TokenRegistry::from_file_contents(
        serde_json::from_value(json!({"principals": {
            "writer": {"role": "writer", "tokens": [WRITER]},
            "reader": {"role": "reader", "tokens": [READER]}
        }}))
        .unwrap(),
    )
    .unwrap();
    let service = EventModelServiceImpl::try_new(
        Arc::new(trogon_atlas_testsupport::shared().await.store().await),
        ServerMetrics::default(),
    )
    .unwrap();
    let (drain, _) = tokio::sync::watch::channel(0i64);
    let app = mcp_router(
        data_plane(
            EventModelServiceServer::new(service),
            BearerAuth::new(registry),
        ),
        RpcMetricsLayer::new(ServerMetrics::default()),
        InflightLayer::new(Arc::new(AtomicI64::new(0)), Arc::new(drain)),
        Some(Duration::from_secs(30)),
        36 * 1024 * 1024,
        "127.0.0.1".parse().unwrap(),
        None,
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}/mcp")
}

async fn connect(uri: &str, token: &str) -> McpClient {
    ().serve(StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(uri.to_owned()).auth_header(token),
    ))
    .await
    .unwrap()
}

async fn attempt(client: &McpClient, name: &'static str, arguments: Value) -> (bool, String) {
    let result = client
        .call_tool(
            CallToolRequestParams::new(name).with_arguments(arguments.as_object().unwrap().clone()),
        )
        .await;
    match result {
        Ok(result) => (
            result.is_error.unwrap_or(false),
            result
                .content
                .first()
                .and_then(|content| content.as_text())
                .map(|text| text.text.clone())
                .unwrap_or_default(),
        ),
        Err(error) => (true, format!("{error:?}")),
    }
}

async fn call(client: &McpClient, name: &'static str, arguments: Value) -> Value {
    let (failed, text) = attempt(client, name, arguments).await;
    assert!(!failed, "{name}: {text}");
    serde_json::from_str(&text).unwrap()
}

fn id(slug: &str) -> Value {
    json!({"namespace": "orders-language", "slug": slug, "version": "1"})
}

fn total(kind: &Value) -> Value {
    json!({"name": "total", "type": kind})
}

async fn put(client: &McpClient, entity: Value, if_match: Option<&str>) -> (bool, String) {
    let mut args = json!({"entity_json": entity});
    match if_match {
        Some(etag) => args["if_match"] = json!(etag),
        None => args["create_only"] = json!(true),
    }
    attempt(client, "put_entity_json", args).await
}

async fn get(client: &McpClient, kind: &str, slug: &str) -> Value {
    call(
        client,
        "get_entity_json",
        json!({"kind": kind, "namespace": "orders-language", "slug": slug, "version": 1}),
    )
    .await
}

async fn property_findings(client: &McpClient) -> Vec<Value> {
    let report = call(
        client,
        "validate_event_model",
        json!({"namespace": "orders-language", "slug": "model", "version": 1, "json": true}),
    )
    .await;
    let report: Value = serde_json::from_str(report["json"].as_str().unwrap()).unwrap();
    report["issues"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|issue| {
            issue["code"]
                .as_str()
                .is_some_and(|code| code.starts_with("TERM_PROPERTY_"))
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn prepared_bindings_round_trip_and_report_shape_drift() {
    let uri = serve().await;
    let writer = connect(&uri, WRITER).await;
    let reader = connect(&uri, READER).await;
    let tools = reader.list_all_tools().await.unwrap();
    assert!(tools
        .iter()
        .any(|tool| tool.name == "prepare_term_property_binding"));

    let (failed, text) = put(
        &writer,
        json!({"schema": {"id": id("order"), "title": "Order", "fields": [total(&json!({"int": {}}))]}}),
        None,
    )
    .await;
    assert!(!failed, "{text}");
    let (failed, text) = put(
        &writer,
        json!({"term": {"id": id("order-total"), "title": "Order total", "doc": "What the customer pays."}}),
        None,
    )
    .await;
    assert!(!failed, "{text}");
    let (failed, text) = put(
        &writer,
        json!({"eventModel": {"id": id("model"), "title": "Orders language", "members": [
            {"kind": "ENTITY_KIND_SCHEMA", "id": id("order")},
            {"kind": "ENTITY_KIND_TERM", "id": id("order-total")}
        ]}}),
        None,
    )
    .await;
    assert!(!failed, "{text}");

    let request = json!({
        "binding": {"schema": {"id": id("order")}, "path": {"segments": [{"name": "total"}]}}
    });
    let prepared = call(
        &reader,
        "prepare_term_property_binding",
        json!({"request_json": request}),
    )
    .await;
    let binding = prepared["binding"].clone();
    let unpinned = call(
        &reader,
        "prepare_term_property_binding",
        json!({"request_json": {"binding": request["binding"], "pinShape": false}}),
    )
    .await;
    assert!(unpinned["binding"]["fieldShape"].is_null());
    let schema = get(&reader, "schema", "order").await;
    assert_eq!(
        binding["ownerUid"], schema["json"]["system"]["uid"],
        "{prepared}"
    );
    assert_eq!(
        binding["fieldShape"]["sha256"].as_str().map(str::len),
        Some(64),
        "{prepared}"
    );
    let unknown = attempt(
        &reader,
        "prepare_term_property_binding",
        json!({"request_json": {"binding": request["binding"], "pin": true}}),
    )
    .await;
    assert!(unknown.0, "{unknown:?}");

    let term = get(&reader, "term", "order-total").await;
    let mut stale_uid = term["json"].clone();
    stale_uid["term"]["properties"] = json!([{
        "schema": binding["schema"], "path": binding["path"],
        "ownerUid": "019a0000-0000-7000-8000-000000000099",
        "fieldShape": binding["fieldShape"]
    }]);
    let refused = put(&writer, stale_uid, term["etag"].as_str()).await;
    assert!(refused.0, "{refused:?}");
    assert!(refused.1.contains("properties[0]"), "{refused:?}");

    let mut bound = term["json"].clone();
    bound["term"]["properties"] = json!([binding]);
    let (failed, text) = put(&writer, bound, term["etag"].as_str()).await;
    assert!(!failed, "{text}");
    let stored = get(&reader, "term", "order-total").await;
    assert_eq!(stored["json"]["term"]["properties"], json!([binding]));
    assert_eq!(property_findings(&reader).await, Vec::<Value>::new());

    let mut changed = schema["json"].clone();
    changed["schema"]["fields"] = json!([total(&json!({"string": {}}))]);
    let (failed, text) = put(&writer, changed, schema["etag"].as_str()).await;
    assert!(!failed, "{text}");
    let findings = property_findings(&reader).await;
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0]["code"], "TERM_PROPERTY_STALE");
    assert_eq!(findings[0]["severity"], "SEVERITY_WARNING");
    assert_eq!(findings[0]["subjectField"], "properties[0]");

    writer.cancel().await.unwrap();
    reader.cancel().await.unwrap();
}
