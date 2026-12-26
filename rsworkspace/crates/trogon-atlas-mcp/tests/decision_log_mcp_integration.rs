#![allow(clippy::unwrap_used)]
use std::sync::Arc;

use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_proto::{
    atlas_service_server::AtlasServiceServer,
    decision_log::decision_log_service_server::DecisionLogServiceServer,
};
use trogon_atlas_server::{metrics::ServerMetrics, service::AtlasServiceImpl};

use crate::support;

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let svc =
        Arc::new(AtlasServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap());
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(AtlasServiceServer::from_arc(svc.clone()))
            .add_service(DecisionLogServiceServer::from_arc(svc))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

type McpClient = rmcp::service::RunningService<rmcp::RoleClient, ()>;
type McpServiceRunning =
    rmcp::service::RunningService<rmcp::RoleServer, trogon_atlas_mcp::server::McpServer>;

async fn start_mcp_client() -> (McpClient, McpServiceRunning) {
    let grpc_endpoint = start_server().await;
    let mcp_server = support::mcp_server(&grpc_endpoint, None);
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    use rmcp::ServiceExt;
    let (mcp_service_result, client_result) = tokio::join!(
        mcp_server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    (client_result.unwrap(), mcp_service_result.unwrap())
}

fn args(request: Value) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    map.insert("request_json".into(), request);
    map
}

fn text(result: &rmcp::model::CallToolResult) -> Value {
    serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap()
}

fn manifest() -> String {
    let decision = |name: &str, record: &str| {
        format!(
            r#"---
apiVersion: decision.atlas.trogonstack.com/v1alpha1
kind: Decision
metadata: {{namespace: log-surfaces, name: {name}}}
spec:
  title: {{value: Choice {record}}}
  subjects: [{{subject: {{entity: {{kind: event, id: receipt}}}}}}]
  status: DECISION_STATUS_PROPOSED
  context: {{value: Question}}
  rationale: {{value: Reasoning}}
  options: [{{title: {{value: Only}}, description: {{value: The option}}}}]
  metadata:
    - "@type": type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation
      log: {{value: platform}}
      recordId: {{value: "{record}"}}
"#
        )
    };
    format!(
        "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Event\nmetadata: {{namespace: log-surfaces, name: receipt}}\nspec: {{title: Receipt}}\n{}{}{}",
        decision("platform-9", "9"),
        decision("platform-10", "10"),
        decision("platform-0007", "0007"),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn decision_log_tools_list_logs_records_and_one_record() {
    let (client, service) = start_mcp_client().await;
    let applied = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("apply_manifests").with_arguments({
                let mut map = serde_json::Map::new();
                map.insert("manifests_yaml".into(), json!(manifest()));
                map
            }),
        )
        .await
        .unwrap();
    assert!(!applied.is_error.unwrap_or(false), "{applied:?}");

    let logs = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("list_decision_logs")
                .with_arguments(args(json!({"namespaces": ["log-surfaces"]}))),
        )
        .await
        .unwrap();
    assert!(!logs.is_error.unwrap_or(false), "{logs:?}");
    let logs = text(&logs);
    assert_eq!(logs["logs"][0]["recordCount"], 3);
    assert!(logs["scope"].is_object());

    let records = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("list_decision_records").with_arguments(args(
                json!({"namespace": "log-surfaces", "log": {"value": "platform"}}),
            )),
        )
        .await
        .unwrap();
    let records = text(&records);
    let ids: Vec<_> = records["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["profile"]["recordId"]["value"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["0007", "9", "10"]);

    let record = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("get_decision_record").with_arguments(args(
                json!({
                    "namespace": "log-surfaces",
                    "log": {"value": "platform"},
                    "recordId": {"value": "9"},
                }),
            )),
        )
        .await
        .unwrap();
    let record = text(&record);
    assert_eq!(record["record"]["profile"]["recordId"]["value"], "9");
    assert!(record["etag"].is_string());

    let history = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("list_decision_revisions").with_arguments(
                args(json!({
                    "namespace": "log-surfaces",
                    "log": {"value": "platform"},
                    "recordId": {"value": "9"},
                    "appliedOn": {"value": "2026-01-01"},
                })),
            ),
        )
        .await
        .unwrap();
    let history = text(&history);
    assert_eq!(history["revisions"].as_array().unwrap().len(), 1);
    assert_eq!(history["applied"]["outcome"], "OUTCOME_NONE");

    // An absent record is a tool failure the caller can classify, never an
    // empty success.
    let missing = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("get_decision_record").with_arguments(args(
                json!({
                    "namespace": "log-surfaces",
                    "log": {"value": "platform"},
                    "recordId": {"value": "404"},
                }),
            )),
        )
        .await;
    assert!(
        missing.is_err() || missing.unwrap().is_error.unwrap_or(false),
        "an absent record must not succeed"
    );

    let malformed = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("list_decision_records")
                .with_arguments(args(json!({"status": "TYPO"}))),
        )
        .await;
    assert!(malformed.is_err());
    client.cancel().await.unwrap();
    service.cancel().await.unwrap();
}
