#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{process::Command, sync::Arc};

use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_proto::{
    atlas_service_server::AtlasServiceServer,
    decision_log::decision_log_service_server::DecisionLogServiceServer,
};
use trogon_atlas_server::{metrics::ServerMetrics, service::AtlasServiceImpl};

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let service =
        Arc::new(AtlasServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap());
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(AtlasServiceServer::from_arc(service.clone()))
            .add_service(DecisionLogServiceServer::from_arc(service))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

fn cli(endpoint: &str, args: &[&str]) -> String {
    let result = Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
        .arg("--endpoint")
        .arg(endpoint)
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn record(name: &str, record_id: &str) -> Value {
    json!({
        "apiVersion": "decision.atlas.trogonstack.com/v1alpha1",
        "kind": "Decision",
        "metadata": {"namespace": "log-surfaces", "name": name},
        "spec": {
            "title": {"value": format!("Choice {record_id}")},
            "subjects": [{"subject": {"entity": {"kind": "event", "id": "receipt"}}}],
            "status": "DECISION_STATUS_PROPOSED",
            "context": {"value": "Question"},
            "rationale": {"value": "Reasoning"},
            "options": [{"title": {"value": "Only"}, "description": {"value": "The option"}}],
            "metadata": [{
                "@type": "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation",
                "log": {"value": "platform"},
                "recordId": {"value": record_id},
            }],
        },
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn decision_log_cli_lists_logs_and_records_and_gets_one_record() {
    let endpoint = start_server().await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("log.yaml");
    let event = json!({
        "apiVersion": "eventmodel.atlas.trogonstack.com/v1alpha1",
        "kind": "Event",
        "metadata": {"namespace": "log-surfaces", "name": "receipt"},
        "spec": {"title": "Receipt"},
    });
    let ada = json!({
        "apiVersion": "responsibility.atlas.trogonstack.com/v1alpha1",
        "kind": "Person",
        "metadata": {"namespace": "log-surfaces", "name": "ada", "version": 1},
        "spec": {"title": {"value": "Ada"}},
    });
    let person = json!({"id": {"namespace": "log-surfaces", "slug": "ada", "version": "1"}});
    let mut seven = record("platform-0007", "0007");
    seven["spec"]["decisionMakers"] = json!([{"person": person.clone()}]);
    seven["spec"]["metadata"][0]["participants"] =
        json!([{"person": person, "role": "PARTICIPANT_ROLE_AUTHOR"}]);
    let manifest = [
        event,
        ada,
        record("platform-9", "9"),
        record("platform-10", "10"),
        seven,
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n---\n");
    std::fs::write(&path, manifest).unwrap();
    cli(&endpoint, &["apply", "-f", path.to_str().unwrap()]);

    let logs: Value = serde_json::from_str(&cli(
        &endpoint,
        &[
            "list-decision-logs",
            "--request",
            &json!({"namespaces": ["log-surfaces"]}).to_string(),
        ],
    ))
    .unwrap();
    assert_eq!(logs["logs"][0]["log"]["value"], "platform");
    assert_eq!(logs["logs"][0]["recordCount"], 3);
    assert!(logs["scope"].is_object());

    let records: Value = serde_json::from_str(&cli(
        &endpoint,
        &[
            "list-decision-records",
            "--request",
            &json!({"namespace": "log-surfaces", "log": {"value": "platform"}}).to_string(),
        ],
    ))
    .unwrap();
    let ids: Vec<_> = records["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["profile"]["recordId"]["value"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["0007", "9", "10"]);
    assert_eq!(
        records["records"][0]["sourceState"],
        "SOURCE_STATE_UNDECLARED"
    );
    assert_eq!(
        records["records"][0]["decisionMakers"][0]["person"]["id"]["slug"],
        "ada"
    );
    assert_eq!(
        records["records"][0]["profile"]["participants"][0]["role"],
        "PARTICIPANT_ROLE_AUTHOR"
    );
    assert!(records["records"][1]["decisionMakers"].is_null());

    let detail: Value = serde_json::from_str(&cli(
        &endpoint,
        &[
            "get-decision-record",
            "--request",
            &json!({
                "namespace": "log-surfaces",
                "log": {"value": "platform"},
                "recordId": {"value": "10"},
            })
            .to_string(),
        ],
    ))
    .unwrap();
    assert_eq!(detail["record"]["profile"]["recordId"]["value"], "10");
    assert!(detail["etag"].is_string());

    let history: Value = serde_json::from_str(&cli(
        &endpoint,
        &[
            "list-decision-revisions",
            "--request",
            &json!({
                "namespace": "log-surfaces",
                "log": {"value": "platform"},
                "recordId": {"value": "10"},
                "appliedOn": {"value": "2026-01-01"},
            })
            .to_string(),
        ],
    ))
    .unwrap();
    assert_eq!(history["revisions"].as_array().unwrap().len(), 1);
    // The record is only proposed, so nothing ever applied.
    assert_eq!(history["applied"]["outcome"], "OUTCOME_NONE");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_absent_record_exits_with_the_not_found_failure() {
    let endpoint = start_server().await;
    let result = Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
        .args([
            "--endpoint",
            &endpoint,
            "get-decision-record",
            "--request",
            &json!({
                "namespace": "log-surfaces",
                "log": {"value": "platform"},
                "recordId": {"value": "1"},
            })
            .to_string(),
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn malformed_decision_log_query_fails_before_connecting() {
    for (command, request) in [
        ("list-decision-logs", "{not json"),
        ("list-decision-records", r#"{"status":"TYPO"}"#),
        ("get-decision-record", r#"{"unknownField":1}"#),
        ("list-decision-revisions", r#"{"appliedOn":"2026"}"#),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
            .args([
                "--endpoint",
                "http://127.0.0.1:1",
                command,
                "--request",
                request,
            ])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(5), "{command}");
        let error = String::from_utf8(result.stderr).unwrap();
        assert!(!error.contains("transport error"), "{error}");
    }
}
