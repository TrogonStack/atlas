#![allow(clippy::unwrap_used, clippy::expect_used)]

// trogon-atlas must ask GetServerInfo before mutating and refuse, without sending
// the mutation, when the server it reaches cannot honor what it was asked to
// do. The server here is a discovery-only fake posing as another version.

use std::process::Output;

use trogon_atlas_proto as pb;
use trogon_atlas_testsupport::discovery::{pre_revision_server_info, DiscoveryOnlyServer};

const MANIFEST: &str = "apiVersion: atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: trogon-atlas-compat, name: thing.happened }
spec: { title: Thing happened }
";

fn current_server_info() -> pb::GetServerInfoResponse {
    pb::GetServerInfoResponse {
        schema_version: pb::SCHEMA_VERSION.into(),
        server_version: "test".into(),
        features: Some(pb::get_server_info_response::Features {
            mutations: true,
            validate_only: true,
            branch_scoped_requests: true,
            state_preconditions: true,
            ..Default::default()
        }),
        limits: None,
        contract_revision: pb::CONTRACT_REVISION,
        min_client_contract_revision: pb::MIN_CLIENT_CONTRACT_REVISION,
        writer_status: None,
    }
}

async fn trogon_atlas(endpoint: &str, args: &[&str]) -> Output {
    let dir = tempfile::Builder::new()
        .prefix("trogon-atlas-compat-")
        .tempdir()
        .unwrap();
    let manifest = dir.path().join("event.yaml");
    std::fs::write(&manifest, MANIFEST).unwrap();
    let mut args = args.to_vec();
    args.extend(["-f", manifest.to_str().unwrap()]);
    run_cli(endpoint, &args).await
}

async fn run_cli(endpoint: &str, args: &[&str]) -> Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_trogon-atlas"));
    command
        .arg("--endpoint")
        .arg(endpoint)
        .arg("--rpc-timeout-secs")
        .arg("5")
        .args(args);
    tokio::task::spawn_blocking(move || command.output().unwrap())
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_refuses_server_that_predates_contract_revisions() {
    let server = DiscoveryOnlyServer::start(pre_revision_server_info())
        .await
        .unwrap();
    let out = trogon_atlas(&server.endpoint, &["apply"]).await;
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "apply must fail: {stderr}");
    assert!(
        stderr.contains("upgrade the server"),
        "refusal must say which side to upgrade: {stderr}"
    );
    assert!(
        server.calls_other_than_discovery().is_empty(),
        "nothing past discovery may reach the server: {:?}",
        server.calls()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_refuses_older_glossary_revisions_before_sending_a_mutation() {
    for revision in [28, 29] {
        let server = DiscoveryOnlyServer::start(pb::GetServerInfoResponse {
            contract_revision: revision,
            min_client_contract_revision: revision,
            ..current_server_info()
        })
        .await
        .unwrap();
        let out = trogon_atlas(&server.endpoint, &["apply"]).await;
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("upgrade the server"));
        assert_eq!(server.calls_other_than_discovery(), Vec::<String>::new());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn legacy_glossary_servers_can_serve_only_unfiltered_lists() {
    for (command, rpc) in [
        ("list", "ListGlossaryEntries"),
        ("pointers", "ListGlossaryPointers"),
    ] {
        let server = DiscoveryOnlyServer::start(pb::GetServerInfoResponse {
            contract_revision: 29,
            min_client_contract_revision: 29,
            ..current_server_info()
        })
        .await
        .unwrap();
        let filtered = r#"{"selection":{"namespaces":["shop"]},"exactLabel":"Parcel"}"#;
        let out = run_cli(
            &server.endpoint,
            &["glossary", command, "--request", filtered],
        )
        .await;
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        assert!(stderr.contains("upgrade the server"), "{stderr}");
        assert_eq!(server.calls_other_than_discovery(), Vec::<String>::new());

        let unfiltered = r#"{"selection":{"namespaces":["shop"]}}"#;
        run_cli(
            &server.endpoint,
            &["glossary", command, "--request", unfiltered],
        )
        .await;
        assert_eq!(
            server.calls_other_than_discovery(),
            vec![format!("/trogonatlas.api.v1alpha1.AtlasService/{rpc}")]
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_refuses_server_that_requires_a_newer_client() {
    let server = DiscoveryOnlyServer::start(pb::GetServerInfoResponse {
        contract_revision: pb::CONTRACT_REVISION + 1,
        min_client_contract_revision: pb::CONTRACT_REVISION + 1,
        ..current_server_info()
    })
    .await
    .unwrap();
    let out = trogon_atlas(&server.endpoint, &["apply"]).await;
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "apply must fail: {stderr}");
    assert!(
        stderr.contains("upgrade this client"),
        "refusal must say which side to upgrade: {stderr}"
    );
    assert_eq!(server.calls_other_than_discovery(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn dry_run_refuses_server_without_validate_only() {
    let mut info = current_server_info();
    info.features.as_mut().unwrap().validate_only = false;
    let server = DiscoveryOnlyServer::start(info).await.unwrap();
    let out = trogon_atlas(&server.endpoint, &["apply", "--dry-run"]).await;
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "dry run must fail: {stderr}");
    assert!(
        stderr.contains("validate_only"),
        "refusal must name the missing capability: {stderr}"
    );
    assert_eq!(server.calls_other_than_discovery(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn branch_apply_refuses_server_that_ignores_branch_header() {
    let mut info = current_server_info();
    info.features.as_mut().unwrap().branch_scoped_requests = false;
    let server = DiscoveryOnlyServer::start(info).await.unwrap();
    let out = trogon_atlas(&server.endpoint, &["--branch", "feature-x", "apply"]).await;
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "branch apply must fail: {stderr}");
    assert!(
        stderr.contains("branch_scoped_requests"),
        "refusal must name the missing capability: {stderr}"
    );
    assert_eq!(server.calls_other_than_discovery(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn supported_server_passes_the_gate() {
    let server = DiscoveryOnlyServer::start(current_server_info())
        .await
        .unwrap();
    let out = trogon_atlas(&server.endpoint, &["apply"]).await;
    assert!(
        !server.calls_other_than_discovery().is_empty(),
        "a supported server must see apply proceed past discovery: {:?} {}",
        server.calls(),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn stored_event_without_revision(title: &str) -> pb::BatchGetEntitiesResponse {
    pb::BatchGetEntitiesResponse {
        entities: vec![pb::Entity {
            system: None,
            kind: Some(pb::entity::Kind::Event(pb::Event {
                id: Some(pb::Id {
                    namespace: "trogon-atlas-compat".into(),
                    slug: "thing.happened".into(),
                    version: 1,
                }),
                title: title.into(),
                ..Default::default()
            })),
        }],
        found: vec![true],
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn diff_still_reads_a_server_that_predates_state_preconditions() {
    let server = DiscoveryOnlyServer::start_serving_entities(
        pre_revision_server_info(),
        stored_event_without_revision("Earlier title"),
    )
    .await
    .unwrap();
    let out = trogon_atlas(&server.endpoint, &["diff"]).await;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(1),
        "diff must report drift, not fail: {stdout}{stderr}"
    );
    assert!(
        stdout
            .lines()
            .any(|l| l.starts_with('-') && l.contains("Earlier title")),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|l| l.starts_with('+') && l.contains("Thing happened")),
        "{stdout}"
    );
    assert_eq!(
        server.calls_other_than_discovery(),
        vec!["/trogonatlas.api.v1alpha1.AtlasService/BatchGetEntities".to_string()]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_refuses_retired_schema_label_before_sending_a_mutation() {
    let mut info = current_server_info();
    info.schema_version = "trogonatlas.eventmodel.v1alpha1".into();
    let server = DiscoveryOnlyServer::start(info).await.unwrap();
    let out = trogon_atlas(&server.endpoint, &["apply"]).await;
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "apply must fail: {stderr}");
    assert!(
        stderr.contains("trogonatlas.eventmodel.v1alpha1") || stderr.contains("schema"),
        "refusal must name the schema mismatch: {stderr}"
    );
    assert_eq!(server.calls_other_than_discovery(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_refuses_missing_discovery_without_writes() {
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let recorded = calls.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .layer(tower::layer::layer_fn(move |inner| {
                let recorded = recorded.clone();
                tower::util::MapRequest::new(
                    inner,
                    move |req: tonic::codegen::http::Request<tonic::body::Body>| {
                        recorded.lock().unwrap().push(req.uri().path().to_string());
                        req
                    },
                )
            }))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    let out = trogon_atlas(&endpoint, &["apply"]).await;
    assert!(
        !out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let seen = calls.lock().unwrap().clone();
    assert!(
        seen.iter().all(|path| path.ends_with("/GetServerInfo")),
        "missing discovery must not send a mutation: {seen:?}"
    );
    server.abort();
}

async fn call_get_server_info(
    endpoint: &str,
    path: &'static str,
) -> Result<pb::GetServerInfoResponse, tonic::Status> {
    let channel = tonic::transport::Endpoint::from_shared(endpoint.to_string())
        .unwrap()
        .connect()
        .await
        .map_err(|err| tonic::Status::unavailable(err.to_string()))?;
    let mut grpc = tonic::client::Grpc::new(channel);
    grpc.ready()
        .await
        .map_err(|err| tonic::Status::unavailable(err.to_string()))?;
    grpc.unary(
        tonic::Request::new(pb::GetServerInfoRequest {}),
        tonic::codegen::http::uri::PathAndQuery::from_static(path),
        tonic_prost::ProstCodec::default(),
    )
    .await
    .map(tonic::Response::into_inner)
}

#[tokio::test(flavor = "multi_thread")]
async fn removed_eventmodel_service_path_fails_before_a_mutation() {
    let server = DiscoveryOnlyServer::start(current_server_info())
        .await
        .unwrap();
    let removed = call_get_server_info(
        &server.endpoint,
        "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetServerInfo",
    )
    .await;
    assert!(removed.is_err(), "removed RPC path must fail: {removed:?}");
    assert!(
        server
            .calls()
            .iter()
            .all(|path| path
                == "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetServerInfo"),
        "{:?}",
        server.calls()
    );
    let probed = server.calls();
    let out = trogon_atlas(&server.endpoint, &["apply"]).await;
    let after = server.calls();
    assert!(
        after[probed.len()..].iter().all(
            |path| !path.starts_with("/trogonatlas.api.eventmodel.v1alpha1.EventModelService/")
        ),
        "current apply must not revive the removed route: {after:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
