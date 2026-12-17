#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use rmcp::model::ErrorCode;
use tokio::net::TcpListener;
use tonic::Code;
/// Integration tests for trogon-atlas-mcp.
///
/// Covers, in increasing order of scope:
///
/// 1. Error classification -- `classify_status` maps tonic status codes
///    to the right `rmcp::ErrorCode` values without leaking internal detail.
///
/// 2. JSON size guard constant -- the 4 MiB sentinel is verified to have
///    the expected value so a refactor cannot silently change the limit.
///
/// 3. gRPC end-to-end path -- a real in-process gRPC server backed by
///    an ephemeral `JetStream` store (trogon-atlas-testsupport, same pattern
///    as trogon-atlas-server/tests/*.rs) exercises `put_entity_json`,
///    `batch_mutate`, `delete_entity`, `get_entity` (read), and the `NOT_FOUND`
///    error path that the MCP handler classifies via `classify_status`.
///
/// 4. Full MCP transport dispatch -- `McpServer::new` plus an in-process
///    `tokio::io::duplex` pipe driven by `rmcp::serve_client` exercises the
///    `#[tool_router]`-generated dispatch itself (tool name resolution,
///    parameter deserialization, `Ok`/`Err` -> JSON-RPC result/error mapping),
///    not just the internals a tool method delegates to.
use trogon_atlas_mcp::error::classify_status;
use trogon_atlas_proto as pb;
use trogon_atlas_proto::{
    atlas_service_client::AtlasServiceClient, atlas_service_server::AtlasServiceServer,
};
use trogon_atlas_server::{metrics::ServerMetrics, service::AtlasServiceImpl};

use crate::support;

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = trogon_atlas_testsupport::shared().await.store().await;
    let svc = AtlasServiceImpl::try_new(Arc::new(store), ServerMetrics::default()).unwrap();
    let grpc = AtlasServiceServer::new(svc);
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    format!("http://{addr}")
}

async fn grpc_client(endpoint: &str) -> AtlasServiceClient<tonic::transport::Channel> {
    AtlasServiceClient::connect(endpoint.to_string())
        .await
        .unwrap()
}

fn id(ns: &str, slug: &str, version: u64) -> pb::Id {
    pb::Id {
        namespace: ns.into(),
        slug: slug.into(),
        version,
    }
}

fn make_event(ns: &str, slug: &str, version: u64) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(ns, slug, version)),
            title: format!("{ns}/{slug}@{version}"),
            ..Default::default()
        })),
    }
}

// ===== classify_status unit tests =====

#[test]
fn not_found_classifies_as_invalid_params() {
    let s = tonic::Status::not_found("entity not found");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
    assert!(err.message.contains("entity not found"), "{}", err.message);
}

#[test]
fn invalid_argument_classifies_as_invalid_params() {
    let s = tonic::Status::invalid_argument("bad slug");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[test]
fn already_exists_classifies_as_invalid_params() {
    let s = tonic::Status::already_exists("entity already exists");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[test]
fn failed_precondition_classifies_as_invalid_params() {
    let s = tonic::Status::failed_precondition("etag mismatch");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INVALID_PARAMS);
}

#[test]
fn unauthenticated_returns_generic_auth_message() {
    let s = tonic::Status::unauthenticated("invalid token abc123");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INTERNAL_ERROR);
    assert!(
        !err.message.contains("abc123"),
        "auth detail must not leak: {}",
        err.message
    );
}

#[test]
fn permission_denied_returns_generic_auth_message() {
    let s = tonic::Status::permission_denied("user X cannot write");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INTERNAL_ERROR);
    assert!(!err.message.contains("user X"), "{}", err.message);
}

#[test]
fn internal_classifies_as_internal_error_with_scrubbed_message() {
    let s = tonic::Status::internal("panic: secret stack trace xyz");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INTERNAL_ERROR);
    assert!(
        !err.message.contains("secret"),
        "internal detail must not leak: {}",
        err.message
    );
    assert!(
        err.message.to_lowercase().contains("internal"),
        "message should indicate internal error: {}",
        err.message
    );
}

#[test]
fn unavailable_classifies_as_internal_error() {
    let s = tonic::Status::unavailable("circuit open");
    let err = classify_status(&s);
    assert_eq!(err.code, ErrorCode::INTERNAL_ERROR);
    assert!(!err.message.contains("circuit"), "{}", err.message);
}

// ===== JSON size guard constant =====

#[test]
fn max_json_bytes_is_four_mib() {
    assert_eq!(trogon_atlas_mcp::server::MAX_JSON_BYTES, 4 * 1024 * 1024);
}

// ===== gRPC end-to-end tests (same wire path as the MCP handlers) =====

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_round_trip() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let resp = c
        .put_entity(pb::PutEntityRequest {
            entity: Some(make_event("shop", "order-placed", 1)),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
            operation_id: String::new(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_ne!(resp.etag, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn get_entity_on_missing_produces_not_found_classified_as_invalid_params() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let err = c
        .get_entity(pb::GetEntityRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("shop", "ghost", 1)),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code(), Code::NotFound);

    let classified = classify_status(&err);
    assert_eq!(
        classified.code,
        ErrorCode::INVALID_PARAMS,
        "NOT_FOUND must classify as invalid_params, not internal_error"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_mutate_round_trip() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let resp = c
        .batch_mutate(pb::BatchMutateRequest {
            ops: vec![pb::BatchMutateOp {
                op: Some(pb::batch_mutate_op::Op::Put(pb::PutEntityRequest {
                    entity: Some(make_event("shop", "cart-cleared", 1)),
                    create_only: true,
                    if_match: String::new(),
                    validate_only: false,
                    force: false,
                    operation_id: String::new(),
                })),
            }],
            validate_only: false,
            operation_id: String::new(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(resp.results.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_entity_round_trip() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    c.put_entity(pb::PutEntityRequest {
        entity: Some(make_event("shop", "item-removed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
        operation_id: String::new(),
    })
    .await
    .unwrap();

    c.delete_entity(pb::DeleteEntityRequest {
        kind: pb::EntityKind::Event as i32,
        id: Some(id("shop", "item-removed", 1)),
        mode: pb::delete_entity_request::Mode::FailIfReferenced as i32,
        if_match: String::new(),
        operation_id: String::new(),
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn already_exists_classified_as_invalid_params() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    c.put_entity(pb::PutEntityRequest {
        entity: Some(make_event("shop", "dup", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
        operation_id: String::new(),
    })
    .await
    .unwrap();

    let err = c
        .put_entity(pb::PutEntityRequest {
            entity: Some(make_event("shop", "dup", 1)),
            create_only: true,
            if_match: String::new(),
            validate_only: false,
            force: false,
            operation_id: String::new(),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code(), Code::AlreadyExists);
    let classified = classify_status(&err);
    assert_eq!(classified.code, ErrorCode::INVALID_PARAMS);
}

// Item 1: Code::Aborted (etag mismatch) must surface as invalid_params, not
// internal_error, so MCP clients doing conditional writes see the real message.
#[test]
fn aborted_classifies_as_invalid_params() {
    let s = tonic::Status::aborted("etag mismatch");
    let err = classify_status(&s);
    assert_eq!(
        err.code,
        ErrorCode::INVALID_PARAMS,
        "ABORTED must classify as invalid_params so etag-mismatch messages reach MCP clients"
    );
    assert!(
        err.message.contains("etag mismatch"),
        "etag mismatch message must not be scrubbed: {}",
        err.message
    );
}

fn make_command_slice(ns: &str, slice_slug: &str, event_slug: &str) -> pb::Entity {
    pb::Entity {
        system: None,
        kind: Some(pb::entity::Kind::CommandSlice(pb::CommandSlice {
            id: Some(id(ns, slice_slug, 1)),
            title: slice_slug.into(),
            doc: String::new(),
            persona: None,
            ui: None,
            command: None,
            emitted_events: vec![pb::EventEdge {
                connection_id: None,
                event: Some(pb::EventRef {
                    id: Some(id(ns, event_slug, 1)),
                }),
                doc: String::new(),
                metadata: Vec::new(),
            }],
            scenarios: Vec::new(),
            metadata: Vec::new(),
            supersedes: None,
        })),
    }
}

// Item 3: infer_data_flow happy path via gRPC adapter pattern.
#[tokio::test(flavor = "multi_thread")]
async fn infer_data_flow_returns_ok_for_command_slice_scope() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    c.put_entity(pb::PutEntityRequest {
        entity: Some(make_command_slice(
            "flow",
            "checkout-slice",
            "checkout-done",
        )),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
        operation_id: String::new(),
    })
    .await
    .unwrap();

    let resp = c
        .infer_data_flow(pb::InferDataFlowRequest {
            scope: Some(pb::AnalysisScope {
                scope: Some(pb::analysis_scope::Scope::Slice(pb::EntityRef {
                    kind: pb::EntityKind::CommandSlice as i32,
                    id: Some(id("flow", "checkout-slice", 1)),
                })),
            }),
        })
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.provenance,
        pb::AnalysisProvenance::Deterministic as i32,
        "without an LLM analyzer the provenance must be Deterministic"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn detect_latent_type_couplings_returns_ok_for_namespace_scope() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let resp = c
        .detect_latent_type_couplings(pb::DetectLatentTypeCouplingsRequest {
            scope: Some(pb::detect_latent_type_couplings_request::Scope::Namespace(
                "latent".into(),
            )),
            min_partial_similarity: 0.0,
        })
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.provenance,
        pb::AnalysisProvenance::Deterministic as i32
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn detect_latent_type_couplings_missing_scope_is_invalid_argument() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let err = c
        .detect_latent_type_couplings(pb::DetectLatentTypeCouplingsRequest {
            scope: None,
            min_partial_similarity: 0.0,
        })
        .await
        .unwrap_err();

    assert_eq!(err.code(), Code::InvalidArgument);
    let classified = classify_status(&err);
    assert_eq!(classified.code, ErrorCode::INVALID_PARAMS);
}

// Item 3: check_information_completeness happy path via gRPC adapter pattern.
#[tokio::test(flavor = "multi_thread")]
async fn check_information_completeness_returns_ok_for_slice_scope() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    c.put_entity(pb::PutEntityRequest {
        entity: Some(make_command_slice("compl", "pay-slice", "payment-captured")),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
        operation_id: String::new(),
    })
    .await
    .unwrap();

    let resp = c
        .check_information_completeness(pb::CheckInformationCompletenessRequest {
            scope: Some(pb::AnalysisScope {
                scope: Some(pb::analysis_scope::Scope::Slice(pb::EntityRef {
                    kind: pb::EntityKind::CommandSlice as i32,
                    id: Some(id("compl", "pay-slice", 1)),
                })),
            }),
        })
        .await
        .unwrap()
        .into_inner();

    assert!(
        resp.overall_score >= 0.0 && resp.overall_score <= 1.0,
        "overall_score must be in [0, 1]; got {}",
        resp.overall_score
    );
    assert_eq!(
        resp.provenance,
        pb::AnalysisProvenance::Deterministic as i32,
        "without an LLM analyzer the provenance must be Deterministic"
    );
}

// Item 3: check_information_completeness error case -- missing scope is
// InvalidArgument (the cheapest error case that exercises the classify path).
#[tokio::test(flavor = "multi_thread")]
async fn check_information_completeness_missing_scope_is_invalid_argument() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let err = c
        .check_information_completeness(pb::CheckInformationCompletenessRequest { scope: None })
        .await
        .unwrap_err();

    assert_eq!(err.code(), Code::InvalidArgument);
    let classified = classify_status(&err);
    assert_eq!(classified.code, ErrorCode::INVALID_PARAMS);
}

// Item 3: validate_project happy path -- empty-store domain scope returns no reports.
#[tokio::test(flavor = "multi_thread")]
async fn validate_project_domain_scope_returns_no_reports_on_empty_store() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let resp = c
        .validate_project(pb::ValidateProjectRequest {
            scope: Some(pb::validate_project_request::Scope::DomainId(id(
                "acme", "core", 1,
            ))),
        })
        .await
        .unwrap()
        .into_inner();

    assert_eq!(
        resp.reports,
        [] as [trogon_atlas_proto::validate_project_response::ModelReport; 0]
    );
    assert_eq!(resp.total_errors, 0);
}

// Item 3: validate_project error case -- missing scope is InvalidArgument.
#[tokio::test(flavor = "multi_thread")]
async fn validate_project_missing_scope_is_invalid_argument() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let err = c
        .validate_project(pb::ValidateProjectRequest { scope: None })
        .await
        .unwrap_err();

    assert_eq!(err.code(), Code::InvalidArgument);
    let classified = classify_status(&err);
    assert_eq!(classified.code, ErrorCode::INVALID_PARAMS);
}

// Item 3: delete_by_query happy path -- creates an entity then bulk deletes it.
#[tokio::test(flavor = "multi_thread")]
async fn delete_by_query_deletes_matching_entities() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    c.put_entity(pb::PutEntityRequest {
        entity: Some(make_event("dbq", "order-placed", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
        operation_id: String::new(),
    })
    .await
    .unwrap();

    let resp = c
        .delete_by_query(pb::DeleteByQueryRequest {
            namespace: "dbq".into(),
            slug: String::new(),
            kind: 0,
            project: String::new(),
            max_deletes: 10,
            mode: pb::delete_entity_request::Mode::Force as i32,
        })
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.deleted_count, 1);
    assert!(!resp.dry_run);
}

// Item 3: list_entities_by_domain happy path -- returns empty when no entities exist.
#[tokio::test(flavor = "multi_thread")]
async fn list_entities_by_domain_returns_empty_on_empty_store() {
    let endpoint = start_server().await;
    let mut c = grpc_client(&endpoint).await;

    let resp = c
        .list_entities_by_domain(pb::ListEntitiesByDomainRequest {
            domain_id: Some(id("acme", "core", 1)),
            kinds: vec![],
            page_size: 0,
            page_token: String::new(),
            latest_versions_only: true,
        })
        .await
        .unwrap()
        .into_inner();

    assert_eq!(resp.entities, [] as [trogon_atlas_proto::Entity; 0]);
}

// Item 3: stream_changes is intentionally not exposed as an MCP tool.
// The RPC returns a server-streaming response (`returns (stream ChangeEvent)`)
// which has no natural request/response mapping to the MCP tool protocol.
// list_changes (the paged polling sibling) covers the MCP surface instead.
// No MCP-level test is added for stream_changes.

// Item 15: missing required field in tool params produces invalid_params via
// the rmcp dispatch path. The `#[tool_router]` macro uses serde_json to
// deserialize the incoming params object; a missing required field
// (no default) causes a deserialization error that rmcp maps to
// invalid_params. We test this in-process by deserializing the params struct
// directly using the same serde_json path the router uses.
#[test]
fn get_entity_params_missing_kind_returns_deserialization_error() {
    use trogon_atlas_mcp::tools::EntitySpec;

    let json_missing_kind = serde_json::json!({
        "namespace": "shop",
        "slug": "order-placed",
        "version": 1
    });
    let result: Result<EntitySpec, _> = serde_json::from_value(json_missing_kind);
    assert!(
        result.is_err(),
        "deserializing EntitySpec without 'kind' must fail"
    );
}

// Item 4: in-process transport (JSON-RPC framing + tool_router dispatch) tested via
// an in-process tokio::io::duplex pair. The server side is a real McpServer
// connected to an in-process gRPC backend; the client side is rmcp::serve_client
// driving the initialize handshake and one call_tool round-trip.
//
// This exercises the rmcp JSON-RPC framing and the #[tool_router] dispatch path
// that the gRPC-only integration tests cannot reach.
//
// Both .serve() calls must start concurrently: the server waits for the client's
// initialize message, the client waits for the server's initialize response.
// Sequential setup deadlocks, so we use tokio::join! to start both at once.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_in_process_transport_initialize_and_list_namespaces() {
    let grpc_endpoint = start_server().await;

    let mcp_server = support::mcp_server(&grpc_endpoint, None);

    // Create an in-process bidirectional pipe. Both halves are split into
    // separate read/write ends so server and client can handshake concurrently.
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);

    // The server's .serve() and the client's serve_client() both start the
    // MCP initialize handshake. They must run concurrently or both block.
    use rmcp::ServiceExt;
    let (mcp_service_result, client_result) = tokio::join!(
        mcp_server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    let mcp_service = mcp_service_result.unwrap();
    let client = client_result.unwrap();

    // list_namespaces takes no arguments and always succeeds even on an empty
    // store, so it is the cheapest tool call to verify end-to-end dispatch.
    let result = client
        .call_tool(rmcp::model::CallToolRequestParams::new("list_namespaces"))
        .await
        .unwrap();

    assert!(
        !result.is_error.unwrap_or(false),
        "list_namespaces must succeed over the in-process MCP transport: {result:?}"
    );

    // Tear down cleanly.
    mcp_service.cancel().await.unwrap();
}

// Item 4: also verify that an invalid namespace arg surfaces as an MCP error
// (invalid_params) rather than a transport error.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_in_process_transport_invalid_namespace_returns_error() {
    let grpc_endpoint = start_server().await;
    let mcp_server = support::mcp_server(&grpc_endpoint, None);
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    use rmcp::ServiceExt;
    let (mcp_service_result, client_result) = tokio::join!(
        mcp_server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    let mcp_service = mcp_service_result.unwrap();
    let client = client_result.unwrap();

    // An invalid namespace (contains a space) must be caught by the local
    // validate_id_component guard before the RPC is issued. The handler
    // returns Err(rmcp::ErrorData) which rmcp converts to a JSON-RPC error
    // response; the client receives ServiceError::McpError. We match the
    // error to confirm it carries the right message.
    let mut args = serde_json::Map::new();
    args.insert("kind".into(), serde_json::json!("event"));
    args.insert("namespace".into(), serde_json::json!("bad namespace"));
    args.insert("slug".into(), serde_json::json!("order-placed"));
    let err = client
        .call_tool(rmcp::model::CallToolRequestParams::new("list_versions").with_arguments(args))
        .await
        .unwrap_err();

    match err {
        rmcp::ServiceError::McpError(e) => {
            assert_eq!(
                e.code,
                rmcp::model::ErrorCode::INVALID_PARAMS,
                "invalid namespace must produce INVALID_PARAMS: {e:?}"
            );
            assert!(
                e.message.contains("namespace"),
                "error message must mention 'namespace': {:?}",
                e.message
            );
        }
        other => panic!("expected McpError, got {other:?}"),
    }

    mcp_service.cancel().await.unwrap();
}

// The apply_manifests / diff_manifests / export_namespace tools wrap
// trogon-atlas-client (shared with trogon-atlas) rather than a single RPC, so this
// exercises the create -> unchanged -> export round trip through the same
// in-process MCP transport as the tests above.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_in_process_transport_apply_manifests_round_trip() {
    let grpc_endpoint = start_server().await;
    let mcp_server = support::mcp_server(&grpc_endpoint, None);
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    use rmcp::ServiceExt;
    let (mcp_service_result, client_result) = tokio::join!(
        mcp_server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    let mcp_service = mcp_service_result.unwrap();
    let client = client_result.unwrap();

    let manifests_yaml = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: mcp-apply, name: thing.happened }
spec: { title: Thing happened }
";

    let mut args = serde_json::Map::new();
    args.insert("manifests_yaml".into(), serde_json::json!(manifests_yaml));
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("apply_manifests").with_arguments(args.clone()),
        )
        .await
        .unwrap();
    assert!(
        !result.is_error.unwrap_or(false),
        "apply_manifests must succeed: {result:?}"
    );
    let body: serde_json::Value =
        serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
    assert_eq!(
        body["lines"],
        serde_json::json!(["event:mcp-apply/thing.happened@1 created"])
    );

    // Re-applying the identical manifest is a no-op.
    let result = client
        .call_tool(rmcp::model::CallToolRequestParams::new("apply_manifests").with_arguments(args))
        .await
        .unwrap();
    let body: serde_json::Value =
        serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
    assert_eq!(
        body["lines"],
        serde_json::json!(["event:mcp-apply/thing.happened@1 unchanged"])
    );

    // export_namespace renders the applied entity back into manifest YAML.
    let mut export_args = serde_json::Map::new();
    export_args.insert("namespace".into(), serde_json::json!("mcp-apply"));
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("export_namespace").with_arguments(export_args),
        )
        .await
        .unwrap();
    assert!(
        !result.is_error.unwrap_or(false),
        "export_namespace must succeed: {result:?}"
    );
    let body: serde_json::Value =
        serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap();
    assert_eq!(body["skipped"], serde_json::json!([]));
    assert!(
        body["files"].as_object().is_some_and(|f| !f.is_empty()),
        "{body:?}"
    );

    mcp_service.cancel().await.unwrap();
}

// prune_manifests applies the manifest set and deletes what it no longer
// declares in the namespaces it covers. diff_manifests previews the same
// deletes with prune: true.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_prune_manifests_deletes_undeclared_entities() {
    let grpc_endpoint = start_server().await;
    let mcp_server = support::mcp_server(&grpc_endpoint, None);
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    use rmcp::ServiceExt;
    let (mcp_service_result, client_result) = tokio::join!(
        mcp_server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    let mcp_service = mcp_service_result.unwrap();
    let client = client_result.unwrap();

    let event = |slug: &str| {
        format!(
            "apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1\nkind: Event\nmetadata: {{ namespace: mcp-prune, name: {slug} }}\nspec: {{ title: {slug} }}\n"
        )
    };
    let call = |tool: &'static str, yaml: String, prune: Option<bool>| {
        let mut args = serde_json::Map::new();
        args.insert("manifests_yaml".into(), serde_json::json!(yaml));
        if let Some(prune) = prune {
            args.insert("prune".into(), serde_json::json!(prune));
        }
        let client = &client;
        async move {
            let result = client
                .call_tool(rmcp::model::CallToolRequestParams::new(tool).with_arguments(args))
                .await
                .unwrap();
            assert!(!result.is_error.unwrap_or(false), "{tool}: {result:?}");
            serde_json::from_str::<serde_json::Value>(&result.content[0].as_text().unwrap().text)
                .unwrap()
        }
    };

    call(
        "apply_manifests",
        format!("{}---\n{}", event("kept"), event("dropped")),
        None,
    )
    .await;

    let diff = call("diff_manifests", event("kept"), Some(true)).await;
    assert_eq!(diff["changed"], true, "{diff}");
    assert!(
        diff["diff"]
            .as_str()
            .unwrap()
            .contains("diff event:mcp-prune/dropped@1"),
        "{diff}"
    );

    let body = call("prune_manifests", event("kept"), None).await;
    assert_eq!(
        body["lines"],
        serde_json::json!([
            "event:mcp-prune/kept@1 unchanged",
            "event:mcp-prune/dropped@1 pruned"
        ])
    );

    let diff = call("diff_manifests", event("kept"), Some(true)).await;
    assert_eq!(diff["changed"], false, "{diff}");

    mcp_service.cancel().await.unwrap();
}

// ===========================================================================
// Branch tools (Phase 1 Isolation + Phase 2 Review and merge). Same in-process
// in-process transport as the apply_manifests test above: a real McpServer wired
// to an in-process gRPC server backed by an ephemeral JetStream store, driven
// by rmcp::serve_client over a tokio::io::duplex pipe.
// ===========================================================================

type McpClient = rmcp::service::RunningService<rmcp::RoleClient, ()>;
type McpServiceRunning =
    rmcp::service::RunningService<rmcp::RoleServer, trogon_atlas_mcp::server::McpServer>;

/// Start an MCP server + client pair over an in-process duplex pipe, against
/// a fresh in-process gRPC server. Same setup as every other
/// `mcp_in_process_transport_*` test in this file.
async fn start_mcp_client() -> (McpClient, McpServiceRunning, String) {
    let grpc_endpoint = start_server().await;
    let (client, service) = mcp_client_for(&grpc_endpoint, None).await;
    (client, service, grpc_endpoint)
}

/// Start a second MCP server + client pair against an *existing* gRPC
/// endpoint, optionally scoped to a branch. Over the duplex pipe there are no
/// HTTP headers to carry `x-trogon-atlas-branch`, so the branch is bound at
/// `McpServer::new` time instead, and exercising a branch's content through
/// the MCP surface requires a second, branch-scoped server instance talking
/// to the same backend as the unscoped one that drives
/// diff_branch/merge_branch/update_branch/resolve_branch_entry (those RPCs
/// take the branch `name` as an explicit field, never via connect-time scope).
async fn mcp_client_for(
    grpc_endpoint: &str,
    branch: Option<&str>,
) -> (McpClient, McpServiceRunning) {
    let mcp_server = support::mcp_server(grpc_endpoint, branch.map(str::to_string));
    let (client_half, server_half) = tokio::io::duplex(64 * 1024);
    use rmcp::ServiceExt;
    let (mcp_service_result, client_result) = tokio::join!(
        mcp_server.serve(server_half),
        rmcp::serve_client((), client_half)
    );
    (client_result.unwrap(), mcp_service_result.unwrap())
}

fn call_tool_result_text(result: &rmcp::model::CallToolResult) -> serde_json::Value {
    serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap()
}

fn args_obj(pairs: &[(&str, serde_json::Value)]) -> serde_json::Map<String, serde_json::Value> {
    let mut m = serde_json::Map::new();
    for (k, v) in pairs {
        m.insert((*k).to_string(), v.clone());
    }
    m
}

// create_branch / list_branches / delete_branch: the three Phase 1 lifecycle
// tools. Their responses are Debug-formatted text (see server.rs), not JSON,
// so assertions match on substrings rather than parsing a JSON body.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_branch_lifecycle_create_list_delete() {
    let (client, mcp_service, _grpc_endpoint) = start_mcp_client().await;

    let created = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("create_branch").with_arguments(args_obj(&[
                ("name", serde_json::json!("mcp-lifecycle")),
                ("doc", serde_json::json!("mcp test branch")),
            ])),
        )
        .await
        .unwrap();
    assert!(!created.is_error.unwrap_or(false), "{created:?}");
    let created_text = created.content[0].as_text().unwrap().text.clone();
    assert!(created_text.contains("mcp-lifecycle"), "{created_text}");

    let listed = client
        .call_tool(rmcp::model::CallToolRequestParams::new("list_branches"))
        .await
        .unwrap();
    assert!(!listed.is_error.unwrap_or(false), "{listed:?}");
    let listed_text = listed.content[0].as_text().unwrap().text.clone();
    assert!(listed_text.contains("mcp-lifecycle"), "{listed_text}");

    let deleted = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("delete_branch")
                .with_arguments(args_obj(&[("name", serde_json::json!("mcp-lifecycle"))])),
        )
        .await
        .unwrap();
    assert!(!deleted.is_error.unwrap_or(false), "{deleted:?}");
    let deleted_text = deleted.content[0].as_text().unwrap().text.clone();
    assert!(
        deleted_text.contains("mcp-lifecycle") && deleted_text.contains("deleted"),
        "{deleted_text}"
    );

    let listed_after = client
        .call_tool(rmcp::model::CallToolRequestParams::new("list_branches"))
        .await
        .unwrap();
    let listed_after_text = listed_after.content[0].as_text().unwrap().text.clone();
    assert!(
        !listed_after_text.contains("mcp-lifecycle"),
        "{listed_after_text}"
    );

    mcp_service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_create_branch_invalid_name_returns_error() {
    let (client, mcp_service, _grpc_endpoint) = start_mcp_client().await;

    let err = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("create_branch").with_arguments(args_obj(&[
                ("name", serde_json::json!("bad branch name")),
                ("doc", serde_json::json!("")),
            ])),
        )
        .await
        .unwrap_err();

    match err {
        rmcp::ServiceError::McpError(e) => {
            assert_eq!(e.code, rmcp::model::ErrorCode::INVALID_PARAMS, "{e:?}");
        }
        other => panic!("expected McpError, got {other:?}"),
    }

    mcp_service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_delete_branch_missing_returns_error() {
    let (client, mcp_service, _grpc_endpoint) = start_mcp_client().await;

    let err = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("delete_branch")
                .with_arguments(args_obj(&[("name", serde_json::json!("does-not-exist"))])),
        )
        .await
        .unwrap_err();

    match err {
        rmcp::ServiceError::McpError(e) => {
            assert_eq!(e.code, rmcp::model::ErrorCode::INVALID_PARAMS, "{e:?}");
        }
        other => panic!("expected McpError, got {other:?}"),
    }

    mcp_service.cancel().await.unwrap();
}

// diff_branch / update_branch / merge_branch / resolve_branch_entry: the
// Phase 2 tools. These respond with `ok_response` JSON envelopes
// (`{"format": "binpb_base64"|"json", ...}`); requesting `json: true` lets
// the test assert on the proto3-JSON body directly instead of decoding
// base64-encoded protobuf bytes.
fn put_entity_json_args(entity_json: &str) -> serde_json::Map<String, serde_json::Value> {
    args_obj(&[("entity_json", serde_json::json!(entity_json))])
}

fn event_json(ns: &str, slug: &str, version: u64, title: &str) -> String {
    serde_json::json!({
        "event": {
            "id": {"namespace": ns, "slug": slug, "version": version},
            "title": title,
        }
    })
    .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_diff_update_merge_lifecycle_clean() {
    let (client, mcp_service, grpc_endpoint) = start_mcp_client().await;

    client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("create_branch").with_arguments(args_obj(&[
                ("name", serde_json::json!("mcp-p2-clean")),
                ("doc", serde_json::json!("")),
            ])),
        )
        .await
        .unwrap();

    // A second, branch-scoped MCP server/client pair against the same gRPC
    // backend authors content directly on the branch (see mcp_client_for's
    // doc comment for why two instances are needed).
    let (branch_client, branch_service) =
        mcp_client_for(&grpc_endpoint, Some("mcp-p2-clean")).await;

    let put_result = branch_client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("put_entity_json").with_arguments(
                put_entity_json_args(&event_json("mcp-p2diff", "on-branch", 1, "On branch")),
            ),
        )
        .await
        .unwrap();
    assert!(!put_result.is_error.unwrap_or(false), "{put_result:?}");

    // diff_branch (via the unscoped client, by name) sees the new entity as
    // ADDED.
    let mut diff_args = args_obj(&[("name", serde_json::json!("mcp-p2-clean"))]);
    diff_args.insert("json".into(), serde_json::json!(true));
    let diff_result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("diff_branch")
                .with_arguments(diff_args.clone()),
        )
        .await
        .unwrap();
    assert!(!diff_result.is_error.unwrap_or(false), "{diff_result:?}");
    let diff_body = call_tool_result_text(&diff_result);
    assert_eq!(diff_body["format"], serde_json::json!("json"));
    let diff_json: serde_json::Value =
        serde_json::from_str(diff_body["json"].as_str().unwrap()).unwrap();
    let entries = diff_json["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{diff_json:?}");
    assert_eq!(entries[0]["status"], serde_json::json!("STATUS_ADDED"));

    // update_branch on a branch with no baseline movement rebases nothing and
    // surfaces no conflicts.
    let mut update_args = args_obj(&[("name", serde_json::json!("mcp-p2-clean"))]);
    update_args.insert("json".into(), serde_json::json!(true));
    let update_result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("update_branch").with_arguments(update_args),
        )
        .await
        .unwrap();
    assert!(
        !update_result.is_error.unwrap_or(false),
        "{update_result:?}"
    );
    let update_body = call_tool_result_text(&update_result);
    let update_json: serde_json::Value =
        serde_json::from_str(update_body["json"].as_str().unwrap()).unwrap();
    // proto3 JSON omits zero/empty fields: absent means 0 / [].
    assert_eq!(update_json["rebasedCount"].as_u64().unwrap_or(0), 0);
    assert!(update_json["conflicts"]
        .as_array()
        .is_none_or(Vec::is_empty));

    // merge_branch lands the branch cleanly and deletes it (default
    // keep_branch=false).
    let mut merge_args = args_obj(&[("name", serde_json::json!("mcp-p2-clean"))]);
    merge_args.insert("json".into(), serde_json::json!(true));
    let merge_result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("merge_branch").with_arguments(merge_args),
        )
        .await
        .unwrap();
    assert!(!merge_result.is_error.unwrap_or(false), "{merge_result:?}");
    let merge_body = call_tool_result_text(&merge_result);
    let merge_json: serde_json::Value =
        serde_json::from_str(merge_body["json"].as_str().unwrap()).unwrap();
    assert_eq!(merge_json["status"], serde_json::json!("STATUS_APPLIED"));
    assert_eq!(merge_json["appliedCount"], serde_json::json!(1));

    let listed = client
        .call_tool(rmcp::model::CallToolRequestParams::new("list_branches"))
        .await
        .unwrap();
    let listed_text = listed.content[0].as_text().unwrap().text.clone();
    assert!(
        !listed_text.contains("mcp-p2-clean"),
        "clean merge with keep_branch=false must delete the branch: {listed_text}"
    );

    branch_service.cancel().await.unwrap();
    mcp_service.cancel().await.unwrap();
}

// Conflicts deserve their own test: a branch edit and a baseline edit to the
// same entity collide, merge_branch must report CONFLICTS with non-empty
// conflictFieldPaths, and nothing may land.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_merge_branch_reports_conflict_field_paths() {
    let (client, mcp_service, grpc_endpoint) = start_mcp_client().await;
    let mut c = grpc_client(&grpc_endpoint).await;

    // Seed the baseline entity before branching.
    c.put_entity(pb::PutEntityRequest {
        entity: Some(make_event("mcp-p2cee", "a", 1)),
        create_only: true,
        if_match: String::new(),
        validate_only: false,
        force: false,
        operation_id: String::new(),
    })
    .await
    .unwrap();

    client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("create_branch").with_arguments(args_obj(&[
                ("name", serde_json::json!("mcp-p2-conflict")),
                ("doc", serde_json::json!("")),
            ])),
        )
        .await
        .unwrap();

    let (branch_client, branch_service) =
        mcp_client_for(&grpc_endpoint, Some("mcp-p2-conflict")).await;

    // Branch edits "a".
    let branch_put = branch_client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("put_entity_json").with_arguments(
                put_entity_json_args(&event_json("mcp-p2cee", "a", 1, "Branch edit")),
            ),
        )
        .await
        .unwrap();
    assert!(!branch_put.is_error.unwrap_or(false), "{branch_put:?}");

    // Baseline also moves "a" (force=true to bypass no-op detection and etag
    // guard, matching the server-level conflict test's pattern).
    let mut force_put = make_event("mcp-p2cee", "a", 1);
    if let Some(pb::entity::Kind::Event(e)) = force_put.kind.as_mut() {
        e.title = "Baseline moved".to_string();
    }
    c.put_entity(pb::PutEntityRequest {
        entity: Some(force_put),
        create_only: false,
        if_match: String::new(),
        validate_only: false,
        force: true,
        operation_id: String::new(),
    })
    .await
    .unwrap();

    let mut merge_args = args_obj(&[
        ("name", serde_json::json!("mcp-p2-conflict")),
        ("keep_branch", serde_json::json!(true)),
    ]);
    merge_args.insert("json".into(), serde_json::json!(true));
    let merge_result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("merge_branch").with_arguments(merge_args),
        )
        .await
        .unwrap();
    assert!(!merge_result.is_error.unwrap_or(false), "{merge_result:?}");
    let merge_body = call_tool_result_text(&merge_result);
    let merge_json: serde_json::Value =
        serde_json::from_str(merge_body["json"].as_str().unwrap()).unwrap();
    assert_eq!(
        merge_json["status"],
        serde_json::json!("STATUS_CONFLICTS"),
        "{merge_json:?}"
    );
    let conflicts = merge_json["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert_eq!(
        conflicts[0]["status"],
        serde_json::json!("STATUS_CONFLICT_EDIT_EDIT")
    );
    let field_paths = conflicts[0]["conflictFieldPaths"].as_array().unwrap();
    assert!(!field_paths.is_empty(), "{conflicts:?}");
    assert!(
        field_paths
            .iter()
            .any(|p| p.as_str().unwrap().contains("title")),
        "{field_paths:?}"
    );

    // Nothing landed: baseline still shows the pre-merge value.
    let baseline = c
        .get_entity(pb::GetEntityRequest {
            kind: pb::EntityKind::Event as i32,
            id: Some(id("mcp-p2cee", "a", 1)),
        })
        .await
        .unwrap()
        .into_inner();
    match baseline.entity.unwrap().kind {
        Some(pb::entity::Kind::Event(e)) => assert_eq!(e.title, "Baseline moved"),
        other => panic!("unexpected: {other:?}"),
    }

    // A decision made from the conflict as merge reported it is refused once
    // baseline moves again, with structured data telling the agent to replan.
    let inspected_state = conflicts[0]["state"].clone();
    assert!(inspected_state.is_object(), "{conflicts:?}");
    let resolve_args = |state: serde_json::Value| {
        args_obj(&[
            ("name", serde_json::json!("mcp-p2-conflict")),
            ("kind", serde_json::json!("event")),
            ("namespace", serde_json::json!("mcp-p2cee")),
            ("slug", serde_json::json!("a")),
            ("version", serde_json::json!(1)),
            ("resolution", serde_json::json!("keep_ours")),
            ("expected_state", state),
        ])
    };
    let mut moved_again = make_event("mcp-p2cee", "a", 1);
    if let Some(pb::entity::Kind::Event(e)) = moved_again.kind.as_mut() {
        e.title = "Baseline moved".to_string();
        e.doc = "and again".to_string();
    }
    c.put_entity(pb::PutEntityRequest {
        entity: Some(moved_again),
        create_only: false,
        if_match: String::new(),
        validate_only: false,
        force: true,
        operation_id: String::new(),
    })
    .await
    .unwrap();
    let stale = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("resolve_branch_entry")
                .with_arguments(resolve_args(inspected_state.clone())),
        )
        .await
        .unwrap_err();
    let rmcp::ServiceError::McpError(stale) = stale else {
        panic!("expected an MCP error, got {stale:?}");
    };
    assert_eq!(stale.code, rmcp::model::ErrorCode::INVALID_PARAMS);
    let data = stale
        .data
        .expect("a stale resolution must carry structured data");
    assert_eq!(data["category"], "stale_state", "{data}");
    assert_eq!(data["next_action"], "replan", "{data}");
    assert_eq!(
        data["next_action_detail"]["branch"], "mcp-p2-conflict",
        "{data}"
    );
    assert_ne!(
        data["next_action_detail"]["expected_state"], data["next_action_detail"]["actual_state"],
        "{data}"
    );

    let mut diff_args = args_obj(&[("name", serde_json::json!("mcp-p2-conflict"))]);
    diff_args.insert("json".into(), serde_json::json!(true));
    let diff_result = client
        .call_tool(rmcp::model::CallToolRequestParams::new("diff_branch").with_arguments(diff_args))
        .await
        .unwrap();
    let diff_body = call_tool_result_text(&diff_result);
    let diff_json: serde_json::Value =
        serde_json::from_str(diff_body["json"].as_str().unwrap()).unwrap();
    let fresh_state = diff_json["entries"][0]["state"].clone();

    // resolve_branch_entry(keep_ours) from the fresh state clears the
    // conflict; a follow-up merge then lands cleanly, exercising
    // resolve_branch_entry's JSON args and success response shape end to end.
    let resolve_result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("resolve_branch_entry")
                .with_arguments(resolve_args(fresh_state)),
        )
        .await
        .unwrap();
    assert!(
        !resolve_result.is_error.unwrap_or(false),
        "{resolve_result:?}"
    );
    assert_eq!(
        resolve_result.content[0].as_text().unwrap().text,
        "resolved"
    );

    let mut merge_args_2 = args_obj(&[("name", serde_json::json!("mcp-p2-conflict"))]);
    merge_args_2.insert("json".into(), serde_json::json!(true));
    let merge_result_2 = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("merge_branch").with_arguments(merge_args_2),
        )
        .await
        .unwrap();
    let merge_body_2 = call_tool_result_text(&merge_result_2);
    let merge_json_2: serde_json::Value =
        serde_json::from_str(merge_body_2["json"].as_str().unwrap()).unwrap();
    assert_eq!(
        merge_json_2["status"],
        serde_json::json!("STATUS_APPLIED"),
        "after keep_ours resolution the merge must land cleanly: {merge_json_2:?}"
    );

    branch_service.cancel().await.unwrap();
    mcp_service.cancel().await.unwrap();
}

// merge_branch / diff_branch / update_branch / resolve_branch_entry against a
// branch name that was never created: the store returns NotFound, which
// classify_status maps to INVALID_PARAMS (see the classify_status unit tests
// above), never an internal error.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_branch_tools_reject_unknown_branch_name() {
    let (client, mcp_service, _grpc_endpoint) = start_mcp_client().await;

    let cases: &[(&str, serde_json::Map<String, serde_json::Value>)] = &[
        (
            "diff_branch",
            args_obj(&[("name", serde_json::json!("ghost-branch"))]),
        ),
        (
            "merge_branch",
            args_obj(&[("name", serde_json::json!("ghost-branch"))]),
        ),
        (
            "update_branch",
            args_obj(&[("name", serde_json::json!("ghost-branch"))]),
        ),
        (
            "resolve_branch_entry",
            args_obj(&[
                ("name", serde_json::json!("ghost-branch")),
                ("kind", serde_json::json!("event")),
                ("namespace", serde_json::json!("ns")),
                ("slug", serde_json::json!("s")),
                ("version", serde_json::json!(1)),
                ("resolution", serde_json::json!("keep_ours")),
                ("expected_state", serde_json::json!({})),
            ]),
        ),
        (
            "delete_branch",
            args_obj(&[("name", serde_json::json!("ghost-branch"))]),
        ),
    ];

    for (tool_name, args) in cases {
        let err = client
            .call_tool(
                rmcp::model::CallToolRequestParams::new(*tool_name).with_arguments(args.clone()),
            )
            .await
            .unwrap_err();
        match err {
            rmcp::ServiceError::McpError(e) => {
                assert_eq!(
                    e.code,
                    rmcp::model::ErrorCode::INVALID_PARAMS,
                    "{tool_name}: {e:?}"
                );
            }
            other => panic!("{tool_name}: expected McpError, got {other:?}"),
        }
    }

    mcp_service.cancel().await.unwrap();
}

// validate_project description: "set exactly one" of project_* OR domain_*.
// Passing both currently succeeds and silently scopes to the project.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_validate_project_rejects_ambiguous_dual_scope() {
    let (client, mcp_service, _grpc_endpoint) = start_mcp_client().await;

    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("validate_project").with_arguments(args_obj(
                &[
                    ("project_namespace", serde_json::json!("acme")),
                    ("project_slug", serde_json::json!("core")),
                    ("project_version", serde_json::json!(1)),
                    ("domain_namespace", serde_json::json!("acme")),
                    ("domain_slug", serde_json::json!("commerce")),
                    ("domain_version", serde_json::json!(1)),
                ],
            )),
        )
        .await;

    match result {
        Ok(ok) => {
            assert!(
                ok.is_error.unwrap_or(false),
                "dual project+domain scope must be rejected; tool succeeded: {ok:?}"
            );
        }
        Err(rmcp::ServiceError::McpError(e)) => {
            assert_eq!(e.code, ErrorCode::INVALID_PARAMS, "{e:?}");
        }
        Err(other) => panic!("expected invalid_params McpError, got {other:?}"),
    }

    mcp_service.cancel().await.unwrap();
}

fn orders_library_json(ns: &str) -> serde_json::Value {
    serde_json::json!({
        "typeLibrary": {
            "id": {"namespace": ns, "slug": "shop.orders.v1", "version": 1},
            "title": "Order types",
            "files": [{
                "path": "shop/orders/v1/orders.proto",
                "content": "syntax = \"proto3\";\npackage shop.orders.v1;\nmessage OrderPlaced { string order_id = 1; int64 total_cents = 2; }\n"
            }]
        }
    })
}

fn order_placed_event_json(ns: &str) -> serde_json::Value {
    serde_json::json!({
        "event": {
            "id": {"namespace": ns, "slug": "order-placed", "version": 1},
            "title": "Order placed",
            "schema": {
                "@type": "type.googleapis.com/shop.orders.v1.OrderPlaced",
                "orderId": "o-1",
                "totalCents": "1250"
            }
        }
    })
}

async fn call_ok(
    client: &McpClient,
    tool: &'static str,
    args: serde_json::Map<String, serde_json::Value>,
) -> rmcp::model::CallToolResult {
    let result = client
        .call_tool(rmcp::model::CallToolRequestParams::new(tool).with_arguments(args))
        .await
        .unwrap_or_else(|e| panic!("{tool}: {e:?}"));
    assert!(!result.is_error.unwrap_or(false), "{tool}: {result:?}");
    result
}

#[tokio::test(flavor = "multi_thread")]
async fn json_tools_spell_schemas_with_tenant_types() {
    let (client, mcp_service, _grpc_endpoint) = start_mcp_client().await;

    let ns = "mcp-tenant-put";
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(&orders_library_json(ns).to_string()),
    )
    .await;
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(&order_placed_event_json(ns).to_string()),
    )
    .await;
    let got = call_ok(
        &client,
        "get_entity_json",
        args_obj(&[
            ("kind", serde_json::json!("event")),
            ("namespace", serde_json::json!(ns)),
            ("slug", serde_json::json!("order-placed")),
            ("version", serde_json::json!(1)),
        ]),
    )
    .await;
    let schema = &call_tool_result_text(&got)["json"]["event"]["schema"];
    assert_eq!(
        schema["@type"],
        serde_json::json!("type.googleapis.com/shop.orders.v1.OrderPlaced"),
        "{schema}"
    );
    assert_eq!(schema["orderId"], serde_json::json!("o-1"), "{schema}");

    let ns = "mcp-tenant-batch";
    let request = serde_json::json!({
        "ops": [
            {"put": {"entity": order_placed_event_json(ns)}},
            {"put": {"entity": orders_library_json(ns)}},
        ]
    });
    call_ok(
        &client,
        "batch_mutate_json",
        args_obj(&[("request_json", serde_json::json!(request.to_string()))]),
    )
    .await;

    mcp_service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn architecture_resources_roundtrip_through_mcp_dispatch() {
    let (client, service, endpoint) = start_mcp_client().await;
    let mut grpc = grpc_client(&endpoint).await;
    let ns = "mcp-architecture";
    let entities = [
        pb::entity::Kind::ReadModel(pb::ReadModel {
            id: Some(id(ns, "order-feed", 2)),
            title: "Order feed".into(),
            ..Default::default()
        }),
        pb::entity::Kind::Processor(pb::Processor {
            id: Some(id(ns, "order-intake", 1)),
            title: "Order intake".into(),
            ..Default::default()
        }),
        pb::entity::Kind::AutomationSlice(pb::AutomationSlice {
            id: Some(id(ns, "observe-orders", 3)),
            title: "Observe orders".into(),
            source_read_models: vec![pb::ReadModelEdge {
                read_model: Some(pb::ReadModelRef {
                    id: Some(id(ns, "order-feed", 2)),
                }),
                ..Default::default()
            }],
            processor: Some(pb::ProcessorEdge {
                processor: Some(pb::ProcessorRef {
                    id: Some(id(ns, "order-intake", 1)),
                }),
                ..Default::default()
            }),
            ..Default::default()
        }),
    ];
    let mut owner = None;
    for kind in entities {
        owner = grpc
            .put_entity(pb::PutEntityRequest {
                entity: Some(pb::Entity {
                    kind: Some(kind),
                    ..Default::default()
                }),
                create_only: true,
                ..Default::default()
            })
            .await
            .unwrap()
            .into_inner()
            .entity;
    }
    let owner = owner.unwrap();
    let Some(pb::entity::Kind::AutomationSlice(slice)) = &owner.kind else {
        panic!("expected observation owner")
    };
    let source_id = &slice.source_read_models[0]
        .connection_id
        .as_ref()
        .unwrap()
        .value;
    let selector = serde_json::json!({
        "owner": {"kind": "ENTITY_KIND_AUTOMATION_SLICE", "id": {"namespace": ns, "slug": "observe-orders", "version": "3"}},
        "ownerUid": owner.system.as_ref().unwrap().uid,
        "id": {"value": source_id}
    });
    let resources = [
        (
            "channel",
            "channel",
            "delivery",
            serde_json::json!({
                "channel": {
                    "id": {"namespace": ns, "slug": "delivery", "version": "1"},
                    "title": "Order delivery",
                    "bindings": [{"observation": selector}]
                }
            }),
        ),
        (
            "data_store",
            "dataStore",
            "cache",
            serde_json::json!({
                "dataStore": {
                    "id": {"namespace": ns, "slug": "cache", "version": "1"},
                    "title": "Order cache", "storeClass": {"known": "KNOWN_CACHE"},
                    "authoritative": false,
                    "attachments": [{"readModel": {"id": {"namespace": ns, "slug": "order-feed", "version": "2"}}}]
                }
            }),
        ),
    ];
    for (kind, body, slug, resource) in resources {
        call_ok(
            &client,
            "put_entity_json",
            put_entity_json_args(&resource.to_string()),
        )
        .await;
        let got = call_ok(
            &client,
            "get_entity_json",
            args_obj(&[
                ("kind", serde_json::json!(kind)),
                ("namespace", serde_json::json!(ns)),
                ("slug", serde_json::json!(slug)),
                ("version", serde_json::json!(1)),
            ]),
        )
        .await;
        let response = call_tool_result_text(&got);
        let entity = &response["json"];
        assert_ne!(entity["system"]["uid"].as_str().unwrap(), "");
        let row = &entity[body];
        if kind == "channel" {
            let binding = &row["bindings"][0];
            let binding_id = binding["connectionId"]["value"].as_str().unwrap();
            assert_ne!(binding_id, "");
            assert_ne!(binding_id, source_id);
            assert_eq!(binding["observation"], selector);
        } else {
            assert_eq!(row["authoritative"], false);
            let attachment = &row["attachments"][0];
            assert_ne!(attachment["connectionId"]["value"].as_str().unwrap(), "");
            assert_eq!(
                attachment["readModel"],
                resource[body]["attachments"][0]["readModel"]
            );
        }
    }
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn specification_mcp_roundtrip_preserves_stored_members_associations_and_artifact_bytes() {
    let (client, service, endpoint) = start_mcp_client().await;
    let ns = "mcp-specification";
    for resource in [
        serde_json::json!({"readModel": {"id": {"namespace": ns, "slug": "receipt", "version": "2"}, "title": "Receipt"}}),
        serde_json::json!({"component": {"id": {"namespace": ns, "slug": "gateway", "version": "1"}, "title": "Gateway"}}),
    ] {
        call_ok(
            &client,
            "put_entity_json",
            put_entity_json_args(&resource.to_string()),
        )
        .await;
    }
    let artifact_id = "11111111-1111-4111-8111-111111111111";
    let schema_id = "22222222-2222-4222-8222-222222222222";
    let message_id = "33333333-3333-4333-8333-333333333333";
    let operation_id = "44444444-4444-4444-8444-444444444444";
    let content = "{\"type\":\"object\"}\r\n";
    let digest = "6f8f8b83ea6711930c12c3c32001521787644432b59f31251b32aefe9f0d494d";
    let spec = serde_json::json!({
        "title": "Order contract",
        "artifacts": [{"memberId": {"value": artifact_id}, "name": {"value": "Order source"},
            "path": {"value": "contracts/order.json"}, "format": {"known": "KNOWN_JSON_SCHEMA"},
            "formatVersion": {"value": "2020-12"}, "mediaType": {"value": "application/schema+json"},
            "content": content, "digest": {"sha256": digest}}],
        "schemas": [{"memberId": {"value": schema_id}, "name": {"value": "Order shape"},
            "definition": {"artifact": {"artifactId": {"value": artifact_id}, "expectedDigest": {"sha256": digest}},
                "selector": {"syntax": "json-pointer", "value": "/$defs/Order"}}}],
        "messages": [{"memberId": {"value": message_id}, "name": {"value": "Order message"},
            "schemas": [{"role": "ROLE_PAYLOAD", "localSchema": {"value": schema_id}}],
            "mapping": {"readModel": {"id": {"namespace": ns, "slug": "receipt", "version": "2"}}}}],
        "operations": [{"memberId": {"value": operation_id}, "name": {"value": "Submit"},
            "binding": {"http": {"method": "POST", "path": "/orders", "responseStatusCodes": [201]}},
            "messages": [
                {"role": "ROLE_REQUEST", "messageId": {"value": message_id}},
                {"role": "ROLE_RESPONSE", "messageId": {"value": message_id}}]}],
        "exposures": [{"provider": {"component": {"id": {"namespace": ns, "slug": "gateway", "version": "1"}}},
            "operationId": {"value": operation_id}}],
        "usages": [{"caller": {"component": {"id": {"namespace": ns, "slug": "gateway", "version": "1"}}},
            "operationId": {"value": operation_id}}]
    });

    let mut resource = spec;
    resource["id"] = serde_json::json!({"namespace": ns, "slug": "orders", "version": "1"});
    let resource = serde_json::json!({"specification": resource});
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(&resource.to_string()),
    )
    .await;
    let get_args = args_obj(&[
        ("kind", serde_json::json!("Specification")),
        ("namespace", serde_json::json!(ns)),
        ("slug", serde_json::json!("orders")),
        ("version", serde_json::json!(1)),
    ]);
    let got = call_ok(&client, "get_entity_json", get_args.clone()).await;
    let before = call_tool_result_text(&got);
    let contract = &before["json"]["specification"];
    assert_eq!(
        contract["artifacts"][0]["content"]
            .as_str()
            .unwrap()
            .as_bytes(),
        content.as_bytes()
    );
    assert_eq!(contract["artifacts"][0]["digest"]["sha256"], digest);
    assert_eq!(
        contract["operations"][0]["messages"][0]["messageId"]["value"],
        message_id
    );
    assert_eq!(
        contract["operations"][0]["messages"][1]["messageId"]["value"],
        message_id
    );
    let mut ids = std::collections::HashSet::new();
    for occurrence in [
        &contract["schemas"][0]["definition"],
        &contract["messages"][0]["schemas"][0],
        &contract["messages"][0]["mapping"],
        &contract["operations"][0]["messages"][0],
        &contract["operations"][0]["messages"][1],
        &contract["exposures"][0],
        &contract["usages"][0],
    ] {
        let id = occurrence["connectionId"]["value"].as_str().unwrap();
        assert_ne!(id, "");
        assert!(ids.insert(id));
    }
    let spec_uid = before["json"]["system"]["uid"].as_str().unwrap();
    let spec_ref = serde_json::json!({"id": {"namespace": ns, "slug": "orders", "version": "1"}});
    let external = |connection: &serde_json::Value| {
        serde_json::json!({
            "owner": {"kind": "ENTITY_KIND_SPECIFICATION", "id": spec_ref["id"]},
            "ownerUid": spec_uid, "id": connection,
        })
    };
    let operation_ref = serde_json::json!({"specification": spec_ref, "ownerUid": spec_uid,
        "kind": "CONTRACT_MEMBER_KIND_OPERATION", "memberId": {"value": operation_id}});
    let response_ref = external(&contract["operations"][0]["messages"][1]["connectionId"]);
    let provider_ref = external(&contract["exposures"][0]["connectionId"]);
    let access = |provider: bool| {
        let mut operation =
            serde_json::json!({"operation": operation_ref, "response": response_ref});
        if provider {
            operation["providerExposure"] = provider_ref.clone();
        }
        serde_json::json!({"operation": operation})
    };
    let offering = serde_json::json!({"dataProduct": {
        "id": {"namespace": ns, "slug": "offering", "version": "1"}, "title": "Receipt offering",
        "outputs": [{"name": {"value": "Receipt"},
            "data": {"readModel": {"id": {"namespace": ns, "slug": "receipt", "version": "2"}}},
            "contract": {"contractType": {"schema": {"specification": spec_ref, "ownerUid": spec_uid,
                "kind": "CONTRACT_MEMBER_KIND_SCHEMA", "memberId": {"value": schema_id}},
                "expectedArtifactId": {"value": artifact_id}, "expectedDigest": {"sha256": digest},
                "expectedSelector": {"syntax": "json-pointer", "value": "/$defs/Order"}}},
            "access": [access(true), access(false), access(true)]}]
    }});
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(&offering.to_string()),
    )
    .await;
    let product_args = args_obj(&[
        ("kind", serde_json::json!("DataProduct")),
        ("namespace", serde_json::json!(ns)),
        ("slug", serde_json::json!("offering")),
        ("version", serde_json::json!(1)),
    ]);
    let product_before =
        call_tool_result_text(&call_ok(&client, "get_entity_json", product_args.clone()).await);
    let checked = call_tool_result_text(
        &call_ok(&client, "inspect_data_product", product_args.clone()).await,
    );
    assert_eq!(checked["offering"], "DATA_PRODUCT_OFFERING_STATE_MAPPED");
    let access_states = checked["ports"][0]["access"].as_array().unwrap();
    assert_eq!(access_states.len(), 3);
    assert_eq!(
        access_states[0]["state"],
        "DATA_PRODUCT_SELECTION_STATE_RESOLVED"
    );
    assert_eq!(
        access_states[1]["provider"],
        "DATA_PRODUCT_SELECTION_STATE_UNDECLARED"
    );
    assert_ne!(
        access_states[0]["declaration"]["connectionId"],
        access_states[2]["declaration"]["connectionId"]
    );
    let exported = call_ok(
        &client,
        "export_namespace",
        args_obj(&[("namespace", serde_json::json!(ns))]),
    )
    .await;
    let exported = call_tool_result_text(&exported);
    assert_eq!(exported["skipped"], serde_json::json!([]));
    let yaml = exported["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n---\n");
    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", serde_json::json!(yaml))]),
    )
    .await;
    let after = call_ok(&client, "get_entity_json", get_args).await;
    assert_eq!(before, call_tool_result_text(&after));
    assert_eq!(
        product_before,
        call_tool_result_text(&call_ok(&client, "get_entity_json", product_args).await)
    );

    let mut grpc = grpc_client(&endpoint).await;
    let stored = grpc
        .get_entity(pb::GetEntityRequest {
            kind: pb::EntityKind::Specification as i32,
            id: Some(id(ns, "orders", 1)),
        })
        .await
        .unwrap()
        .into_inner()
        .entity
        .unwrap();
    let Some(pb::entity::Kind::Specification(contract)) = stored.kind else {
        panic!("expected Specification")
    };
    assert_eq!(contract.artifacts[0].content.as_bytes(), content.as_bytes());
    assert_eq!(
        contract.artifacts[0].member_id.as_ref().unwrap().value,
        artifact_id
    );
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn data_product_mcp_authoring_export_reapply_and_checked_inspection() {
    let (client, service, _) = start_mcp_client().await;
    let ns = "mcp-data-product";
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(
            &serde_json::json!({"readModel": {
                "id": {"namespace": ns, "slug": "receipt", "version": "2"}, "title": "Receipt"
            }})
            .to_string(),
        ),
    )
    .await;
    let input_id = "11111111-1111-4111-8111-111111111111";
    let product = serde_json::json!({"dataProduct": {
        "id": {"namespace": ns, "slug": "offering", "version": "1"}, "title": "Offering",
        "inputs": [
            {"portId": {"value": input_id}, "name": {"value": "Receipt input"}, "data": {"readModel": {"id": {"namespace": ns, "slug": "receipt", "version": "2"}}}},
            {"name": {"value": "Repeated input"}, "data": {"readModel": {"id": {"namespace": ns, "slug": "receipt", "version": "2"}}}},
            {"name": {"value": "Unknown input"}}
        ],
        "outputs": [
            {"name": {"value": "Receipt"}, "data": {"readModel": {"id": {"namespace": ns, "slug": "receipt", "version": "2"}}}, "derivedFrom": {"inputs": [{"inputPortId": {"value": input_id}}]}},
            {"name": {"value": "Explicit empty"}, "derivedFrom": {}},
            {"name": {"value": "Unknown lineage"}}
        ]
    }});
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(&product.to_string()),
    )
    .await;
    let args = args_obj(&[
        ("kind", serde_json::json!("data_product")),
        ("namespace", serde_json::json!(ns)),
        ("slug", serde_json::json!("offering")),
        ("version", serde_json::json!(1)),
    ]);
    let before = call_tool_result_text(&call_ok(&client, "get_entity_json", args.clone()).await);
    let product = &before["json"]["dataProduct"];
    assert_eq!(product["inputs"][0]["portId"]["value"], input_id);
    assert_ne!(
        product["inputs"][0]["data"]["connectionId"],
        product["inputs"][1]["data"]["connectionId"]
    );
    assert_eq!(
        product["outputs"][0]["data"]["readModel"]["id"]["version"],
        "2"
    );
    assert_eq!(product["outputs"][1]["derivedFrom"], serde_json::json!({}));
    assert!(product["outputs"][2].get("derivedFrom").is_none());
    let inspection =
        call_tool_result_text(&call_ok(&client, "inspect_data_product", args.clone()).await);
    assert_eq!(inspection["product"], *product);
    assert!(inspection["scope"].is_object());
    assert_eq!(inspection["ports"].as_array().unwrap().len(), 6);
    let exported = call_tool_result_text(
        &call_ok(
            &client,
            "export_namespace",
            args_obj(&[("namespace", serde_json::json!(ns))]),
        )
        .await,
    );
    let yaml = exported["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n---\n");
    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", serde_json::json!(yaml))]),
    )
    .await;
    let after = call_tool_result_text(&call_ok(&client, "get_entity_json", args).await);
    assert_eq!(before, after);
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn responsibility_mcp_native_authoring_queries_and_reapply_preserve_provenance() {
    let (client, service, _) = start_mcp_client().await;
    let ns = "mcp-directory";
    let id = |slug| serde_json::json!({"namespace":ns,"slug":slug,"version":"1"});
    let person = serde_json::json!({"id":id("person")});
    let team = serde_json::json!({"id":id("team")});
    call_ok(&client,"put_entity_json",put_entity_json_args(&serde_json::json!({"person":{"id":id("person"),"title":{"value":"Person"},"contacts":[{"email":{"value":"catalog@example.test"}}]}}).to_string())).await;
    call_ok(&client,"put_entity_json",put_entity_json_args(&serde_json::json!({"team":{"id":id("team"),"title":{"value":"Team"},"members":[{"person":person}],"responsibilities":[{"kind":"RESPONSIBILITY_KIND_CONTACT","subject":{"entity":{"kind":"ENTITY_KIND_PERSON","id":id("person")}}}]}}).to_string())).await;
    let args = args_obj(&[
        ("kind", serde_json::json!("team")),
        ("namespace", serde_json::json!(ns)),
        ("slug", serde_json::json!("team")),
        ("version", serde_json::json!(1)),
    ]);
    let before = call_tool_result_text(&call_ok(&client, "get_entity_json", args.clone()).await);
    assert!(before["json"]["team"]["members"][0]["connectionId"]["value"].is_string());
    for (tool, request, field) in [
        (
            "list_subject_assignments",
            serde_json::json!({"subject":{"entity":{"kind":"ENTITY_KIND_PERSON","id":id("person")}}}),
            "assignments",
        ),
        (
            "list_assignee_responsibilities",
            serde_json::json!({"assignee":{"team":team}}),
            "assignments",
        ),
        (
            "list_team_members",
            serde_json::json!({"team":team}),
            "memberships",
        ),
        (
            "list_person_teams",
            serde_json::json!({"person":person}),
            "memberships",
        ),
        (
            "get_team_contacts",
            serde_json::json!({"team":team,"includeMembers":true}),
            "memberContacts",
        ),
    ] {
        let result = call_tool_result_text(
            &call_ok(&client, tool, args_obj(&[("request_json", request)])).await,
        );
        assert_eq!(
            result[field].as_array().unwrap().len(),
            1,
            "{tool}: {result}"
        );
        assert!(result["scope"].is_object());
    }
    let exported = call_tool_result_text(
        &call_ok(
            &client,
            "export_namespace",
            args_obj(&[("namespace", serde_json::json!(ns))]),
        )
        .await,
    );
    let yaml = exported["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n---\n");
    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", serde_json::json!(yaml))]),
    )
    .await;
    assert_eq!(
        before,
        call_tool_result_text(&call_ok(&client, "get_entity_json", args).await)
    );
    for request in [
        serde_json::json!({"unknown":true}),
        serde_json::json!({"team":{"id":{"namespace":ns,"slug":"team","version":"0"}}}),
        serde_json::json!({"team":{"id":{"namespace":ns,"slug":"team","version":"1"}},"padding":"x".repeat(trogon_atlas_mcp::server::MAX_JSON_BYTES)}),
    ] {
        let error = client
            .call_tool(
                rmcp::model::CallToolRequestParams::new("list_team_members")
                    .with_arguments(args_obj(&[("request_json", request)])),
            )
            .await
            .unwrap_err();
        match error {
            rmcp::ServiceError::McpError(error) => {
                assert_eq!(error.code, ErrorCode::INVALID_PARAMS, "{error:?}");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
    service.cancel().await.unwrap();
}

#[test]
fn responsibility_query_budget_error_preserves_structured_public_classification() {
    let error = classify_status(&tonic::Status::resource_exhausted("private backend detail"));
    assert_eq!(error.code, ErrorCode::INVALID_PARAMS);
    let data = error.data.unwrap();
    assert_eq!(data["code"], "RESOURCE_EXHAUSTED");
    assert_eq!(data["category"], "validation");
    assert_eq!(data["next_action"], "fix_input");
    assert!(!error.message.contains("private backend detail"));
}

#[tokio::test(flavor = "multi_thread")]
async fn architectural_relationship_mcp_native_authoring_queries_and_export_preserve_occurrences() {
    use serde_json::json;
    let (client, service, _) = start_mcp_client().await;
    let ns = "mcp-architecture";
    let id = |slug: &str, version: &str| json!({"namespace":ns,"slug":slug,"version":version});
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(
            &json!({"externalSystem":{"id":id("provider","9007199254740993"),"title":"Provider"}})
                .to_string(),
        ),
    )
    .await;
    let relationship = json!({"target":{"externalSystem":{"id":id("provider","9007199254740993")}},"label":{"value":"submits orders"},"doc":{"value":"Architectural intent"}});
    call_ok(&client, "put_entity_json", put_entity_json_args(&json!({"component":{"id":id("checkout","1"),"title":"Checkout","relationships":[relationship.clone(),relationship]}}).to_string())).await;
    let args = args_obj(&[
        ("kind", json!("component")),
        ("namespace", json!(ns)),
        ("slug", json!("checkout")),
        ("version", json!(1)),
    ]);
    let before = call_tool_result_text(&call_ok(&client, "get_entity_json", args.clone()).await);
    let body = &before["json"];
    let relationships = body["component"]["relationships"].as_array().unwrap();
    assert_eq!(relationships.len(), 2);
    assert_ne!(
        relationships[0]["connectionId"],
        relationships[1]["connectionId"]
    );
    assert_eq!(
        relationships[0]["target"]["externalSystem"]["id"]["version"],
        "9007199254740993"
    );
    let subject = |index: usize| json!({"connection":{"owner":{"kind":"ENTITY_KIND_COMPONENT","id":id("checkout","1")},"ownerUid":body["system"]["uid"],"id":relationships[index]["connectionId"]}});
    call_ok(&client, "put_entity_json", put_entity_json_args(&json!({"team":{"id":id("team","1"),"title":{"value":"Operators"},"responsibilities":[{"kind":"RESPONSIBILITY_KIND_CONTACT","subject":subject(0)}]}}).to_string())).await;
    for index in 0..2 {
        let result = call_tool_result_text(
            &call_ok(
                &client,
                "list_subject_assignments",
                args_obj(&[("request_json", json!({"subject":subject(index)}))]),
            )
            .await,
        );
        assert_eq!(
            result["assignments"].as_array().map_or(0, Vec::len),
            usize::from(index == 0),
            "{result}"
        );
        assert!(result["scope"].is_object());
    }
    let exported = call_tool_result_text(
        &call_ok(
            &client,
            "export_namespace",
            args_obj(&[("namespace", json!(ns))]),
        )
        .await,
    );
    let yaml = exported["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n---\n");
    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", json!(yaml))]),
    )
    .await;
    assert_eq!(
        before,
        call_tool_result_text(&call_ok(&client, "get_entity_json", args).await)
    );
    let error = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("list_subject_assignments").with_arguments(
                args_obj(&[(
                    "request_json",
                    json!({"subject":{"connection":{"ownerUid":false}}}),
                )]),
            ),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(error, rmcp::ServiceError::McpError(error) if error.code == ErrorCode::INVALID_PARAMS)
    );
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn communication_mcp_native_authoring_queries_and_export_preserve_occurrences() {
    use serde_json::json;
    let (client, service, _) = start_mcp_client().await;
    let ns = "mcp-communication";
    let id = |slug: &str, version: &str| json!({"namespace":ns,"slug":slug,"version":version});
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(
            &json!({"externalSystem":{"id":id("provider","9007199254740993"),"title":"Provider"}})
                .to_string(),
        ),
    )
    .await;
    call_ok(&client,"put_entity_json",put_entity_json_args(&json!({"specification":{"id":id("messages","9007199254740993"),"title":"Messages","messages":[{"name":{"value":"order-hint"}},{"name":{"value":"other-hint"}}]}}).to_string())).await;
    let specification = call_tool_result_text(
        &call_ok(
            &client,
            "get_entity_json",
            args_obj(&[
                ("kind", json!("specification")),
                ("namespace", json!(ns)),
                ("slug", json!("messages")),
                ("version", json!(9_007_199_254_740_993_u64)),
            ]),
        )
        .await,
    );
    let specification = &specification["json"];
    let selection = json!({"specification":{"id":id("messages","9007199254740993")},"ownerUid":specification["system"]["uid"],"kind":"CONTRACT_MEMBER_KIND_MESSAGE","memberId":specification["specification"]["messages"][0]["memberId"]});
    let declaration = json!({"direction":"COMMUNICATION_DIRECTION_RECEIVE","peer":{"externalSystem":{"id":id("provider","9007199254740993")}},"message":selection,"label":{"value":"Order hint"},"condition":{"value":"when approved"}});
    let owner = json!({"component":{"id":id("checkout","1"),"title":"Checkout","communications":[declaration.clone(),declaration]}});
    let mut preview = put_entity_json_args(&owner.to_string());
    preview.insert("validate_only".into(), json!(true));
    call_ok(&client, "put_entity_json", preview).await;
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(&owner.to_string()),
    )
    .await;
    let args = args_obj(&[
        ("kind", json!("component")),
        ("namespace", json!(ns)),
        ("slug", json!("checkout")),
        ("version", json!(1)),
    ]);
    let before = call_tool_result_text(&call_ok(&client, "get_entity_json", args.clone()).await);
    let body = &before["json"];
    let relationships = body["component"]["communications"].as_array().unwrap();
    assert_eq!(relationships.len(), 2);
    assert_ne!(
        relationships[0]["connectionId"],
        relationships[1]["connectionId"]
    );
    assert_eq!(
        relationships[0]["peer"]["externalSystem"]["id"]["version"],
        "9007199254740993"
    );
    assert_eq!(relationships[0]["message"], selection);
    assert_eq!(
        relationships[0]["direction"],
        "COMMUNICATION_DIRECTION_RECEIVE"
    );
    assert_eq!(relationships[0]["condition"]["value"], "when approved");
    let subject = |index: usize| json!({"connection":{"owner":{"kind":"ENTITY_KIND_COMPONENT","id":id("checkout","1")},"ownerUid":body["system"]["uid"],"id":relationships[index]["connectionId"]}});
    call_ok(&client, "put_entity_json", put_entity_json_args(&json!({"team":{"id":id("team","1"),"title":{"value":"Operators"},"responsibilities":[{"kind":"RESPONSIBILITY_KIND_CONTACT","subject":subject(0)}]}}).to_string())).await;
    for index in 0..2 {
        let result = call_tool_result_text(
            &call_ok(
                &client,
                "list_subject_assignments",
                args_obj(&[("request_json", json!({"subject":subject(index)}))]),
            )
            .await,
        );
        assert_eq!(
            result["assignments"].as_array().map_or(0, Vec::len),
            usize::from(index == 0),
            "{result}"
        );
        assert!(result["scope"].is_object());
    }
    let exported = call_tool_result_text(
        &call_ok(
            &client,
            "export_namespace",
            args_obj(&[("namespace", json!(ns))]),
        )
        .await,
    );
    assert_eq!(exported["skipped"], json!([]));
    let yaml = exported["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n---\n");
    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", json!(yaml))]),
    )
    .await;
    assert_eq!(
        before,
        call_tool_result_text(&call_ok(&client, "get_entity_json", args).await)
    );
    let error = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("list_subject_assignments").with_arguments(
                args_obj(&[(
                    "request_json",
                    json!({"subject":{"connection":{"ownerUid":false}}}),
                )]),
            ),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(error, rmcp::ServiceError::McpError(error) if error.code == ErrorCode::INVALID_PARAMS)
    );
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn message_claims_mcp_native_authoring_preserves_every_leaf_through_export_reapply() {
    use serde_json::{json, Value};
    let (client, service, _) = start_mcp_client().await;
    let ns = "mcp-message-claims";
    let spec_version = "9007199254740993";
    let channel_version = "18446744073709551615";
    let manifest = |kind: &str, name: &str, version: Option<&str>, spec: Value| {
        let api =
            trogon_atlas_client::manifest::api_version(pb::canonical::parse_kind(kind).unwrap())
                .unwrap();
        let mut metadata = json!({"namespace": ns, "name": name});
        if let Some(version) = version {
            metadata["version"] = json!(version);
        }
        json!({"apiVersion": api, "kind": kind, "metadata": metadata, "spec": spec}).to_string()
    };
    let apply = |documents: Vec<String>| {
        call_ok(
            &client,
            "apply_manifests",
            args_obj(&[("manifests_yaml", json!(documents.join("\n---\n")))]),
        )
    };
    apply(vec![
        manifest(
            "Schema",
            "order",
            None,
            json!({"fields":[{"name":"customer","type":{"object":{"fields":[{"name":"name","type":{"string":{}}}]}}}]}),
        ),
        manifest(
            "Specification",
            "messages",
            Some(spec_version),
            json!({"title":"Messages","messages":[
                {"name":{"value":"order-placed"},"schemas":[{"role":"ROLE_PAYLOAD","schema":{"id":{"namespace":ns,"slug":"order","version":"1"}}}]},
                {"name":{"value":"order-shipped"}}
            ]}),
        ),
        manifest("ReadModel", "order-feed", Some("2"), json!({"title":"Order feed"})),
        manifest("Processor", "order-intake", None, json!({"title":"Order intake"})),
        manifest(
            "AutomationSlice",
            "observe-orders",
            Some("3"),
            json!({"title":"Observe orders","sourceReadModels":["order-feed@2"],"processor":"order-intake"}),
        ),
    ])
    .await;
    let fetch = |kind: &'static str, slug: &'static str, version: u64| {
        let client = &client;
        async move {
            call_tool_result_text(
                &call_ok(
                    client,
                    "get_entity_json",
                    args_obj(&[
                        ("kind", json!(kind)),
                        ("namespace", json!(ns)),
                        ("slug", json!(slug)),
                        ("version", json!(version)),
                    ]),
                )
                .await,
            )
        }
    };
    let slice = fetch("automation_slice", "observe-orders", 3).await;
    let observation = json!({
        "owner":{"kind":"ENTITY_KIND_AUTOMATION_SLICE","id":{"namespace":ns,"slug":"observe-orders","version":"3"}},
        "ownerUid":slice["json"]["system"]["uid"],
        "id":slice["json"]["automationSlice"]["sourceReadModels"][0]["connectionId"]
    });
    apply(vec![manifest(
        "Channel",
        "orders",
        Some(channel_version),
        json!({"title":"Orders",
            "address":{"template":"orders/{tenant}","parameters":[{"name":{"value":"tenant"},"allowedValues":{"values":["","eu"]}}]},
            "bindings":[{"observation":observation,"parameterValues":{"tenant":"eu"}}]}),
    )])
    .await;

    let specification = fetch("specification", "messages", 9_007_199_254_740_993).await;
    let contract = &specification["json"]["specification"];
    let specification_ref = json!({"id":{"namespace":ns,"slug":"messages","version":spec_version}});
    let message = |member: &Value| json!({"specification":specification_ref,"ownerUid":specification["json"]["system"]["uid"],"kind":"CONTRACT_MEMBER_KIND_MESSAGE","memberId":member});
    let placed = &contract["messages"][0]["memberId"];
    let shipped = &contract["messages"][1]["memberId"];
    let binding_id = &contract["messages"][0]["schemas"][0]["connectionId"];
    let send = json!({"direction":"COMMUNICATION_DIRECTION_SEND","message":message(placed)});
    let receive = json!({"direction":"COMMUNICATION_DIRECTION_RECEIVE","message":message(shipped)});
    let owner_id = json!({"namespace":ns,"slug":"checkout","version":"1"});
    let owner = |claims: Value| json!({"component":{"id":owner_id,"title":"Checkout","messageClaims":claims}});
    let put = |entity: &Value, validate_only: bool| {
        let mut arguments = put_entity_json_args(&entity.to_string());
        if validate_only {
            arguments.insert("validate_only".into(), json!(true));
        }
        client.call_tool(
            rmcp::model::CallToolRequestParams::new("put_entity_json").with_arguments(arguments),
        )
    };

    let staged = owner(json!({"claims":[send, send, receive]}));
    let preview = put(&staged, true).await.unwrap();
    assert!(!preview.is_error.unwrap_or(false));
    assert!(
        client
            .call_tool(
                rmcp::model::CallToolRequestParams::new("get_entity_json").with_arguments(
                    args_obj(&[
                        ("kind", json!("component")),
                        ("namespace", json!(ns)),
                        ("slug", json!("checkout")),
                        ("version", json!(1)),
                    ])
                ),
            )
            .await
            .is_err(),
        "preview created the owner"
    );
    put(&staged, false).await.unwrap();
    let first = fetch("component", "checkout", 1).await;
    let claims = first["json"]["component"]["messageClaims"]["claims"]
        .as_array()
        .unwrap();
    assert_eq!(claims.len(), 3);
    let ids: Vec<Value> = claims
        .iter()
        .map(|claim| claim["connectionId"].clone())
        .collect();
    assert!(ids
        .iter()
        .all(|id| id["value"].as_str().is_some_and(|value| !value.is_empty())));
    assert_eq!(
        ids.iter()
            .map(Value::to_string)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3,
        "equal claims must receive distinct returned IDs"
    );

    let with_id = |claim: &Value, index: usize| {
        let mut claim = claim.clone();
        claim["connectionId"] = ids[index].clone();
        claim
    };
    let full_claims = json!({
        "claims":[with_id(&send, 0), with_id(&send, 1), with_id(&receive, 2)],
        "routes":[
            {"claimId":ids[0],"channel":{"id":{"namespace":ns,"slug":"orders","version":channel_version}},"parameterValues":{"tenant":""}},
            {"claimId":ids[0],"channel":{"id":{"namespace":ns,"slug":"orders","version":channel_version}},"parameterValues":{"tenant":"eu"},"deliveryMode":"CLAIM_DELIVERY_MODE_PUSH_PULL"}
        ],
        "triggers":[{"claimId":ids[2],"message":message(placed),"condition":{"value":"when shipped"}}],
        "fieldSelections":[{"claimId":ids[0],
            "binding":{"owner":{"kind":"ENTITY_KIND_SPECIFICATION","id":{"namespace":ns,"slug":"messages","version":spec_version}},"ownerUid":specification["json"]["system"]["uid"],"id":binding_id},
            "selectors":[{"path":{"segments":["customer","name"]}},{"path":{"segments":["customer"]}}]}]
    });
    let full = owner(full_claims.clone());
    put(&full, true).await.unwrap();
    assert_eq!(
        first,
        fetch("component", "checkout", 1).await,
        "preview mutated the owner"
    );
    put(&full, false).await.unwrap();
    let before = fetch("component", "checkout", 1).await;
    let stored = &before["json"]["component"]["messageClaims"];
    assert_eq!(stored["claims"].as_array().unwrap().len(), 3);
    assert_eq!(stored["routes"].as_array().unwrap().len(), 2);
    assert_ne!(
        stored["routes"][0]["connectionId"],
        stored["routes"][1]["connectionId"]
    );
    assert!(stored["routes"][0].get("deliveryMode").is_none());
    assert_eq!(
        stored["routes"][1]["deliveryMode"],
        "CLAIM_DELIVERY_MODE_PUSH_PULL"
    );
    assert_eq!(stored["routes"][0]["parameterValues"]["tenant"], "");
    assert_eq!(
        stored["routes"][0]["channel"]["id"]["version"],
        channel_version
    );
    assert_eq!(stored["triggers"][0]["claimId"], ids[2]);
    assert!(stored["triggers"][0]["connectionId"].is_object());
    assert_eq!(
        stored["fieldSelections"][0]["binding"]["ownerUid"],
        specification["json"]["system"]["uid"]
    );
    assert_eq!(stored["fieldSelections"][0]["binding"]["id"], *binding_id);
    assert_eq!(
        stored["fieldSelections"][0]["selectors"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let exported = call_tool_result_text(
        &call_ok(
            &client,
            "export_namespace",
            args_obj(&[("namespace", json!(ns))]),
        )
        .await,
    );
    assert_eq!(exported["skipped"], json!([]));
    let yaml = exported["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n---\n");
    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", json!(yaml))]),
    )
    .await;
    assert_eq!(
        before,
        fetch("component", "checkout", 1).await,
        "no-op reapply changed UID, etag or IDs"
    );

    let mutate = |change: &dyn Fn(&mut Value)| {
        let mut claims = full_claims.clone();
        change(&mut claims);
        owner(claims)
    };
    let cases = [
        (
            "selector with no alternative",
            mutate(&|claims| claims["fieldSelections"][0]["selectors"] = json!([{}])),
        ),
        (
            "route to an undeclared claim",
            mutate(&|claims| claims["routes"][0]["claimId"] = json!({"value":"not-a-claim"})),
        ),
        (
            "trigger on a SEND claim",
            mutate(&|claims| claims["triggers"][0]["claimId"] = ids[0].clone()),
        ),
        (
            "channel parameter outside the allowed set",
            mutate(&|claims| claims["routes"][0]["parameterValues"]["tenant"] = json!("us")),
        ),
        (
            "native path that is not a schema field",
            mutate(&|claims| {
                claims["fieldSelections"][0]["selectors"] =
                    json!([{"path":{"segments":["customer","missing"]}}]);
            }),
        ),
        (
            "claims on a variant that cannot declare them",
            json!({"team":{"id":{"namespace":ns,"slug":"claims-team","version":"1"},"title":{"value":"Team"},"messageClaims":full_claims}}),
        ),
    ];
    for (name, candidate) in cases {
        let error = put(&candidate, false)
            .await
            .expect_err(&format!("{name} was accepted"));
        assert!(
            matches!(error, rmcp::ServiceError::McpError(ref error) if error.code == ErrorCode::INVALID_PARAMS),
            "{name}: {error:?}"
        );
        assert_eq!(
            before,
            fetch("component", "checkout", 1).await,
            "{name} changed stored state"
        );
    }
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn association_mcp_native_authoring_inspect_diff_export_and_reapply_preserve_identity() {
    use serde_json::json;
    let (client, service, _) = start_mcp_client().await;
    let ns = "mcp-association";
    let max = "18446744073709551615";
    let id = |slug: &str, version: &str| json!({"namespace":ns,"slug":slug,"version":version});
    let put = |value: serde_json::Value| {
        let client = &client;
        async move {
            call_ok(
                client,
                "put_entity_json",
                put_entity_json_args(&value.to_string()),
            )
            .await
        }
    };
    let get = |kind: &'static str, slug: &'static str, version: u64| {
        let client = &client;
        async move {
            call_tool_result_text(
                &call_ok(
                    client,
                    "get_entity_json",
                    args_obj(&[
                        ("kind", json!(kind)),
                        ("namespace", json!(ns)),
                        ("slug", json!(slug)),
                        ("version", json!(version)),
                    ]),
                )
                .await,
            )
        }
    };
    put(json!({"readModel":{"id":id("result","1"),"title":"Result"}})).await;
    put(json!({"processor":{"id":id("worker","1"),"title":"Worker"}})).await;
    put(json!({"automationSlice":{"id":id("observe","1"),"title":"Observe","sourceReadModels":[{"readModel":{"id":id("result","1")}}],"processor":{"processor":{"id":id("worker","1")}}}})).await;
    let slice = get("automation_slice", "observe", 1).await;
    let observation = json!({"owner":{"kind":"ENTITY_KIND_AUTOMATION_SLICE","id":id("observe","1")},"ownerUid":slice["json"]["system"]["uid"],"id":slice["json"]["automationSlice"]["sourceReadModels"][0]["connectionId"]});
    let channel = |slug: &str, version: &str, links: serde_json::Value| json!({"channel":{"id":id(slug,version),"title":slug,"bindings":[{"observation":observation}],"links":links}});
    put(channel("inner", max, json!([]))).await;
    let link = |kind: &str| json!({"kind":kind,"target":{"id":id("inner",max)}});
    let hub = channel(
        "hub",
        "1",
        json!([
            link("CHANNEL_LINK_KIND_COMPOSES"),
            link("CHANNEL_LINK_KIND_COMPOSES"),
            link("CHANNEL_LINK_KIND_ROUTES_TO")
        ]),
    );
    let mut preview = put_entity_json_args(&hub.to_string());
    preview.insert("validate_only".into(), json!(true));
    call_ok(&client, "put_entity_json", preview).await;
    put(hub).await;
    let self_link = channel(
        "loop",
        "1",
        json!([{"kind":"CHANNEL_LINK_KIND_COMPOSES","target":{"id":id("loop","1")}}]),
    );
    let error = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("put_entity_json")
                .with_arguments(put_entity_json_args(&self_link.to_string())),
        )
        .await;
    assert!(
        matches!(&error, Err(rmcp::ServiceError::McpError(error)) if error.code == ErrorCode::INVALID_PARAMS)
            || error.is_ok_and(|result| result.is_error.unwrap_or(false))
    );

    put(json!({"dataStore":{"id":id("warehouse","1"),"title":"Warehouse","storeClass":{"known":"KNOWN_CACHE"},"accessMode":"ACCESS_MODE_READ_WRITE","attachments":[{"readModel":{"id":id("result","1")}}]}})).await;
    let store = json!({"id":id("warehouse","1")});
    let claims = json!([
        {"store":store,"direction":"STORAGE_DIRECTION_READ"},
        {"store":store,"direction":"STORAGE_DIRECTION_WRITE"},
        {"store":store,"direction":"STORAGE_DIRECTION_WRITE"}
    ]);
    put(json!({"component":{"id":id("app","1"),"title":"App","storageClaims":claims}})).await;
    put(json!({"externalSystem":{"id":id("vendor","1"),"title":"Vendor","storageClaims":claims}}))
        .await;
    let port = "01930000-0000-7000-8000-0000000000aa";
    put(json!({"dataProduct":{"id":id("offering","1"),"title":"Offering","outputs":[{"portId":{"value":port},"name":{"value":"Result"}}],"storageClaims":[
        {"store":store,"direction":"STORAGE_DIRECTION_READ","portId":{"value":port}},
        {"store":store,"direction":"STORAGE_DIRECTION_WRITE"},
        {"store":store,"direction":"STORAGE_DIRECTION_WRITE"}]}})).await;

    let subjects: [(&str, &str, &str, &str); 4] = [
        ("channel", "hub", "channel", "links"),
        ("component", "app", "component", "storageClaims"),
        (
            "external_system",
            "vendor",
            "externalSystem",
            "storageClaims",
        ),
        ("data_product", "offering", "dataProduct", "storageClaims"),
    ];
    let mut before = Vec::new();
    for (kind, slug, field, collection) in subjects {
        let body = get(kind, slug, 1).await;
        let items = body["json"][field][collection].as_array().unwrap().clone();
        assert_eq!(items.len(), 3, "{slug}");
        let ids: Vec<_> = items
            .iter()
            .map(|item| item["connectionId"]["value"].clone())
            .collect();
        assert!(ids.iter().all(serde_json::Value::is_string), "{slug}");
        assert!(ids[0] != ids[1] && ids[1] != ids[2], "{slug}: {ids:?}");
        before.push((kind, slug, body));
    }
    let hub = &before[0].2["json"]["channel"]["links"];
    assert_eq!(hub[0]["target"]["id"]["version"], max);
    assert_eq!(hub[2]["kind"], "CHANNEL_LINK_KIND_ROUTES_TO");

    let exported = call_tool_result_text(
        &call_ok(
            &client,
            "export_namespace",
            args_obj(&[("namespace", json!(ns))]),
        )
        .await,
    );
    assert_eq!(exported["skipped"], json!([]));
    let yaml = exported["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|value| value.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n---\n");
    let diff = call_tool_result_text(
        &call_ok(
            &client,
            "diff_manifests",
            args_obj(&[("manifests_yaml", json!(yaml))]),
        )
        .await,
    );
    assert_eq!(diff["changed"], false, "{diff}");
    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", json!(yaml))]),
    )
    .await;
    for (kind, slug, body) in before {
        assert_eq!(
            body,
            get(kind, slug, 1).await,
            "{slug}: no-op reapply keeps uid, etag and ids"
        );
    }
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn association_mcp_round_trips_attachments_and_parameter_maps_diffs_real_changes_and_refuses_invalid_input(
) {
    use serde_json::json;
    let (client, service, _) = start_mcp_client().await;
    let ns = "mcp-association-diff";
    let max = "18446744073709551615";
    let id = |slug: &str, version: &str| json!({"namespace":ns,"slug":slug,"version":version});
    let put = |value: serde_json::Value| {
        let client = &client;
        async move {
            call_ok(
                client,
                "put_entity_json",
                put_entity_json_args(&value.to_string()),
            )
            .await
        }
    };
    let get = |kind: &'static str, slug: &'static str, version: u64| {
        let client = &client;
        async move {
            call_tool_result_text(
                &call_ok(
                    client,
                    "get_entity_json",
                    args_obj(&[
                        ("kind", json!(kind)),
                        ("namespace", json!(ns)),
                        ("slug", json!(slug)),
                        ("version", json!(version)),
                    ]),
                )
                .await,
            )
        }
    };
    let refused = |label: &'static str, value: serde_json::Value| {
        let client = &client;
        async move {
            let outcome = client
                .call_tool(
                    rmcp::model::CallToolRequestParams::new("put_entity_json")
                        .with_arguments(put_entity_json_args(&value.to_string())),
                )
                .await;
            match outcome {
                Err(rmcp::ServiceError::McpError(error)) => error.message.to_string(),
                Ok(result) if result.is_error.unwrap_or(false) => {
                    result.content[0].as_text().unwrap().text.clone()
                }
                other => panic!("{label} must be refused: {other:?}"),
            }
        }
    };
    put(json!({"readModel":{"id":id("result","1"),"title":"Result"}})).await;
    put(json!({"processor":{"id":id("worker","1"),"title":"Worker"}})).await;
    put(json!({"automationSlice":{"id":id("observe","1"),"title":"Observe","sourceReadModels":[{"readModel":{"id":id("result","1")}}],"processor":{"processor":{"id":id("worker","1")}}}})).await;
    let slice = get("automation_slice", "observe", 1).await;
    let observation = json!({"owner":{"kind":"ENTITY_KIND_AUTOMATION_SLICE","id":id("observe","1")},"ownerUid":slice["json"]["system"]["uid"],"id":slice["json"]["automationSlice"]["sourceReadModels"][0]["connectionId"]});
    put(json!({"channel":{"id":id("inner",max),"title":"inner",
        "address":{"template":"orders.{tenant}","parameters":[{"name":{"value":"tenant"},"allowedValues":{"values":["acme","globex"]}}]},
        "bindings":[{"observation":observation,"parameterValues":{"tenant":"acme"}}]}}))
    .await;
    let link = |kind: &str, tenant: &str| json!({"kind":kind,"target":{"id":id("inner",max)},"parameterValues":{"tenant":tenant}});
    let hub = |links: serde_json::Value| json!({"channel":{"id":id("hub","1"),"title":"hub","bindings":[{"observation":observation}],"links":links}});
    put(hub(json!([
        link("CHANNEL_LINK_KIND_COMPOSES", "acme"),
        link("CHANNEL_LINK_KIND_COMPOSES", "globex"),
        link("CHANNEL_LINK_KIND_ROUTES_TO", "acme")
    ])))
    .await;

    put(json!({"dataStore":{"id":id("warehouse","1"),"title":"Warehouse","storeClass":{"known":"KNOWN_CACHE"},"accessMode":"ACCESS_MODE_READ_WRITE","attachments":[{"readModel":{"id":id("result","1")}}]}})).await;
    let store_entity = get("data_store", "warehouse", 1).await;
    let attachment = json!({"owner":{"kind":"ENTITY_KIND_DATA_STORE","id":id("warehouse","1")},"ownerUid":store_entity["json"]["system"]["uid"],"id":store_entity["json"]["dataStore"]["attachments"][0]["connectionId"]});
    let store = json!({"id":id("warehouse","1")});
    let port = "01930000-0000-7000-8000-0000000000aa";
    let component = |claims: serde_json::Value| json!({"component":{"id":id("app","1"),"title":"App","storageClaims":claims}});
    put(component(json!([
        {"store":store,"direction":"STORAGE_DIRECTION_READ","attachment":attachment},
        {"store":store,"direction":"STORAGE_DIRECTION_WRITE"}
    ])))
    .await;
    put(json!({"dataProduct":{"id":id("offering","1"),"title":"Offering","outputs":[{"portId":{"value":port},"name":{"value":"Result"}}],"storageClaims":[
        {"store":store,"direction":"STORAGE_DIRECTION_READ","portId":{"value":port},"attachment":attachment}]}})).await;

    let stored_hub = get("channel", "hub", 1).await;
    let links = stored_hub["json"]["channel"]["links"].as_array().unwrap();
    assert_eq!(links.len(), 3);
    assert!(links
        .iter()
        .all(|item| item["target"]["id"]["version"] == max));
    let tenants: Vec<_> = links
        .iter()
        .map(|item| item["parameterValues"]["tenant"].clone())
        .collect();
    assert_eq!(tenants, [json!("acme"), json!("globex"), json!("acme")]);
    for (kind, slug, field) in [
        ("component", "app", "component"),
        ("data_product", "offering", "dataProduct"),
    ] {
        let body = get(kind, slug, 1).await;
        assert_eq!(
            body["json"][field]["storageClaims"][0]["attachment"]["id"], attachment["id"],
            "{slug}"
        );
        assert_eq!(
            body["json"][field]["storageClaims"][0]["attachment"]["ownerUid"],
            attachment["ownerUid"],
            "{slug}"
        );
    }
    let offering = get("data_product", "offering", 1).await;
    assert_eq!(
        offering["json"]["dataProduct"]["storageClaims"][0]["portId"]["value"],
        port
    );

    let exported = call_tool_result_text(
        &call_ok(
            &client,
            "export_namespace",
            args_obj(&[("namespace", json!(ns))]),
        )
        .await,
    );
    assert_eq!(exported["skipped"], json!([]));
    let files = exported["files"].as_object().unwrap();
    let documents: Vec<String> = files
        .values()
        .flat_map(|value| value.as_str().unwrap().split("\n---\n"))
        .map(str::to_string)
        .collect();
    let file_with = |needle: &str| {
        let mut matching = documents.iter().filter(|text| text.contains(needle));
        let found = matching.next().unwrap().clone();
        assert!(matching.next().is_none(), "{needle} is unique");
        found
    };
    let hub_yaml = file_with("name: hub");
    assert_eq!(hub_yaml.matches("globex").count(), 1);
    let read_claim = "    direction: STORAGE_DIRECTION_READ\n";
    let app_yaml = file_with("name: app");
    assert_eq!(app_yaml.matches(read_claim).count(), 1);
    let changed = [
        hub_yaml.replace("globex", "acme"),
        app_yaml.replace(
            read_claim,
            &format!("{read_claim}    doc:\n      value: reads the cache\n"),
        ),
    ]
    .join("\n---\n");
    let before_hub = get("channel", "hub", 1).await;
    let before_app = get("component", "app", 1).await;
    let diff = call_tool_result_text(
        &call_ok(
            &client,
            "diff_manifests",
            args_obj(&[("manifests_yaml", json!(changed))]),
        )
        .await,
    );
    assert_eq!(diff["changed"], true, "{diff}");
    assert!(diff["diff"].as_str().unwrap().contains("globex"), "{diff}");
    assert!(
        diff["diff"].as_str().unwrap().contains("reads the cache"),
        "{diff}"
    );
    assert_eq!(
        get("channel", "hub", 1).await,
        before_hub,
        "diff never mutates"
    );

    call_ok(
        &client,
        "apply_manifests",
        args_obj(&[("manifests_yaml", json!(changed))]),
    )
    .await;
    let after_hub = get("channel", "hub", 1).await;
    let after_app = get("component", "app", 1).await;
    assert_ne!(after_hub, before_hub);
    assert_ne!(after_app, before_app);
    assert_eq!(
        after_hub["json"]["system"]["uid"],
        before_hub["json"]["system"]["uid"]
    );
    let occurrence_ids = |body: &serde_json::Value, field: &str, collection: &str| {
        body["json"][field][collection]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["connectionId"]["value"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        occurrence_ids(&after_hub, "channel", "links"),
        occurrence_ids(&before_hub, "channel", "links")
    );
    assert_eq!(
        occurrence_ids(&after_app, "component", "storageClaims"),
        occurrence_ids(&before_app, "component", "storageClaims")
    );
    assert_eq!(
        after_hub["json"]["channel"]["links"][1]["parameterValues"]["tenant"],
        "acme"
    );
    assert_eq!(
        after_app["json"]["component"]["storageClaims"][0]["doc"]["value"],
        "reads the cache"
    );
    let reapplied = call_tool_result_text(
        &call_ok(
            &client,
            "diff_manifests",
            args_obj(&[("manifests_yaml", json!(changed))]),
        )
        .await,
    );
    assert_eq!(reapplied["changed"], false, "{reapplied}");

    let self_message = refused(
        "self link",
        json!({"channel":{"id":id("hub","1"),"title":"hub","bindings":[{"observation":observation}],"links":[{"kind":"CHANNEL_LINK_KIND_COMPOSES","target":{"id":id("hub","1")}}]}}),
    )
    .await;
    assert!(self_message.contains("same channel"), "{self_message}");
    for (label, value) in [
        (
            "missing target",
            hub(json!([{"kind":"CHANNEL_LINK_KIND_COMPOSES","target":{"id":id("ghost","1")}}])),
        ),
        (
            "undeclared parameter",
            hub(
                json!([{"kind":"CHANNEL_LINK_KIND_COMPOSES","target":{"id":id("inner",max)},"parameterValues":{"region":"eu"}}]),
            ),
        ),
        (
            "value outside the allowed set",
            hub(json!([link("CHANNEL_LINK_KIND_COMPOSES", "initech")])),
        ),
        (
            "unspecified link kind",
            hub(json!([link("CHANNEL_LINK_KIND_UNSPECIFIED", "acme")])),
        ),
        (
            "claim on a missing store",
            component(
                json!([{"store":{"id":id("ghost-store","1")},"direction":"STORAGE_DIRECTION_READ"}]),
            ),
        ),
        (
            "port on a Component claim",
            component(
                json!([{"store":store,"direction":"STORAGE_DIRECTION_READ","portId":{"value":port}}]),
            ),
        ),
        (
            "attachment the store never declared",
            component(
                json!([{"store":store,"direction":"STORAGE_DIRECTION_READ","attachment":{"owner":attachment["owner"],"ownerUid":attachment["ownerUid"],"id":{"value":"01930000-0000-7000-8000-0000000000bb"}}}]),
            ),
        ),
        (
            "unspecified direction",
            component(json!([{"store":store,"direction":"STORAGE_DIRECTION_UNSPECIFIED"}])),
        ),
    ] {
        let message = refused(label, value).await;
        assert!(!message.trim().is_empty(), "{label}");
    }
    assert_eq!(
        get("channel", "hub", 1).await,
        after_hub,
        "refusals are atomic"
    );
    assert_eq!(
        get("component", "app", 1).await,
        after_app,
        "refusals are atomic"
    );
    service.cancel().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn put_entity_json_dry_run_reports_the_consequence_delta() {
    use serde_json::json;
    let (client, service, _) = start_mcp_client().await;
    let model = |members: Vec<serde_json::Value>| {
        json!({"eventModel":{"id":{"namespace":"mcp-delta","slug":"checkout","version":"1"},"title":"Checkout","members":members}}).to_string()
    };
    call_ok(
        &client,
        "put_entity_json",
        put_entity_json_args(&model(vec![])),
    )
    .await;
    let mut preview = put_entity_json_args(&model(vec![
        json!({"kind":"ENTITY_KIND_EVENT","id":{"namespace":"mcp-delta","slug":"missing","version":"1"}}),
    ]));
    preview.insert("validate_only".into(), json!(true));

    let body = call_tool_result_text(&call_ok(&client, "put_entity_json", preview).await);

    let delta = &body["consequence_delta"];
    assert_eq!(delta["complete"], json!(true), "{body}");
    let introduced = delta["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|change| change["after"]["code"] == "MEMBER_NOT_FOUND")
        .unwrap_or_else(|| panic!("{body}"));
    assert_eq!(introduced["kind"], "KIND_INTRODUCED");
    assert_eq!(introduced["origin"], "event_model:mcp-delta/checkout@1");
    service.cancel().await.unwrap();
}

// walk_scenarios walks a model client-side, either supplied as manifests
// or fetched from the store through the export path.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_stdio_transport_walk_scenarios() {
    let (client, mcp_service, _) = start_mcp_client().await;

    async fn walk(client: &McpClient, args: serde_json::Value) -> serde_json::Value {
        let result = client
            .call_tool(
                rmcp::model::CallToolRequestParams::new("walk_scenarios")
                    .with_arguments(args.as_object().unwrap().clone()),
            )
            .await
            .unwrap();
        assert!(
            !result.is_error.unwrap_or(false),
            "walk_scenarios must succeed: {result:?}"
        );
        serde_json::from_str(&result.content[0].as_text().unwrap().text).unwrap()
    }
    fn codes(body: &serde_json::Value) -> Vec<String> {
        body["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["severity"] != "SEVERITY_INFO")
            .map(|f| f["code"].as_str().unwrap().to_string())
            .collect()
    }

    // Offline: the repro model from the client fixtures, never applied.
    let body = walk(
        &client,
        serde_json::json!({
            "manifests_yaml": include_str!("../../trogon-atlas-client/tests/fixtures/walk/model.yaml"),
            "cases_yaml": include_str!("../../trogon-atlas-client/tests/fixtures/walk/cases.yaml"),
        }),
    )
    .await;
    assert_eq!(
        codes(&body),
        vec![
            "WALK_COMMAND_FIELD_UNSUPPLIED",
            "WALK_PROJECTION_FIELD_MISSING",
            "WALK_READ_MODEL_MISMATCH",
            "WALK_REJECT_UNMODELED",
            "WALK_SCENARIO_MISSING",
            "WALK_ACCEPTED_AFTER_TERMINAL",
            "WALK_SCENARIO_MISSING",
            "WALK_ACCEPTED_AFTER_TERMINAL",
        ],
        "{body:#}"
    );
    assert_eq!(
        body["findings"][0]["case"],
        "walk-reviews/approve-review-42"
    );

    // Stored: apply a small model, then walk the namespace from the store.
    let manifests_yaml = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: mcp-walk, name: thing.happened }
spec:
  title: Thing happened
  schema:
    '@type': type.googleapis.com/trogonatlas.schema.v1alpha1.Schema
    fields:
    - { name: thing_id, type: { string: {} } }
    - { name: size, type: { int: {} } }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Command
metadata: { namespace: mcp-walk, name: do-thing }
spec:
  title: Do thing
  schema:
    '@type': type.googleapis.com/trogonatlas.schema.v1alpha1.Schema
    fields:
    - { name: thing_id, type: { string: {} } }
---
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: CommandSlice
metadata: { namespace: mcp-walk, name: do-thing-slice }
spec:
  title: Do thing
  command: { command: { id: { namespace: mcp-walk, slug: do-thing, version: '1' } } }
  emittedEvents:
  - event: { id: { namespace: mcp-walk, slug: thing.happened, version: '1' } }
";
    let result = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("apply_manifests").with_arguments(
                serde_json::json!({ "manifests_yaml": manifests_yaml })
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .await
        .unwrap();
    assert!(!result.is_error.unwrap_or(false), "{result:?}");

    let cases_yaml = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Specification
metadata: { namespace: mcp-walk, name: do-it }
spec:
  steps:
  - command: do-thing
    answer: { thing_id: t-1 }
    expect: { emit: [thing.happened] }
";
    let body = walk(&client, serde_json::json!({ "cases_yaml": cases_yaml })).await;
    // `size` is on the event but nowhere upstream of it.
    assert_eq!(
        codes(&body),
        vec!["WALK_SCENARIO_MISSING", "WALK_EVENT_FIELD_UNSOURCED"],
        "{body:#}"
    );
    assert_eq!(body["skipped"], serde_json::json!([]));
    assert_eq!(body["cases"][0]["passed"], false);

    // A request with no case is refused, not reported as a clean walk.
    let empty = client
        .call_tool(
            rmcp::model::CallToolRequestParams::new("walk_scenarios").with_arguments(
                serde_json::json!({ "cases_yaml": "null" })
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .await;
    let message = match empty {
        Err(rmcp::ServiceError::McpError(error)) => error.message.to_string(),
        Ok(result) if result.is_error.unwrap_or(false) => {
            result.content[0].as_text().unwrap().text.clone()
        }
        other => panic!("an empty walk must be refused: {other:?}"),
    };
    assert!(message.contains("no Specification"), "{message}");

    mcp_service.cancel().await.unwrap();
}
