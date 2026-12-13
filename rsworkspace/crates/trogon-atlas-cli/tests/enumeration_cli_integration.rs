#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{process::Command, sync::Arc};

use tokio::net::TcpListener;
use trogon_atlas_proto::event_model_service_server::EventModelServiceServer;
use trogon_atlas_server::{metrics::ServerMetrics, service::EventModelServiceImpl};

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

const MANIFESTS: &str = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Enumeration
metadata: { namespace: cli-enums, name: order-status }
spec:
  title: Order status
  values: [open, closed]
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Schema
metadata: { namespace: cli-enums, name: order }
spec:
  title: Order
  fields:
    - name: status
      type: { enumeration: { ref: order-status } }
    - name: channel
      type: { enumeration: { values: [web, store] } }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: cli-enums, name: checkout }
spec:
  title: Checkout
  members:
    - kind: schema
      id: order
    - kind: enumeration
      id: order-status
";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn enumeration_cli_apply_export_validate_and_refs() {
    let endpoint = start_server().await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("enums.yaml");
    std::fs::write(&path, MANIFESTS).unwrap();
    cli(&endpoint, &["apply", "-f", path.to_str().unwrap()]);

    let fetched = cli(&endpoint, &["get", "enumeration/cli-enums/order-status@1"]);
    assert!(fetched.contains("order-status"));
    assert!(fetched.contains("open"));

    let described = cli(
        &endpoint,
        &["describe", "enumeration/cli-enums/order-status@1"],
    );
    assert!(
        described.contains("schema/cli-enums/order@1")
            || described.contains("schema:cli-enums/order@1")
            || described.contains("fields[0].enumeration.ref"),
        "{described}"
    );

    let export = dir.path().join("export");
    cli(
        &endpoint,
        &[
            "export",
            "--namespace",
            "cli-enums",
            "--output",
            export.to_str().unwrap(),
        ],
    );
    cli(&endpoint, &["apply", "-f", export.to_str().unwrap()]);

    let validate = run(
        &endpoint,
        &["--format", "json", "validate", "cli-enums/checkout@1"],
    );
    assert!(
        validate.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&validate.stdout),
        String::from_utf8_lossy(&validate.stderr)
    );
    let outcome: serde_json::Value =
        serde_json::from_str(&String::from_utf8(validate.stdout).unwrap()).unwrap();
    assert_eq!(outcome["ok"], true, "{outcome}");
    let codes: Vec<&str> = outcome["data"]["validation"]
        .as_array()
        .map(|issues| {
            issues
                .iter()
                .filter_map(|issue| issue["code"].as_str())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        !codes.contains(&"ENUM_REF_MISSING") && !codes.contains(&"DANGLING_REF"),
        "{outcome}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_enumeration_fails_cli_validate() {
    let endpoint = start_server().await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.yaml");
    std::fs::write(
        &path,
        r"apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Schema
metadata: { namespace: cli-enums-missing, name: order }
spec:
  title: Order
  fields:
    - name: status
      type: { enumeration: { ref: ghost } }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: cli-enums-missing, name: checkout }
spec:
  title: Checkout
  members:
    - kind: schema
      id: order
",
    )
    .unwrap();
    cli(&endpoint, &["apply", "-f", path.to_str().unwrap()]);
    let validate = run(
        &endpoint,
        &[
            "--format",
            "json",
            "validate",
            "cli-enums-missing/checkout@1",
        ],
    );
    let body = format!(
        "{}\n{}",
        String::from_utf8_lossy(&validate.stdout),
        String::from_utf8_lossy(&validate.stderr)
    );
    assert!(
        body.contains("ENUM_REF_MISSING") || body.contains("DANGLING_REF"),
        "{body}"
    );
}
