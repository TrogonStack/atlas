//! `trogon-atlas branch merge --approve` against a real server behind the
//! auth stack: a dry run names the digest to approve, and only the approver's
//! merge with that digest lands the record.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{process::Command, sync::Arc};

use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_proto::atlas_service_server::AtlasServiceServer;
use trogon_atlas_server::{
    approval::ApprovalPolicy,
    auth::{BearerAuth, TokenRegistry},
    mcp::data_plane,
    metrics::ServerMetrics,
    service::AtlasServiceImpl,
};

const AGENT: &str = "approval-cli-agent";
const APPROVER: &str = "approval-cli-approver";
const BYPASSER: &str = "approval-cli-bypasser";

const EVENT: &str = r"apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: {namespace: approval-cli, name: noted}
spec: {title: Noted}
";
const DOCUMENT: &str = r#"apiVersion: decision.atlas.trogonstack.com/v1alpha1
kind: Document
metadata: {namespace: approval-cli, name: note}
spec:
  title: {value: Note}
  subjects: [{subject: {entity: {kind: event, id: noted}}}]
  retained:
    mediaType: {value: text/markdown}
    content: "Retained notes\n"
    digest: {sha256: 125a1e44e8f47bf4e244de8f09f31442749f57260dec8319d252e2992a3b16f1}
"#;

async fn serve() -> String {
    let registry = TokenRegistry::from_file_contents(
        serde_json::from_value(json!({"principals": {
            "agent":{"role":"writer","tokens":[AGENT]},
            "approver":{"role":"writer","tokens":[APPROVER],"approves":["approval-cli"]},
            "bypasser":{"role":"writer","tokens":[BYPASSER],"bypasses_approval":["approval-cli"]}
        }}))
        .unwrap(),
    )
    .unwrap();
    let store = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
    let service = AtlasServiceImpl::try_new(store, ServerMetrics::default())
        .unwrap()
        .with_approval_policy(ApprovalPolicy::parse(&["approval-cli"]).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let secured = data_plane(AtlasServiceServer::new(service), BearerAuth::new(registry));
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(secured)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{address}")
}

fn output(endpoint: &str, token: &str, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
        .args(["--endpoint", endpoint, "--auth-token", token])
        .args(args)
        .output()
        .unwrap()
}

fn run(endpoint: &str, token: &str, args: &[&str]) -> (i32, Value) {
    let args: Vec<&str> = ["--format", "json"]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    let output = output(endpoint, token, &args);
    let outcome = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "{args:?}: {e}: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.code().unwrap(), outcome)
}

/// A server with a document drafted on branch `draft`, as an agent leaves it.
async fn drafted() -> String {
    let endpoint = serve().await;
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, manifest: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, manifest).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let event = write("event.yaml", EVENT);
    let document = write("document.yaml", DOCUMENT);

    for args in [
        vec!["apply", "-f", &event],
        vec!["branch", "create", "draft"],
        vec!["--branch", "draft", "apply", "-f", &document],
    ] {
        let (code, outcome) = run(&endpoint, AGENT, &args);
        assert_eq!(code, 0, "{args:?}: {outcome}");
    }
    endpoint
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_approver_merges_with_the_digest_a_dry_run_named() {
    let endpoint = drafted().await;

    let preview = ["branch", "merge", "draft", "--dry-run"];
    let (code, outcome) = run(&endpoint, AGENT, &preview);
    assert_eq!(code, 0, "{outcome}");
    let approval = &outcome["data"]["approval"];
    assert_eq!(approval["caller_may_approve"], false);
    assert_eq!(
        approval["entities"],
        json!(["document/approval-cli/note@1"])
    );
    let digest = approval["digest"].as_str().unwrap();
    for flags in ["", " --auto-merge"] {
        let args: Vec<&str> = preview
            .iter()
            .copied()
            .chain(flags.split_whitespace())
            .collect();
        let text = String::from_utf8(output(&endpoint, AGENT, &args).stdout).unwrap();
        assert!(
            text.contains(&format!("branch merge draft{flags} --approve {digest}")),
            "{text}"
        );
    }

    let (code, outcome) = run(&endpoint, AGENT, &["branch", "merge", "draft"]);
    assert_ne!(code, 0, "{outcome}");
    assert_eq!(outcome["failure"]["code"], "APPROVAL_REQUIRED");
    assert_eq!(outcome["failure"]["next_action"], "request_approval");

    let approve = ["branch", "merge", "draft", "--approve", digest];
    let (code, outcome) = run(&endpoint, AGENT, &approve);
    assert_ne!(code, 0, "{outcome}");
    assert_eq!(outcome["failure"]["code"], "APPROVAL_NOT_GRANTED");

    let (code, outcome) = run(&endpoint, APPROVER, &approve);
    assert_eq!(code, 0, "{outcome}");
    assert_eq!(outcome["data"]["status"], "applied");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bypass_states_its_reason() {
    let endpoint = drafted().await;
    let preview = ["branch", "merge", "draft", "--dry-run"];
    let text = String::from_utf8(output(&endpoint, BYPASSER, &preview).stdout).unwrap();
    assert!(text.contains("--bypass-approval <REASON>"), "{text}");

    let bypass = ["branch", "merge", "draft", "--bypass-approval", "bulk load"];
    let (code, outcome) = run(&endpoint, APPROVER, &bypass);
    assert_ne!(code, 0, "{outcome}");
    assert_eq!(outcome["failure"]["code"], "APPROVAL_NOT_GRANTED");

    let (code, outcome) = run(&endpoint, BYPASSER, &bypass);
    assert_eq!(code, 0, "{outcome}");
    assert_eq!(outcome["data"]["status"], "applied");
}
