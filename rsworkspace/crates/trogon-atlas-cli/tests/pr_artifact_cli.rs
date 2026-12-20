#![allow(clippy::unwrap_used)]

use std::{fs, os::unix::fs::PermissionsExt, process::Command, sync::Arc, time::Duration};

use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpListener;
use trogon_atlas_client::{branch, client, precondition::BranchEntryState};
use trogon_atlas_proto::{self as pb, atlas_service_server::AtlasServiceServer};
use trogon_atlas_server::{metrics::ServerMetrics, service::AtlasServiceImpl};

const BRANCH: &str = "private-proposal";
const PR: &str = "https://github.com/example/project/pull/17";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const REVIEW_JS: &str = "void 'board-runtime';";

async fn model() -> (String, client::Client) {
    model_with_base(None).await
}

async fn model_with_base(base: Option<&str>) -> (String, client::Client) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let service = AtlasServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(AtlasServiceServer::new(service))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    let mut client = client::connect(&endpoint, None, 30).await.unwrap();
    if let Some(title) = base {
        put(&mut client, None, event(title)).await;
    }
    branch::create_branch(&mut client, BRANCH, "")
        .await
        .unwrap();
    edit(&mut client, "Unpublished title").await;
    (endpoint, client)
}

fn id(slug: &str) -> pb::Id {
    pb::Id {
        namespace: "internal".into(),
        slug: slug.into(),
        version: 1,
    }
}

fn event(title: &str) -> pb::entity::Kind {
    pb::entity::Kind::Event(pb::Event {
        id: Some(id("private-event")),
        title: title.into(),
        ..Default::default()
    })
}

async fn put(client: &mut client::Client, branch: Option<&str>, kind: pb::entity::Kind) {
    let mut req = tonic::Request::new(pb::PutEntityRequest {
        entity: Some(pb::Entity {
            kind: Some(kind),
            ..Default::default()
        }),
        ..Default::default()
    });
    if let Some(branch) = branch {
        req.metadata_mut()
            .insert("x-trogon-atlas-branch", branch.parse().unwrap());
    }
    client.put_entity(req).await.unwrap();
}

async fn edit(client: &mut client::Client, title: &str) {
    put(client, Some(BRANCH), event(title)).await;
}

fn board(members: &[&str]) -> pb::entity::Kind {
    pb::entity::Kind::EventModel(pb::EventModel {
        id: Some(id("order-flow")),
        title: "Order flow".into(),
        doc: "Unpublished working notes".into(),
        members: members
            .iter()
            .map(|slug| pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id(slug)),
            })
            .collect(),
        ..Default::default()
    })
}

async fn domain_model() -> (String, client::Client) {
    use pb::entity::Kind;

    let (endpoint, mut client) = model_with_base(Some("Order placed")).await;
    for kind in [
        Kind::Domain(pb::Domain {
            id: Some(id("shop")),
            title: "Shop".into(),
            ..Default::default()
        }),
        Kind::Subdomain(pb::Subdomain {
            id: Some(id("orders")),
            title: "Orders".into(),
            domain: Some(pb::DomainRef {
                id: Some(id("shop")),
            }),
            ..Default::default()
        }),
        Kind::BoundedContext(pb::BoundedContext {
            id: Some(id("internal")),
            title: "Order processing".into(),
            realizes: vec![pb::SubdomainRef {
                id: Some(id("orders")),
            }],
            ..Default::default()
        }),
        Kind::Event(pb::Event {
            id: Some(id("other-event")),
            title: "Unrelated event".into(),
            ..Default::default()
        }),
        board(&["private-event"]),
    ] {
        put(&mut client, None, kind).await;
    }
    (endpoint, client)
}

fn review(html: &str) -> Value {
    let (_, content) = html
        .split_once(r#"<script id="atlas-review" type="application/json">"#)
        .unwrap();
    serde_json::from_str(content.split_once("</script>").unwrap().0).unwrap()
}

fn without_id(preview: &Value) -> &str {
    let data = &preview["data"];
    let suffix = format!(
        "\nAtlas preview ID `{}`\n",
        data["preview_id"].as_str().unwrap()
    );
    data["markdown"]
        .as_str()
        .unwrap()
        .strip_suffix(&suffix)
        .unwrap()
}

fn pull() -> Value {
    let repo = json!({"id": 21, "full_name": "example/project"});
    json!({
        "id": 27, "number": 17, "state": "open",
        "head": {"sha": HEAD, "ref": "feature", "repo": repo},
        "base": {"sha": BASE, "ref": "main", "repo": repo}
    })
}

fn artifact(data: &Value) -> Value {
    json!({
        "id": 42, "number": 3, "type": "generic", "name": "atlas-change-assessment",
        "creator": {"id": 1, "login": "reviewer"}, "commit_oid": HEAD, "body": data["markdown"]
    })
}

struct GitHub(TempDir);

impl GitHub {
    fn new() -> Self {
        let gh = Self(tempfile::tempdir().unwrap());
        let executable = gh.0.path().join("gh");
        fs::write(
            &executable,
            r#"#!/bin/sh
set -eu
cd "${0%/*}"
method=GET
for arg do
    case "${arg#/}" in
        PUT|GET) method="$arg" ;;
        repos/*|repositories/*) path="${arg#/}" ;;
    esac
done
pause_for_edit() {
    if [ ! -f "$1" ]; then return 0; fi
    /bin/mv "$1" paused
    remaining=500
    while [ ! -f resume ]; do
        remaining=$((remaining - 1))
        [ "$remaining" -gt 0 ] || exit 1
        /bin/sleep 0.02
    done
}
if [ "$method" = PUT ]; then
    echo put >> writes
    /bin/cat > request
    pause_for_edit pause-put
    if [ -f after-put ]; then /bin/mv after-put pull; fi
fi
case "$method $path" in
    "GET repos/example/project/pulls/17")
        pause_for_edit pause-get
        if [ -f pause-recheck ]; then /bin/mv pause-recheck pause-get; fi
        /bin/cat pull
        if [ -f next-pull ]; then /bin/mv next-pull pull; fi
        ;;
    "PUT repositories/21/pulls/17/artifacts/atlas-change-assessment") /bin/cat saved ;;
    "PUT repositories/21/pulls/17/artifacts/atlas-event-model-"*)
        [ "${path##*/}" = "$(/bin/cat board-name)" ]
        /bin/cat saved ;;
    "GET repos/example/project/pulls/17/artifacts/3?per_page=1"|"GET repositories/21/pulls/17/artifacts/3?per_page=1") /bin/cat readback ;;
    *) exit 1 ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(executable, fs::Permissions::from_mode(0o700)).unwrap();
        gh.respond("pull", &pull());
        gh
    }

    fn respond(&self, name: &str, response: &Value) {
        fs::write(self.0.path().join(name), response.to_string()).unwrap();
    }

    fn board_args(&self) -> [&str; 6] {
        fs::write(self.0.path().join("review.js"), REVIEW_JS).unwrap();
        fs::write(self.0.path().join("review.css"), "body { color: navy }").unwrap();
        [
            "--domain",
            "internal/shop@1",
            "--event-model",
            "internal/order-flow@1",
            "--studio-runtime",
            self.0.path().to_str().unwrap(),
        ]
    }

    fn run(&self, endpoint: &str, action: &str, args: &[&str]) -> Value {
        self.run_with_status(endpoint, action, args).0
    }

    fn run_with_status(&self, endpoint: &str, action: &str, args: &[&str]) -> (Value, i32) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_trogon-atlas"));
        cmd.env_clear()
            .env("PATH", self.0.path())
            .args([
                "--endpoint",
                endpoint,
                "--format",
                "json",
                "pr-artifact",
                action,
            ])
            .args(["--pr", PR, "--head", HEAD]);
        if action != "view" {
            cmd.args(["--model-branch", BRANCH]);
        }
        let output = cmd.args(args).output().unwrap();
        let result: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|err| panic!("invalid response: {err}, {output:?}"));
        assert_eq!(result["ok"], output.status.success(), "{result}");
        (result, output.status.code().unwrap())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_pins_a_branch_diff_larger_than_the_default_client_limit() {
    let (endpoint, mut client) = model().await;
    // Each event is individually valid. DiffBranch returns all of them at once.
    for index in 0..65 {
        put(
            &mut client,
            Some(BRANCH),
            pb::entity::Kind::Event(pb::Event {
                id: Some(id(&format!("event-{index}"))),
                title: format!("Event {index}"),
                doc: "x".repeat(64 * 1024),
                ..Default::default()
            }),
        )
        .await;
    }
    let preview = GitHub::new().run(&endpoint, "preview", &[]);
    assert_eq!(preview["ok"], true, "{preview}");
    assert!(!preview["data"]["markdown"]
        .as_str()
        .unwrap()
        .contains("xxxxxxxx"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn publish_sends_only_previewed_markdown_checks_readback_and_leaves_model_untouched() {
    let (endpoint, mut client) = model().await;
    let before = branch::diff_branch(&mut client, BRANCH).await.unwrap();
    assert_eq!(before.len(), 1);
    let gh = GitHub::new();
    let preview = gh.run(&endpoint, "preview", &[]);
    assert_eq!(preview["ok"], true, "{preview}");
    let data = &preview["data"];
    assert_eq!(data["base"], BASE);
    assert_eq!(data["head"], HEAD);
    assert_eq!(data["repository_id"], 21);
    assert_eq!(data["pull_request_number"], 17);
    assert!(data.get("board").is_none());
    let body = data["markdown"].as_str().unwrap();
    assert!(body.contains(BASE) && body.contains(HEAD));
    assert!(body.contains("even if publication verification failed"));
    for private in [BRANCH, "private-event", "Unpublished title"] {
        assert!(!body.contains(private));
    }
    let request = gh.0.path().join("request");
    assert!(!request.exists());

    let artifact = artifact(data);
    gh.respond("saved", &artifact);
    gh.respond("readback", &json!({"artifact": artifact, "versions": []}));
    let args = ["--preview-id", data["preview_id"].as_str().unwrap()];
    let published = gh.run(&endpoint, "publish", &args);
    assert_eq!(published["ok"], true, "{published}");
    assert_eq!(published["data"]["verified"], true);
    assert!(published["data"].get("board").is_none());
    assert_eq!(published["data"]["repository_id"], 21);
    assert_eq!(published["data"]["pull_request_number"], 17);
    assert_eq!(published["data"]["preview_id"], data["preview_id"]);
    assert_eq!(published["data"]["creator"], "reviewer");
    assert_eq!(published["data"]["head"], HEAD);
    assert_eq!(published["data"]["number"], 3);
    assert_eq!(published["data"]["url"], format!("{PR}/artifacts/3"));
    let sent: Value = serde_json::from_slice(&fs::read(request).unwrap()).unwrap();
    assert_eq!(
        sent,
        json!({"type": "generic", "body": body, "commit_oid": HEAD})
    );

    let view = gh.run("http://127.0.0.1:1", "view", &["--number", "3"]);
    assert_eq!(view["data"]["markdown"], body, "{view}");
    assert_eq!(view["data"]["url"], published["data"]["url"]);
    assert_eq!(view["data"]["creator_id"], 1);
    let mut changed = artifact;
    changed["commit_oid"] = json!(BASE);
    gh.respond("readback", &json!({"artifact": changed, "versions": []}));
    let stale_view = gh.run("http://127.0.0.1:1", "view", &["--number", "3"]);
    assert_eq!(stale_view["ok"], false, "{stale_view}");
    assert_eq!(
        branch::diff_branch(&mut client, BRANCH).await.unwrap(),
        before
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interactive_artifact_publishes_only_the_scoped_preview_and_verifies_readback() {
    let (endpoint, mut client) = domain_model().await;
    let title = "Order confirmed </script><script>alert(1)</script>";
    edit(&mut client, title).await;
    let gh = GitHub::new();
    let mut args = gh.board_args().to_vec();
    let preview = gh.run(&endpoint, "preview", &args);
    assert_eq!(preview["ok"], true, "{preview}");
    let data = &preview["data"];
    assert_eq!(data["repository_id"], 21);
    assert_eq!(data["pull_request_number"], 17);
    let html = data["html"].as_str().unwrap();
    assert!(html.contains("board-runtime") && html.contains("color: navy"));
    assert!(html.contains("Baseline · Order placed"));
    assert!(html.contains("Proposed · Order confirmed &lt;/script&gt;"));
    for excluded in [
        BRANCH,
        "Unpublished working notes",
        "other-event",
        "Unrelated event",
        "<script>alert(1)",
    ] {
        assert!(!html.contains(excluded), "{excluded}");
    }
    let review = review(html);
    assert_eq!(review["domain"], "internal/shop@1");
    assert_eq!(review["model"], "internal/order-flow@1");
    assert_eq!(
        data["board"],
        json!({
            "domain": review["domain"], "event_model": review["model"],
            "added": 0, "changed": 1, "deleted": 0, "conflict": 0
        })
    );
    assert_eq!(review["base"], BASE);
    assert_eq!(review["head"], HEAD);
    for (side, expected) in [("before", "Order placed"), ("after", title)] {
        assert!(review[side]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["event"]["title"] == expected));
    }
    assert_eq!(
        review["changes"],
        json!([{"key": "event:internal/private-event@1", "status": "changed"}])
    );

    let name = data["name"].as_str().unwrap();
    assert!(name.starts_with("atlas-event-model-order-flow-"));
    fs::write(gh.0.path().join("board-name"), name).unwrap();
    let mut saved = artifact(data);
    saved["type"] = json!("embedded_html");
    saved["body"] = json!(html);
    saved["name"] = json!(name);
    gh.respond("saved", &saved);
    gh.respond("readback", &json!({"artifact": saved}));
    args.extend(["--preview-id", data["preview_id"].as_str().unwrap()]);
    let published = gh.run(&endpoint, "publish", &args);
    assert_eq!(published["data"]["verified"], true, "{published}");
    assert_eq!(published["data"]["repository_id"], data["repository_id"]);
    assert_eq!(
        published["data"]["pull_request_number"],
        data["pull_request_number"]
    );
    assert_eq!(published["data"]["board"], data["board"]);
    let receipt = published.to_string();
    for private in [
        BRANCH,
        "private-event",
        "Order placed",
        "Order confirmed",
        "Unpublished working notes",
        "board-runtime",
    ] {
        assert!(!receipt.contains(private), "{private}");
    }
    let sent: Value =
        serde_json::from_slice(&fs::read(gh.0.path().join("request")).unwrap()).unwrap();
    assert_eq!(
        sent,
        json!({"type":"embedded_html", "commit_oid":HEAD, "body":html})
    );
    let view = gh.run("http://127.0.0.1:1", "view", &["--number", "3"]);
    assert_eq!(view["data"]["html"], html, "{view}");
    assert!(view["data"].get("board").is_none());
    saved["type"] = json!("generic");
    gh.respond("readback", &json!({"artifact": saved}));
    assert_eq!(gh.run(&endpoint, "view", &["--number", "3"])["ok"], false);
    assert_eq!(
        fs::read_to_string(gh.0.path().join("writes")).unwrap(),
        "put\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn board_preview_pins_domain_model_runtime_and_conflicting_edits_before_publication() {
    let (endpoint, mut client) = domain_model().await;
    let gh = GitHub::new();
    let args = gh.board_args();
    let preview = gh.run(&endpoint, "preview", &args);
    assert_eq!(preview["ok"], true, "{preview}");
    let mut publish = args.to_vec();
    publish.extend([
        "--preview-id",
        preview["data"]["preview_id"].as_str().unwrap(),
    ]);
    for (index, wrong) in [(1, "internal/shop@2"), (3, "internal/order-flow@2")] {
        let mut invalid = args;
        invalid[index] = wrong;
        let refused = gh.run(&endpoint, "preview", &invalid);
        assert_eq!(refused["ok"], false, "{refused}");
    }
    fs::write(gh.0.path().join("review.js"), "void 'different-runtime';").unwrap();
    let stale = gh.run(&endpoint, "publish", &publish);
    assert_eq!(stale["failure"]["category"], "stale_state", "{stale}");
    fs::write(gh.0.path().join("review.js"), REVIEW_JS).unwrap();
    put(&mut client, None, event("Independent edit")).await;
    let stale = gh.run(&endpoint, "publish", &publish);
    assert_eq!(stale["failure"]["category"], "stale_state", "{stale}");
    let conflict = gh.run(&endpoint, "preview", &args);
    let review = review(conflict["data"]["html"].as_str().unwrap());
    assert_eq!(review["changes"][0]["status"], "conflict");
    assert_eq!(
        conflict["data"]["board"],
        json!({
            "domain": "internal/shop@1", "event_model": "internal/order-flow@1",
            "added": 0, "changed": 0, "deleted": 0, "conflict": 1
        })
    );
    assert!(!gh.0.path().join("writes").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn board_changes_include_membership_even_when_the_events_did_not_change() {
    let (endpoint, mut client) = domain_model().await;
    put(
        &mut client,
        None,
        pb::entity::Kind::Event(pb::Event {
            id: Some(id("replacement")),
            title: "Order accepted".into(),
            ..Default::default()
        }),
    )
    .await;
    put(&mut client, None, board(&["other-event"])).await;
    put(&mut client, Some(BRANCH), board(&["replacement"])).await;
    let gh = GitHub::new();
    let preview = gh.run(&endpoint, "preview", &gh.board_args());
    assert_eq!(preview["ok"], true, "{preview}");
    let html = preview["data"]["html"].as_str().unwrap();
    assert!(!html.contains("private-event"));
    let review = review(html);
    let changes = review["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 3);
    assert_eq!(
        preview["data"]["board"],
        json!({
            "domain": "internal/shop@1", "event_model": "internal/order-flow@1",
            "added": 1, "changed": 1, "deleted": 1, "conflict": 0
        })
    );
    for (slug, status) in [("other-event", "deleted"), ("replacement", "added")] {
        let key = format!("event:internal/{slug}@1");
        assert!(
            changes
                .iter()
                .any(|c| c["key"] == key && c["status"] == status),
            "{changes:?}"
        );
    }
}

fn assert_recovery(result: &Value, acknowledged: bool) {
    let mut recovery = json!({
        "outcome": "unknown", "repository_id": 21, "pull_request_number": 17
    });
    if acknowledged {
        recovery["outcome"] = json!("unverified");
        recovery["number"] = json!(3);
    }
    assert_eq!(result["failure"]["details"]["pr_artifact"], recovery);
    let message = result["failure"]["message"].as_str().unwrap();
    assert!(message.contains("gh api --hostname github.com repositories/21 --jq .full_name"));
    assert!(message.contains("pull request 17"));
    assert!(!message.contains("example/project"));
    if acknowledged {
        assert!(message.contains("accepted the write but verification failed for artifact 3"));
    } else {
        assert!(message.contains("outcome unknown"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn uncertain_writes_report_recovery_without_retrying_or_leaking_diagnostics() {
    let (endpoint, _client) = model().await;
    let gh = GitHub::new();
    let preview = gh.run(&endpoint, "preview", &[]);
    let data = &preview["data"];
    let args = ["--preview-id", data["preview_id"].as_str().unwrap()];
    let saved = artifact(data);
    gh.respond("saved", &saved);
    for (path, value) in [("/body", json!("other report")), ("/creator/id", json!(5))] {
        let mut changed = saved.clone();
        *changed.pointer_mut(path).unwrap() = value;
        gh.respond("readback", &json!({"artifact": changed}));
        let mismatch = gh.run(&endpoint, "publish", &args);
        assert_eq!(mismatch["ok"], false, "{path}: {mismatch}");
        assert_recovery(&mismatch, true);
    }
    gh.respond("readback", &json!({"artifact": saved}));
    let mut closed = pull();
    closed["state"] = json!("closed");
    let mut advanced = pull();
    advanced["base"]["sha"] = json!("d".repeat(40));
    let mut reused_name = pull();
    reused_name["base"]["repo"]["id"] = json!(99);
    reused_name["head"]["repo"]["id"] = json!(99);
    for changed in [closed, advanced, reused_name] {
        gh.respond("after-put", &changed);
        let raced = gh.run(&endpoint, "publish", &args);
        assert_eq!(raced["failure"]["category"], "internal", "{raced}");
        assert_recovery(&raced, true);
        gh.respond("pull", &pull());
    }
    gh.respond("saved", &json!({"unexpected": "private diagnostic"}));
    let unknown = gh.run(&endpoint, "publish", &args);
    assert_eq!(unknown["ok"], false);
    assert_recovery(&unknown, false);
    assert!(!unknown.to_string().contains("private diagnostic"));
    assert_eq!(
        fs::read_to_string(gh.0.path().join("writes"))
            .unwrap()
            .lines()
            .count(),
        6
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleted_model_branch_is_stale_only_when_replaying_a_preview() {
    let (endpoint, mut client) = model().await;
    let gh = GitHub::new();
    let preview = gh.run(&endpoint, "preview", &[]);
    let args = [
        "--preview-id",
        preview["data"]["preview_id"].as_str().unwrap(),
    ];
    branch::delete_branch(&mut client, BRANCH).await.unwrap();

    let (missing, code) = gh.run_with_status(&endpoint, "preview", &[]);
    assert_eq!(missing["failure"]["category"], "not_found", "{missing}");
    assert!(missing["failure"]["details"].get("pr_artifact").is_none());
    assert_eq!(code, 6);
    let (stale, code) = gh.run_with_status(&endpoint, "publish", &args);
    assert_eq!(stale["failure"]["category"], "stale_state", "{stale}");
    assert_eq!(
        stale["failure"]["details"]["pr_artifact"],
        json!({"outcome": "not_sent"})
    );
    assert_eq!(code, 3);
    assert!(!gh.0.path().join("writes").exists());
}

async fn assert_publication_race(
    gate: &str,
    endpoint: &str,
    change: impl std::future::Future<Output = ()> + Send + 'static,
) {
    let gh = GitHub::new();
    let preview = gh.run(endpoint, "preview", &[]);
    let data = &preview["data"];
    let args = ["--preview-id", data["preview_id"].as_str().unwrap()];
    let saved = artifact(data);
    gh.respond("saved", &saved);
    gh.respond("readback", &json!({"artifact": saved}));

    let dir = gh.0.path().to_owned();
    fs::write(dir.join(gate), "").unwrap();
    let editor = tokio::spawn(async move {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !dir.join("paused").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            change.await;
            fs::write(dir.join("resume"), "").unwrap();
        })
        .await
        .unwrap();
    });
    let (result, code) = gh.run_with_status(endpoint, "publish", &args);
    editor.await.unwrap();
    let writes = gh.0.path().join("writes");
    if gate == "pause-recheck" {
        assert_eq!(result["failure"]["category"], "stale_state", "{result}");
        assert_eq!(
            result["failure"]["details"]["pr_artifact"],
            json!({"outcome": "not_sent"})
        );
        assert_eq!(code, 3);
        assert!(!writes.exists());
    } else {
        assert_eq!(result["failure"]["category"], "internal", "{result}");
        assert_recovery(&result, true);
        assert_eq!(fs::read_to_string(writes).unwrap(), "put\n");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn model_edits_during_revision_recheck_and_during_put_have_distinct_outcomes() {
    for gate in ["pause-recheck", "pause-put"] {
        let (endpoint, mut client) = model().await;
        assert_publication_race(gate, &endpoint, async move {
            edit(&mut client, "Changed during publication").await;
        })
        .await;
    }
}

async fn snapshot_ids(client: &mut client::Client) -> Vec<String> {
    let mut ids = Vec::new();
    for branch in [None, Some(BRANCH)] {
        let mut req = tonic::Request::new(pb::GetSnapshotIdRequest::default());
        if let Some(name) = branch {
            req.metadata_mut()
                .insert("x-trogon-atlas-branch", name.parse().unwrap());
        }
        ids.push(
            client
                .get_snapshot_id(req)
                .await
                .unwrap()
                .into_inner()
                .snapshot_id,
        );
    }
    ids
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keep_ours_invalidates_the_conflict_report_even_with_unchanged_snapshot_ids() {
    use pb::branch_diff_entry::Status;

    for gate in ["pause-recheck", "pause-put"] {
        let (endpoint, mut client) = model_with_base(Some("Original title")).await;
        put(&mut client, None, event("Independent edit")).await;
        let conflict = branch::diff_branch(&mut client, BRANCH)
            .await
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(conflict.status(), Status::ConflictEditEdit);
        let before = snapshot_ids(&mut client).await;
        assert_publication_race(gate, &endpoint, async move {
            branch::resolve_branch_entry(
                &mut client,
                BRANCH,
                conflict.r#ref.unwrap(),
                branch::Resolution::KeepOurs,
                &BranchEntryState::from_wire(conflict.state.as_ref().unwrap()).unwrap(),
                None,
            )
            .await
            .unwrap();
            let diff = branch::diff_branch(&mut client, BRANCH).await.unwrap();
            assert_eq!(diff[0].status(), Status::Changed);
            assert_eq!(snapshot_ids(&mut client).await, before);
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn review_and_conflict_are_reports_and_even_conflicts_pin_model_content() {
    let (endpoint, mut client) = model().await;
    let gh = GitHub::new();
    put(
        &mut client,
        Some(BRANCH),
        pb::entity::Kind::EventModel(pb::EventModel {
            id: Some(id("private-model")),
            title: "Proposed model".into(),
            members: vec![pb::EntityRef {
                kind: pb::EntityKind::Event as i32,
                id: Some(id("missing-event")),
            }],
            ..Default::default()
        }),
    )
    .await;
    let review = gh.run(&endpoint, "preview", &[]);
    assert_eq!(review["data"]["verdict"], "needs_review", "{review}");
    assert!(review["data"]["markdown"]
        .as_str()
        .unwrap()
        .contains("findings_introduced"));
    assert!(!review.to_string().contains("missing-event"));
    put(&mut client, None, event("Independent addition")).await;
    let conflict = gh.run(&endpoint, "preview", &[]);
    assert_eq!(conflict["data"]["verdict"], "reject", "{conflict}");
    assert_eq!(conflict["data"]["reasons"], json!(["conflicts"]));
    assert!(conflict["data"]["markdown"]
        .as_str()
        .unwrap()
        .contains("did not run"));
    edit(&mut client, "Edited after conflict").await;
    let refreshed = gh.run(&endpoint, "preview", &[]);
    assert_eq!(without_id(&conflict), without_id(&refreshed));
    let stale = gh.run(
        &endpoint,
        "publish",
        &[
            "--preview-id",
            conflict["data"]["preview_id"].as_str().unwrap(),
        ],
    );
    assert_eq!(stale["failure"]["category"], "stale_state", "{stale}");
    assert!(!gh.0.path().join("request").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_or_ineligible_previews_never_write_to_github() {
    let (endpoint, mut client) = model().await;
    let gh = GitHub::new();
    let preview = gh.run(&endpoint, "preview", &[]);
    assert_eq!(preview["ok"], true, "{preview}");
    let args = [
        "--preview-id",
        preview["data"]["preview_id"].as_str().unwrap(),
    ];
    for (pointer, value) in [
        ("/state", json!("closed")),
        ("/head/repo/id", json!(44)),
        (
            "/head/sha",
            json!("cccccccccccccccccccccccccccccccccccccccc"),
        ),
        (
            "/base/sha",
            json!("dddddddddddddddddddddddddddddddddddddddd"),
        ),
    ] {
        let mut changed = pull();
        *changed.pointer_mut(pointer).unwrap() = value;
        gh.respond("pull", &changed);
        let rejected = gh.run(&endpoint, "publish", &args);
        assert_eq!(rejected["ok"], false, "{pointer}: {rejected}");
        assert!(!gh.0.path().join("request").exists(), "{pointer}");
    }

    gh.respond("pull", &pull());
    let mut retargeted = pull();
    retargeted["base"]["ref"] = json!("other-target");
    gh.respond("next-pull", &retargeted);
    let moved = gh.run(&endpoint, "publish", &args);
    assert_eq!(moved["failure"]["category"], "stale_state", "{moved}");
    assert!(!gh.0.path().join("request").exists());

    gh.respond("pull", &pull());
    edit(&mut client, "Revised title").await;
    let refreshed = gh.run(&endpoint, "preview", &[]);
    assert_eq!(refreshed["ok"], true, "{refreshed}");
    assert_eq!(without_id(&refreshed), without_id(&preview));
    assert_ne!(
        refreshed["data"]["preview_id"],
        preview["data"]["preview_id"]
    );
    let stale = gh.run(&endpoint, "publish", &args);
    assert_eq!(stale["failure"]["category"], "stale_state", "{stale}");
    assert!(!gh.0.path().join("request").exists());
}
