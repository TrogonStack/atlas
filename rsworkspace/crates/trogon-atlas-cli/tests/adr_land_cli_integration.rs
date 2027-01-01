//! Approving records by merging a pull request: an agent drafts and requests,
//! a check on the pull request runs the dry run, and the approver's credential
//! lands what was merged.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{atomic::AtomicI64, Arc},
    time::Duration,
};

use rmcp::{
    model::CallToolRequestParams,
    transport::{
        streamable_http_client::StreamableHttpClientTransportConfig, StreamableHttpClientTransport,
    },
    ServiceExt as _,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use trogon_atlas_proto::atlas_service_server::AtlasServiceServer;
use trogon_atlas_server::{
    approval::ApprovalPolicy,
    auth::{BearerAuth, TokenRegistry},
    mcp::{data_plane, mcp_router},
    metrics::ServerMetrics,
    service::AtlasServiceImpl,
    telemetry::{InflightLayer, RpcMetricsLayer},
};

use crate::adr_render_cli_integration::{event, exact, notes, record, text, LAYOUT};

const AGENT: &str = "adr-land-agent";
const APPROVER: &str = "adr-land-approver";
const OWNER: &str = "adr-land-owner";
const CHECKER: &str = "adr-land-checker";
const DRAFT: &str = "@alice:adr-0007";
const FIRST: &str = "# Use queues\n";
const SECOND: &str = "# Use queues\n\nRetry twice.\n";

struct Trial {
    endpoint: String,
    repository: tempfile::TempDir,
}

impl Trial {
    async fn start() -> Self {
        let registry = TokenRegistry::from_file_contents(
            serde_json::from_value(json!({"principals": {
                "agent": {"role": "writer", "kind": "agent", "parent": "alice", "tokens": [AGENT]},
                "owner": {"role": "writer", "parent": "alice", "tokens": [OWNER]},
                "checker": {
                    "role": "writer",
                    "namespaces": ["decisions", "research"],
                    "tokens": [CHECKER],
                },
                "approver": {
                    "role": "writer",
                    "approves": ["decisions", "research"],
                    "tokens": [APPROVER],
                },
            }}))
            .unwrap(),
        )
        .unwrap();
        let store = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
        let service = AtlasServiceImpl::try_new(store, ServerMetrics::default())
            .unwrap()
            .with_approval_policy(ApprovalPolicy::parse(&["decisions", "research"]).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let secured = data_plane(AtlasServiceServer::new(service), BearerAuth::new(registry));
        let (drain, _) = tokio::sync::watch::channel(0i64);
        let mcp = mcp_router(
            secured.clone(),
            RpcMetricsLayer::new(ServerMetrics::default()),
            InflightLayer::new(Arc::new(AtomicI64::new(0)), Arc::new(drain)),
            Some(Duration::from_secs(30)),
            36 * 1024 * 1024,
            "127.0.0.1".parse().unwrap(),
            None,
        )
        .unwrap();
        let mut routes = tonic::service::Routes::new(secured);
        *routes.axum_router_mut() = routes.axum_router_mut().clone().merge(mcp);
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .accept_http1(true)
                .add_routes(routes)
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
                .unwrap();
        });
        let trial = Self {
            endpoint,
            repository: tempfile::tempdir().unwrap(),
        };
        fs::write(trial.path("adr.yaml"), LAYOUT).unwrap();
        trial.ok(OWNER, &["apply", "-f", &trial.manifests(&[event()])]);
        trial
    }

    /// Revision 1 landed, and the repository shows it.
    async fn with_one_revision() -> Self {
        let trial = Self::start().await;
        trial.draft(
            DRAFT,
            &[
                notes("Measured twice.\n"),
                text(1, FIRST),
                record(1, FIRST, &json!({})),
            ],
        );
        trial.request(DRAFT);
        let (code, report) = trial.land(APPROVER, &[]);
        assert_eq!(code, 0, "{report}");
        trial
    }

    fn path(&self, path: &str) -> PathBuf {
        self.repository.path().join(path)
    }

    fn manifests(&self, manifests: &[Value]) -> String {
        let path = self.path("records.yaml");
        let stream: Vec<String> = manifests.iter().map(Value::to_string).collect();
        fs::write(&path, stream.join("\n---\n")).unwrap();
        path.to_str().unwrap().to_string()
    }

    fn run(&self, token: &str, args: &[&str]) -> (i32, Value) {
        let out = Command::new(env!("CARGO_BIN_EXE_trogon-atlas"))
            .args(["--endpoint", &self.endpoint, "--auth-token", token])
            .args(["--format", "json"])
            .args(args)
            .current_dir(self.repository.path())
            .output()
            .unwrap();
        let outcome = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| {
            panic!("{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        });
        (out.status.code().unwrap(), outcome)
    }

    fn ok(&self, token: &str, args: &[&str]) -> Value {
        let (code, outcome) = self.run(token, args);
        assert_eq!(code, 0, "{args:?}: {outcome}");
        outcome["data"].clone()
    }

    /// The same server through MCP, as the principal `token` names.
    async fn tool(&self, token: &str, name: &'static str, args: Value) -> Result<Value, String> {
        let client = ()
            .serve(StreamableHttpClientTransport::from_config(
                StreamableHttpClientTransportConfig::with_uri(format!("{}/mcp", self.endpoint))
                    .auth_header(token),
            ))
            .await
            .unwrap();
        let arguments = args.as_object().unwrap().clone();
        let result = client
            .call_tool(CallToolRequestParams::new(name).with_arguments(arguments))
            .await
            .map_err(|e| e.to_string())?;
        client.cancel().await.unwrap();
        let text = result.content[0].as_text().unwrap().text.clone();
        if result.is_error.unwrap_or(false) {
            return Err(text);
        }
        Ok(serde_json::from_str(&text).unwrap())
    }

    /// What an agent writes on its own branch.
    fn draft(&self, branch: &str, manifests: &[Value]) {
        if !self
            .ok(AGENT, &["branch", "list"])
            .to_string()
            .contains(branch)
        {
            self.ok(AGENT, &["branch", "create", branch]);
        }
        let manifests = self.manifests(manifests);
        self.ok(AGENT, &["--branch", branch, "apply", "-f", &manifests]);
    }

    fn render(&self, branch: &str) -> (i32, Value) {
        let render = ["adr", "render", "--layout", "adr.yaml"];
        let request = ["--branch", branch, "--request-approval"];
        self.run(AGENT, &[&render[..], &request[..]].concat())
    }

    /// The files and the request the agent puts in its pull request.
    fn request(&self, branch: &str) -> Value {
        let (code, outcome) = self.render(branch);
        assert_eq!(code, 0, "{outcome}");
        outcome["data"]["approval_request"].clone()
    }

    fn land(&self, token: &str, extra: &[&str]) -> (i32, Value) {
        let args = [&["adr", "land", "--layout", "adr.yaml"][..], extra].concat();
        let (code, outcome) = self.run(token, &args);
        (code, outcome["data"].clone())
    }

    fn check(&self) -> i32 {
        let check = ["adr", "render", "--layout", "adr.yaml", "--check"];
        self.run(AGENT, &check).0
    }

    /// Why the one request in the repository does not land.
    fn refusal(&self, token: &str, extra: &[&str]) -> String {
        let (code, report) = self.land(token, extra);
        assert_eq!(code, 1, "{report}");
        assert_eq!(report["landings"], json!([]), "{report}");
        report["refusals"][0]["reason"]
            .as_str()
            .unwrap_or_else(|| panic!("{report}"))
            .to_string()
    }
}

/// Revision 2, and revision 1 giving way to it.
fn second_revision(extra: &Value) -> Vec<Value> {
    let mut current = json!({"doc": "Added a retry."});
    current
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    vec![
        text(2, SECOND),
        record(
            1,
            FIRST,
            &json!({
                "status": "DECISION_STATUS_SUPERSEDED",
                "replacedBy": {"decision": exact("decisions", "queues", 2)},
            }),
        ),
        record(2, SECOND, &current),
    ]
}

/// A record of its own, `0008`, with no extra files.
fn another_record() -> Vec<Value> {
    let content = "# Publish events\n";
    let mut manifests = [text(1, content), record(1, content, &json!({}))];
    manifests[0]["spec"]
        .as_object_mut()
        .unwrap()
        .remove("relatedContent");
    manifests
        .iter()
        .map(|manifest| {
            let renamed = manifest
                .to_string()
                .replace("queues", "topics")
                .replace("0007", "0008");
            serde_json::from_str(&renamed).unwrap()
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn merging_a_pull_request_lands_what_its_files_show() {
    let trial = Trial::with_one_revision().await;
    trial.draft(DRAFT, &second_revision(&json!({})));
    let request = trial.request(DRAFT);
    assert_eq!(request["records"], json!(["0007"]));
    let file = fs::read_to_string(trial.path("src/adrs/0007/.approval.yaml")).unwrap();
    assert!(file.contains("branch: '@alice:adr-0007'\n"), "{file}");
    assert!(file.contains(request["digest"].as_str().unwrap()), "{file}");

    let (code, report) = trial.land(CHECKER, &["--dry-run"]);
    assert_eq!(code, 0, "the check on the pull request: {report}");
    assert_eq!(report["landings"][0]["records"], json!(["0007"]));
    assert_eq!(trial.check(), 1, "a dry run lands nothing");

    let reason = trial.refusal(AGENT, &[]);
    assert!(reason.contains("approve"), "{reason}");

    let (code, report) = trial.land(APPROVER, &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["landings"][0]["digest"], request["digest"]);
    assert_eq!(
        report["revisions"],
        json!([{"record_id": "0007", "revision": 2}])
    );
    assert_eq!(trial.check(), 0);

    for (token, extra) in [(CHECKER, &["--dry-run"][..]), (APPROVER, &[])] {
        let (code, report) = trial.land(token, extra);
        assert_eq!(code, 0, "running it again is safe: {report}");
        assert_eq!(report["landings"], json!([]));
    }
}

/// The same pull request with tools in place of `adr render` and `adr land`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tools_render_request_and_land_what_the_commands_would() {
    let trial = Trial::with_one_revision().await;
    trial.draft(DRAFT, &second_revision(&json!({})));
    let requested = trial.request(DRAFT);

    let log = json!({"layout_yaml": LAYOUT, "branch": DRAFT});
    let rendered = trial
        .tool(AGENT, "render_decision_records", log.clone())
        .await
        .unwrap();
    let files = rendered["records"][0]["files"].as_array().unwrap();
    for file in files {
        let written = fs::read(trial.path(file["path"].as_str().unwrap())).unwrap();
        assert_eq!(file["bytes"], written.len(), "{file}");
        if file["encoding"] == "utf8" {
            assert_eq!(file["content"].as_str().unwrap().as_bytes(), written);
        }
    }
    let mut digests = log.clone();
    digests["include_content"] = false.into();
    digests["record_ids"] = json!(["0007"]);
    let checked = trial
        .tool(AGENT, "render_decision_records", digests.clone())
        .await
        .unwrap();
    let checked = &checked["records"][0]["files"];
    assert_eq!(checked[0]["sha256"], files[0]["sha256"]);
    assert!(checked[0].get("content").is_none(), "{checked}");
    digests["record_ids"] = json!(["9999"]);
    let unknown = trial.tool(AGENT, "render_decision_records", digests).await;
    assert!(unknown.unwrap_err().contains("9999"));

    let prepared = trial
        .tool(AGENT, "prepare_decision_approval", log)
        .await
        .unwrap();
    assert_eq!(prepared["digest"], requested["digest"]);
    assert_eq!(prepared["records"], requested["records"]);
    let file = &prepared["files"][0];
    assert_eq!(
        file["content"].as_str().unwrap(),
        fs::read_to_string(trial.path(file["path"].as_str().unwrap())).unwrap()
    );

    let land = json!({"name": DRAFT, "approval_digest": prepared["digest"]});
    let agent = trial.tool(AGENT, "merge_branch", land.clone()).await;
    assert!(
        agent.unwrap_err().contains("approve"),
        "agents cannot approve"
    );
    assert_eq!(trial.check(), 1, "nothing landed");
    trial.tool(APPROVER, "merge_branch", land).await.unwrap();
    assert_eq!(trial.check(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_edited_by_hand_stops_the_landing() {
    let trial = Trial::with_one_revision().await;
    trial.draft(DRAFT, &second_revision(&json!({})));
    trial.request(DRAFT);
    let readme = trial.path("src/adrs/0007/README.md");
    let rendered = fs::read_to_string(&readme).unwrap();
    fs::write(&readme, rendered.replace("Retry twice", "Never retry")).unwrap();
    for (token, extra) in [(CHECKER, &["--dry-run"][..]), (APPROVER, &[])] {
        let reason = trial.refusal(token, extra);
        assert!(reason.contains("src/adrs/0007/README.md"), "{reason}");
    }

    fs::write(&readme, rendered).unwrap();
    let (code, report) = trial.land(APPROVER, &[]);
    assert_eq!(code, 0, "a failed landing can be repeated: {report}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_that_changed_after_it_was_read_does_not_land() {
    let trial = Trial::with_one_revision().await;
    trial.draft(DRAFT, &second_revision(&json!({})));
    trial.request(DRAFT);
    // No file shows the rationale.
    let unseen = json!({"rationale": {"value": "Nobody read this."}});
    trial.draft(DRAFT, &second_revision(&unseen));
    for (token, extra) in [(CHECKER, &["--dry-run"][..]), (APPROVER, &[])] {
        let reason = trial.refusal(token, extra);
        assert!(reason.contains("changed after"), "{reason}");
    }

    trial.request(DRAFT);
    assert_eq!(trial.land(APPROVER, &[]).0, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_is_done_only_when_atlas_recorded_its_landing() {
    let trial = Trial::with_one_revision().await;
    trial.draft(DRAFT, &second_revision(&json!({})));
    let (code, report) = trial.land(APPROVER, &[]);
    assert_eq!(code, 0, "the next draft reuses the name: {report}");
    assert_eq!(report["landings"], json!([]));

    trial.request(DRAFT);
    trial.ok(AGENT, &["branch", "delete", DRAFT]);
    let reason = trial.refusal(APPROVER, &[]);
    assert!(reason.contains("branch is gone"), "{reason}");
}

/// A Decision has fields that no file shows, so files that match prove nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn matching_files_do_not_hide_a_request_that_never_landed() {
    let trial = Trial::with_one_revision().await;
    let correction = |rationale: &str| {
        let rationale = json!({"rationale": {"value": rationale}});
        vec![record(1, FIRST, &rationale)]
    };
    trial.draft(DRAFT, &correction("A queue absorbs bursts."));
    trial.request(DRAFT);
    assert_eq!(trial.check(), 0, "the files do not show the change");
    trial.draft(DRAFT, &correction("Nobody read this."));
    let reason = trial.refusal(APPROVER, &[]);
    assert!(reason.contains("changed after"), "{reason}");

    trial.request(DRAFT);
    let (code, report) = trial.land(APPROVER, &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["landings"][0]["entities"], json!(1));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_folder_atlas_does_not_know_does_not_hide_its_request() {
    let trial = Trial::with_one_revision().await;
    trial.draft(DRAFT, &another_record());
    trial.request(DRAFT);
    trial.ok(AGENT, &["branch", "delete", DRAFT]);
    fs::write(trial.path("src/adrs/0008/README.md"), "Written by hand").unwrap();
    let reason = trial.refusal(APPROVER, &[]);
    assert!(reason.contains("branch is gone"), "{reason}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_record_a_draft_changes_must_be_in_the_pull_request() {
    let trial = Trial::with_one_revision().await;
    let mut both = second_revision(&json!({}));
    both.extend(another_record());
    trial.draft(DRAFT, &both);
    assert_eq!(trial.request(DRAFT)["records"], json!(["0007", "0008"]));
    fs::remove_dir_all(trial.path("src/adrs/0008")).unwrap();
    let reason = trial.refusal(CHECKER, &["--dry-run"]);
    assert!(reason.contains("0008"), "{reason}");

    trial.request(DRAFT);
    let (code, report) = trial.land(APPROVER, &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["landings"][0]["records"], json!(["0007", "0008"]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_with_something_no_file_shows_cannot_be_requested() {
    let trial = Trial::with_one_revision().await;
    let mut draft = second_revision(&json!({}));
    let mut stray = text(1, "Not part of any record.\n");
    stray["metadata"]["name"] = json!("stray");
    draft.push(stray);
    trial.draft(DRAFT, &draft);
    let (code, outcome) = trial.render(DRAFT);
    assert_eq!(code, 5, "{outcome}");
    assert!(
        outcome
            .to_string()
            .contains("document/decisions/stray@1, which no record"),
        "{outcome}"
    );
    assert_eq!(trial.check(), 0, "nothing was written");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_that_cannot_be_written_leaves_the_files_alone() {
    let trial = Trial::with_one_revision().await;
    let request = trial.path("src/adrs/0007/.approval.yaml");
    fs::remove_file(&request).unwrap();
    fs::create_dir(&request).unwrap();
    trial.draft(DRAFT, &second_revision(&json!({})));
    let (code, outcome) = trial.render(DRAFT);
    assert_eq!(code, 5, "{outcome}");
    assert!(outcome.to_string().contains("is a directory"), "{outcome}");
    assert_eq!(trial.check(), 0, "nothing was written");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_larger_than_one_default_message_lands() {
    let trial = Trial::start().await;
    let largest = "x".repeat(256 * 1024);
    let mut content = text(1, FIRST);
    let mut listed = Vec::new();
    let files: Vec<Value> = (0..17)
        .map(|index| {
            let name = format!("notes-{index}");
            let mut file = notes(&largest);
            file["metadata"]["name"] = json!(name);
            file["spec"]["metadata"][0]["path"] =
                json!(format!("src/adrs/0007/references/{name}.md"));
            listed.push(json!({
                "document": {"document": exact("research", &name, 1)},
                "role": "RELATED_CONTENT_ROLE_ATTACHMENT",
            }));
            file
        })
        .collect();
    content["spec"]["relatedContent"] = json!(listed);
    for some in files.chunks(6) {
        trial.draft(DRAFT, some);
    }
    trial.draft(DRAFT, &[content, record(1, FIRST, &json!({}))]);
    trial.request(DRAFT);
    let (code, report) = trial.land(APPROVER, &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["landings"][0]["entities"], json!(19));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_drafts_land_in_one_run() {
    let trial = Trial::with_one_revision().await;
    trial.draft(DRAFT, &second_revision(&json!({})));
    trial.request(DRAFT);
    let other = "@alice:adr-0008";
    trial.draft(other, &another_record());
    let clone = trial.path("src/adrs/0007");
    let kept: Vec<(PathBuf, Vec<u8>)> = ["README.md", ".approval.yaml"]
        .iter()
        .map(|name| clone.join(name))
        .map(|path| (path.clone(), fs::read(path).unwrap()))
        .collect();
    // Rendering the second draft shows 0007 as baseline has it. Git merges the
    // two pull requests, which only share the directory.
    trial.request(other);
    for (path, content) in kept {
        fs::write(path, content).unwrap();
    }

    let (code, report) = trial.land(APPROVER, &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["landings"].as_array().unwrap().len(), 2, "{report}");
    assert_eq!(
        report["revisions"],
        json!([
            {"record_id": "0007", "revision": 2},
            {"record_id": "0008", "revision": 1},
        ])
    );
}
