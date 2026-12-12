#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{path::Path, process::Command, sync::Arc};

use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_proto::{
    decision_log::decision_log_service_server::DecisionLogServiceServer,
    event_model_service_server::EventModelServiceServer,
};
use trogon_atlas_server::{metrics::ServerMetrics, service::EventModelServiceImpl};

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let service = Arc::new(
        EventModelServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap(),
    );
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(EventModelServiceServer::from_arc(service.clone()))
            .add_service(DecisionLogServiceServer::from_arc(service))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

fn run(endpoint: &str, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
        .arg("--endpoint")
        .arg(endpoint)
        .args(args)
        .output()
        .unwrap()
}

fn cli(endpoint: &str, args: &[&str]) -> String {
    let result = run(endpoint, args);
    assert!(
        result.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../trogon-atlas-client/tests/fixtures/adr")
}

const PREREQUISITES: &str = r"apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: {namespace: platform, name: receipt}
spec: {title: Receipt}
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Person
metadata: {namespace: platform, name: ada}
spec: {title: {value: Ada}}
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Team
metadata: {namespace: platform, name: platform-team}
spec: {title: {value: Platform team}}
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Person
metadata: {namespace: platform, name: grace}
spec: {title: {value: Grace}}
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Team
metadata: {namespace: platform, name: everyone}
spec: {title: {value: Everyone}}
";

fn plan(endpoint: &str, source: &Path, output: &Path, extra: &[&str]) -> String {
    let mapping = fixtures().join("mapping.yaml");
    let mut args = vec![
        "adr",
        "plan",
        "--log",
        "platform",
        "--namespace",
        "platform",
        "--source",
        source.to_str().unwrap(),
        "--mapping",
        mapping.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    cli(endpoint, &args)
}

fn record_ids(endpoint: &str) -> Vec<String> {
    let records: Value = serde_json::from_str(&cli(
        endpoint,
        &[
            "list-decision-records",
            "--request",
            &json!({"namespace": "platform", "log": {"value": "platform"}}).to_string(),
        ],
    ))
    .unwrap();
    let mut ids: Vec<String> = records["records"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|row| {
            row["profile"]["recordId"]["value"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    ids.sort();
    ids
}

#[test]
fn plan_runs_offline_and_reports_in_both_formats() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("plan.yaml");
    let source = fixtures().join("log");
    let text = plan("http://127.0.0.1:1", &source, &output, &[]);
    assert!(text.contains("5 planned, 2 left out"), "{text}");
    assert!(!text.contains("not planned"), "{text}");
    assert!(std::fs::read_to_string(&output)
        .unwrap()
        .contains("kind: Decision"));

    let json_report: Value = serde_json::from_str(&plan(
        "http://127.0.0.1:1",
        &source,
        &output,
        &["--format", "json"],
    ))
    .unwrap();
    let report = &json_report["data"];
    assert_eq!(report["planned"].as_array().unwrap().len(), 5);
    assert_eq!(report["left_out"].as_array().unwrap().len(), 2);
    assert_eq!(report["offline"], true);
    assert_eq!(report["skipped_sources"], json!([]));
}

#[cfg(unix)]
#[test]
fn plan_skips_and_lists_symbolic_links() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("log");
    std::fs::create_dir(&log).unwrap();
    std::fs::copy(
        fixtures()
            .join("log")
            .join("0001-record-architecture-decisions.md"),
        log.join("0001-record-architecture-decisions.md"),
    )
    .unwrap();
    let link = log.join("0002-linked.md");
    std::os::unix::fs::symlink(
        fixtures()
            .join("log")
            .join("0002-use-a-single-relational-database.md"),
        &link,
    )
    .unwrap();
    let output = directory.path().join("plan.yaml");

    let text = plan("http://127.0.0.1:1", &log, &output, &[]);
    assert!(text.contains("Skipped sources"), "{text}");
    assert!(text.contains(link.to_str().unwrap()), "{text}");

    let json_report: Value = serde_json::from_str(&plan(
        "http://127.0.0.1:1",
        &log,
        &output,
        &["--format", "json"],
    ))
    .unwrap();
    let report = &json_report["data"];
    assert_eq!(report["skipped_sources"], json!([link.to_str().unwrap()]));
    let sources: Vec<_> = report["planned"]
        .as_array()
        .unwrap()
        .iter()
        .chain(report["left_out"].as_array().unwrap())
        .map(|row| row["source"].as_str().unwrap().to_string())
        .collect();
    assert!(
        sources
            .iter()
            .all(|source| !source.ends_with("0002-linked.md")),
        "{sources:?}"
    );
}

#[test]
fn plan_rejects_a_bad_log_before_connecting() {
    let directory = tempfile::tempdir().unwrap();
    let result = run(
        "http://127.0.0.1:1",
        &[
            "adr",
            "plan",
            "--log",
            "bad/log",
            "--namespace",
            "platform",
            "--source",
            fixtures().join("log").to_str().unwrap(),
            "--output",
            directory.path().join("plan.yaml").to_str().unwrap(),
        ],
    );
    assert_eq!(result.status.code(), Some(5));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn planned_log_dry_runs_applies_reads_back_and_reapplies_after_an_edit() {
    let endpoint = start_server().await;
    let directory = tempfile::tempdir().unwrap();
    let prerequisites = directory.path().join("prerequisites.yaml");
    std::fs::write(&prerequisites, PREREQUISITES).unwrap();
    cli(&endpoint, &["apply", "-f", prerequisites.to_str().unwrap()]);

    let log = directory.path().join("log");
    std::fs::create_dir(&log).unwrap();
    for entry in std::fs::read_dir(fixtures().join("log")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), log.join(entry.file_name())).unwrap();
    }
    let planned = directory.path().join("plan.yaml");
    plan(&endpoint, &log, &planned, &[]);
    let first = std::fs::read_to_string(&planned).unwrap();

    cli(
        &endpoint,
        &["apply", "-f", planned.to_str().unwrap(), "--dry-run"],
    );
    assert_eq!(record_ids(&endpoint).len(), 0);
    cli(&endpoint, &["apply", "-f", planned.to_str().unwrap()]);
    assert_eq!(
        record_ids(&endpoint),
        ["0001", "0002", "0003", "0004", "0005"]
    );

    let logs: Value = serde_json::from_str(&cli(
        &endpoint,
        &[
            "list-decision-logs",
            "--request",
            &json!({"namespaces": ["platform"]}).to_string(),
        ],
    ))
    .unwrap();
    assert_eq!(logs["logs"][0]["recordCount"], 5);

    let detail: Value = serde_json::from_str(&cli(
        &endpoint,
        &[
            "get-decision-record",
            "--request",
            &json!({
                "namespace": "platform",
                "log": {"value": "platform"},
                "recordId": {"value": "0002"},
            })
            .to_string(),
        ],
    ))
    .unwrap();
    assert_eq!(detail["record"]["profile"]["recordId"]["value"], "0002");
    assert_eq!(detail["record"]["status"], "DECISION_STATUS_SUPERSEDED");

    plan(&endpoint, &log, &planned, &[]);
    assert_eq!(std::fs::read_to_string(&planned).unwrap(), first);
    cli(&endpoint, &["apply", "-f", planned.to_str().unwrap()]);
    assert_eq!(
        record_ids(&endpoint),
        ["0001", "0002", "0003", "0004", "0005"]
    );

    let edited = log.join("0003-add-a-message-queue.md");
    let text = std::fs::read_to_string(&edited).unwrap();
    std::fs::write(
        &edited,
        text.replace(
            "a durable message queue",
            "a durable, ordered message queue",
        ),
    )
    .unwrap();
    plan(&endpoint, &log, &planned, &[]);
    assert_ne!(std::fs::read_to_string(&planned).unwrap(), first);
    cli(&endpoint, &["apply", "-f", planned.to_str().unwrap()]);
    assert_eq!(
        record_ids(&endpoint),
        ["0001", "0002", "0003", "0004", "0005"]
    );
}
