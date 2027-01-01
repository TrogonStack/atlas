//! What only the CLI could do: working on a branch picked per call, reading
//! an entity or a namespace for people, formatting manifests, and reviewing
//! a branch before it merges.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{json, Value};
use trogon_atlas_mcp::server::McpServer;
use trogon_atlas_proto::atlas_service_server::AtlasServiceServer;
use trogon_atlas_server::{metrics::ServerMetrics, service::AtlasServiceImpl};

use crate::support;

type Client = rmcp::service::RunningService<rmcp::RoleClient, ()>;
type Service = rmcp::service::RunningService<rmcp::RoleServer, McpServer>;

const MODEL: &str = r"
apiVersion: strategic.atlas.trogonstack.com/v1alpha1
kind: Domain
metadata: { namespace: parity, name: retail }
spec: { title: Retail }
---
apiVersion: strategic.atlas.trogonstack.com/v1alpha1
kind: Subdomain
metadata: { namespace: parity, name: ordering }
spec: { title: Ordering, domain: retail }
---
apiVersion: strategic.atlas.trogonstack.com/v1alpha1
kind: BoundedContext
metadata: { namespace: parity, name: parity }
spec: { title: Orders, realizes: [ordering] }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: parity, name: order.placed }
spec: { title: Order placed }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Command
metadata: { namespace: parity, name: place-order }
spec: { title: Place order }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: CommandSlice
metadata: { namespace: parity, name: place-order-slice }
spec: { title: Place order, command: place-order, emittedEvents: [order.placed] }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Storyboard
metadata: { namespace: parity, name: buy }
spec: { title: Buy, slices: [{ id: place-order-slice }] }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: EventModel
metadata: { namespace: parity, name: shop }
spec:
  title: Shop
  members:
    - { kind: event, id: order.placed }
    - { kind: storyboard, id: buy }
";

const RENAMED: &str = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: parity, name: order.placed }
spec: { title: Order accepted }
";

async fn start_server() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let service =
        AtlasServiceImpl::try_new(std::sync::Arc::new(store), ServerMetrics::default()).unwrap();
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(AtlasServiceServer::new(service))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    endpoint
}

async fn session(endpoint: &str, branch: Option<&str>) -> (Client, Service) {
    use rmcp::ServiceExt as _;
    let server = support::mcp_server(endpoint, branch.map(str::to_owned));
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    let (service, client) = tokio::join!(
        server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    (client.unwrap(), service.unwrap())
}

async fn call(
    client: &Client,
    name: &'static str,
    args: &Value,
) -> Result<Value, rmcp::ServiceError> {
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new(name)
                .with_arguments(args.as_object().unwrap().clone()),
        )
        .await?;
    assert!(!result.is_error.unwrap_or(false), "{name}: {result:?}");
    // The branch lifecycle tools answer with a sentence, not JSON.
    let text = &result.content[0].as_text().unwrap().text;
    Ok(serde_json::from_str(text).unwrap_or_else(|_| text.as_str().into()))
}

async fn ok(client: &Client, name: &'static str, args: Value) -> Value {
    call(client, name, &args).await.unwrap()
}

async fn refused(client: &Client, name: &'static str, args: Value) -> String {
    call(client, name, &args).await.unwrap_err().to_string()
}

fn order_placed(extra: &Value) -> Value {
    let mut args = json!({"kind": "event", "namespace": "parity", "slug": "order.placed"});
    let extra = extra.as_object().unwrap().clone();
    args.as_object_mut().unwrap().extend(extra);
    args
}

/// A session whose server holds the model, with a branch that renames the
/// event, all written through tool calls alone.
async fn modeled() -> (String, Client, Service) {
    let endpoint = start_server().await;
    let (client, service) = session(&endpoint, None).await;
    ok(&client, "apply_manifests", json!({"manifests_yaml": MODEL})).await;
    ok(&client, "create_branch", json!({"name": "draft"})).await;
    let written = ok(
        &client,
        "apply_manifests",
        json!({"manifests_yaml": RENAMED, "branch": "draft"}),
    )
    .await;
    assert_eq!(written["branch"], "draft", "{written}");
    (endpoint, client, service)
}

#[tokio::test(flavor = "multi_thread")]
async fn one_session_reads_and_writes_a_branch_and_baseline() {
    let (endpoint, client, service) = modeled().await;
    let title = async |branch: Value| {
        let described = ok(
            &client,
            "describe_entity",
            order_placed(&json!({"branch": branch})),
        )
        .await;
        described["title"].as_str().unwrap().to_owned()
    };
    assert_eq!(title(json!("draft")).await, "Order accepted");
    assert_eq!(title(Value::Null).await, "Order placed");

    for (branch, complaint) in [
        (json!("bad name"), "branch"),
        (json!(7), "must be a string"),
    ] {
        let error = refused(
            &client,
            "describe_entity",
            order_placed(&json!({"branch": branch})),
        )
        .await;
        assert!(error.contains(complaint), "{error}");
    }

    let (pinned, pinned_service) = session(&endpoint, Some("draft")).await;
    let error = refused(
        &pinned,
        "describe_entity",
        order_placed(&json!({"branch": "other"})),
    )
    .await;
    assert!(error.contains("works on branch `draft`"), "{error}");
    let model = |slug: &str| json!({"namespace": "parity", "slug": slug, "version": 1});
    let commit = "a".repeat(40);
    for (tool, args) in [
        (
            "compare_event_model",
            json!({"branch": "other", "domain": model("retail"), "event_model": model("shop")}),
        ),
        (
            "render_change_assessment",
            json!({"branch": "other", "git_base": commit, "git_head": commit}),
        ),
    ] {
        let error = refused(&pinned, tool, args).await;
        assert!(error.contains("works on branch `draft`"), "{tool}: {error}");
    }

    // A namespace is registered for every branch at once.
    let staged = json!({"name": "staged", "branch": "draft"});
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("register_namespace")
                .with_arguments(staged.as_object().unwrap().clone()),
        )
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(true));
    assert!(
        format!("{result:?}").contains("unknown field `branch`"),
        "{result:?}"
    );

    pinned_service.cancel().await.unwrap();
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_entity_and_a_namespace_can_be_read_by_people() {
    let (_endpoint, client, service) = modeled().await;

    let described = ok(&client, "describe_entity", order_placed(&json!({}))).await;
    assert_eq!(described["id"], "event:parity/order.placed@1");
    assert!(
        described.to_string().contains("place-order-slice"),
        "who references it: {described}"
    );

    let manifest = ok(&client, "get_entity_manifest", order_placed(&json!({}))).await;
    let yaml = manifest["manifest_yaml"].as_str().unwrap();
    let diff = ok(&client, "diff_manifests", json!({"manifests_yaml": yaml})).await;
    assert_eq!(diff["changed"], false, "{diff}");
    refused(
        &client,
        "get_entity_manifest",
        order_placed(&json!({"version": 0})),
    )
    .await;

    let tree = ok(
        &client,
        "get_namespace_tree",
        json!({"namespace": "parity"}),
    )
    .await;
    let story = &tree["trees"][0]["storyboards"][0];
    assert_eq!(story["slug"], "buy", "{tree}");
    assert_eq!(story["children"][0]["slug"], "place-order-slice", "{tree}");
    let every = ok(&client, "get_namespace_tree", json!({})).await;
    assert_eq!(every, tree);

    let slices = ok(
        &client,
        "export_namespace",
        json!({"namespace": "parity", "layout": "slices"}),
    )
    .await;
    let files: Vec<&String> = slices["files"].as_object().unwrap().keys().collect();
    assert_eq!(files, ["parity/place-order-slice.yaml", "unsliced.yaml"]);

    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn formatting_is_stable_and_never_drops_a_comment_unasked() {
    let endpoint = start_server().await;
    let (client, service) = session(&endpoint, None).await;
    let formatted = ok(
        &client,
        "format_manifests",
        json!({"manifests_yaml": RENAMED}),
    )
    .await;
    assert_eq!(formatted["changed"], true);
    let again = ok(
        &client,
        "format_manifests",
        json!({"manifests_yaml": formatted["manifests_yaml"]}),
    )
    .await;
    assert_eq!(again["changed"], false);
    assert_eq!(again["manifests_yaml"], formatted["manifests_yaml"]);

    let commented = format!("# why\n{RENAMED}");
    let error = refused(
        &client,
        "format_manifests",
        json!({"manifests_yaml": commented}),
    )
    .await;
    assert!(error.contains("comment"), "{error}");
    let dropped = ok(
        &client,
        "format_manifests",
        json!({"manifests_yaml": commented, "drop_comments": true}),
    )
    .await;
    assert_eq!(dropped["manifests_yaml"], formatted["manifests_yaml"]);

    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_branch_can_be_reviewed_before_it_merges() {
    let (_endpoint, client, service) = modeled().await;
    let model = |slug: &str| json!({"namespace": "parity", "slug": slug, "version": 1});

    let compared = ok(
        &client,
        "compare_event_model",
        json!({"branch": "draft", "domain": model("retail"), "event_model": model("shop")}),
    )
    .await;
    assert_eq!(
        compared["changes"],
        json!([{"key": "event:parity/order.placed@1", "status": "changed"}]),
        "{compared}"
    );
    assert!(compared["before"].to_string().contains("Order placed"));
    assert!(compared["after"].to_string().contains("Order accepted"));

    let base = "a".repeat(40);
    let head = "b".repeat(40);
    let report = ok(
        &client,
        "render_change_assessment",
        json!({"branch": "draft", "git_base": base, "git_head": head}),
    )
    .await;
    let markdown = report["markdown"].as_str().unwrap();
    assert!(markdown.contains("# Atlas change assessment"), "{markdown}");
    assert!(markdown.contains(&head), "{markdown}");
    assert!(
        !markdown.contains("Order") && !markdown.contains("draft"),
        "the report names nothing from the model: {markdown}"
    );
    assert!(report["assessment"]["verdict"].is_string(), "{report}");
    assert_eq!(
        report["pr_artifact"],
        json!({"name": "atlas-change-assessment", "type": "generic", "commit_oid": head})
    );
    let error = refused(
        &client,
        "render_change_assessment",
        json!({"branch": "draft", "git_base": "main", "git_head": head}),
    )
    .await;
    assert!(error.contains("git_base"), "{error}");

    let untouched = ok(&client, "describe_entity", order_placed(&json!({}))).await;
    assert_eq!(untouched["title"], "Order placed", "a review lands nothing");

    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_published_report_is_told_apart_from_any_other_artifact() {
    let endpoint = start_server().await;
    let (client, service) = session(&endpoint, None).await;
    let head = "b".repeat(40);
    let args = |artifact: Value| {
        json!({
            "pull_request": "https://github.com/example/project/pull/17",
            "git_head": head,
            "number": 3,
            "artifact": artifact,
        })
    };
    let report = json!({
        "id": 1, "number": 3, "name": "atlas-change-assessment", "type": "generic",
        "commit_oid": head, "creator": {"id": 13, "login": "reviewer[bot]"},
        "updated_by_actor": null, "created_at": "2027-01-01T00:00:00Z",
    });
    let viewed = ok(&client, "check_pr_artifact", args(report.clone())).await;
    assert_eq!(viewed["kind"], "assessment");
    assert_eq!(viewed["creator"], "reviewer[bot]");
    assert_eq!(
        viewed["url"],
        "https://github.com/example/project/pull/17/artifacts/3"
    );
    let mut board = report.clone();
    board["name"] = json!("atlas-event-model-shop-0123456789abcdef");
    board["type"] = json!("embedded_html");
    assert_eq!(
        ok(&client, "check_pr_artifact", args(board)).await["kind"],
        "board"
    );

    for (field, value) in [
        ("name", json!("unrelated")),
        ("number", json!(4)),
        ("type", json!("embedded_html")),
        ("commit_oid", json!("c".repeat(40))),
        ("creator", Value::Null),
    ] {
        let mut other = report.clone();
        other[field] = value;
        refused(&client, "check_pr_artifact", args(other)).await;
    }
    service.cancel().await.unwrap();
}
