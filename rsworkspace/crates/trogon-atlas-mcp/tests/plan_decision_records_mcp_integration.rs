//! `plan_decision_records` through a real MCP session with no server behind
//! it: the tool never reaches the store.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use rmcp::ServiceExt as _;
use serde_json::{json, Value};

use crate::support;

type McpClient = rmcp::service::RunningService<rmcp::RoleClient, ()>;

type McpService =
    rmcp::service::RunningService<rmcp::RoleServer, trogon_atlas_mcp::server::McpServer>;

async fn start_mcp() -> (McpClient, McpService) {
    let server = support::mcp_server("http://127.0.0.1:1", None);
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    let (service, client) = tokio::join!(
        server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    (client.unwrap(), service.unwrap())
}

fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../trogon-atlas-client/tests/fixtures/adr")
}

fn fixture_files() -> Vec<Value> {
    let mut names: Vec<_> = std::fs::read_dir(fixtures().join("log"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let content = std::fs::read_to_string(fixtures().join("log").join(&name)).unwrap();
            json!({"name": name, "content": content})
        })
        .collect()
}

async fn call(client: &McpClient, args: Value) -> rmcp::model::CallToolResult {
    client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("plan_decision_records")
                .with_arguments(args.as_object().unwrap().clone()),
        )
        .await
        .unwrap()
}

fn body(result: &rmcp::model::CallToolResult) -> Value {
    serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn plans_the_fixture_log_offline_and_matches_the_library() {
    let (client, _service) = start_mcp().await;
    let tools = client.list_all_tools().await.unwrap();
    let tool = tools
        .iter()
        .find(|tool| tool.name == "plan_decision_records")
        .expect("plan_decision_records is listed");
    assert_eq!(
        tool.annotations.as_ref().unwrap().read_only_hint,
        Some(true)
    );

    let mapping = std::fs::read_to_string(fixtures().join("mapping.yaml")).unwrap();
    let result = call(
        &client,
        json!({
            "log": "platform",
            "namespace": "platform",
            "files": fixture_files(),
            "mapping": mapping,
        }),
    )
    .await;
    assert!(!result.is_error.unwrap_or(false), "{result:?}");
    let body = body(&result);
    assert_eq!(body["report"]["planned"].as_array().unwrap().len(), 5);
    assert_eq!(body["report"]["left_out"].as_array().unwrap().len(), 2);
    assert_eq!(body["report"]["offline"], true);

    let sources: Vec<_> = fixture_files()
        .iter()
        .map(|file| trogon_atlas_client::adr_plan::SourceFile {
            name: file["name"].as_str().unwrap().to_string(),
            content: file["content"].as_str().unwrap().to_string(),
        })
        .collect();
    let expected =
        trogon_atlas_client::adr_plan::plan_records(&trogon_atlas_client::adr_plan::PlanRequest {
            log: "platform",
            namespace: "platform",
            sources: &sources,
            skipped_sources: &[],
            mapping: &trogon_atlas_client::adr_plan::Mapping::parse(&mapping).unwrap(),
        })
        .unwrap();
    assert_eq!(body["manifests"], expected.manifests);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_log_or_mapping_is_an_invalid_request() {
    let (client, _service) = start_mcp().await;
    for args in [
        json!({"log": "bad/log", "namespace": "platform", "files": []}),
        json!({"log": "platform", "namespace": "platform", "files": [], "mapping": "version: 9"}),
    ] {
        let outcome = client
            .call_tool(
                rmcp::model::CallToolRequestParams::new("plan_decision_records")
                    .with_arguments(args.as_object().unwrap().clone()),
            )
            .await;
        assert!(outcome.is_err(), "{args}");
    }
}
