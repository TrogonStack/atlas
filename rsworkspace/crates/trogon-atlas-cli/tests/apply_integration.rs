#![allow(clippy::unwrap_used, clippy::expect_used)]

// Smoke test proving trogon-atlas's dependency wiring on trogon-atlas-client works
// end to end. The full apply/plan/export test suite lives in
// trogon-atlas-client/tests/apply_integration.rs.

use std::sync::Arc;

use tokio::net::TcpListener;
use trogon_atlas_client::{apply, client, manifest};
use trogon_atlas_proto::atlas_service_server::AtlasServiceServer;
use trogon_atlas_server::{metrics::ServerMetrics, service::AtlasServiceImpl};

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

#[tokio::test]
async fn create_then_unchanged_cycle() {
    let endpoint = start_server().await;
    let mut client = client::connect(&endpoint, None, 30).await.unwrap();

    let yaml = r"
apiVersion: eventmodel.atlas.trogonstack.com/v1alpha1
kind: Event
metadata: { namespace: trogon-atlas-smoke, name: thing.happened }
spec: { title: Thing happened }
";

    let manifests = manifest::parse_str(yaml, "smoke.yaml").unwrap();
    let plan = apply::plan(&mut client, manifests).await.unwrap();
    let outcome = apply::apply(&mut client, plan, false, None).await.unwrap();
    assert_eq!(
        outcome.lines,
        vec!["event:trogon-atlas-smoke/thing.happened@1 created"]
    );

    let manifests = manifest::parse_str(yaml, "smoke.yaml").unwrap();
    let plan = apply::plan(&mut client, manifests).await.unwrap();
    let outcome = apply::apply(&mut client, plan, false, None).await.unwrap();
    assert_eq!(
        outcome.lines,
        vec!["event:trogon-atlas-smoke/thing.happened@1 unchanged"]
    );
}

#[tokio::test]
async fn discovery_is_available_only_on_the_atlas_service() {
    use trogon_atlas_proto as pb;

    let endpoint = start_server().await;
    let mut client = client::connect(&endpoint, None, 30).await.unwrap();
    let info = client
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .unwrap()
        .into_inner();
    assert_eq!(info.schema_version, pb::SCHEMA_VERSION);

    let channel = tonic::transport::Endpoint::from_shared(endpoint)
        .unwrap()
        .connect()
        .await
        .unwrap();
    let mut grpc = tonic::client::Grpc::new(channel);
    grpc.ready().await.unwrap();
    let removed: Result<tonic::Response<pb::GetServerInfoResponse>, _> = grpc
        .unary(
            tonic::Request::new(pb::GetServerInfoRequest {}),
            tonic::codegen::http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetServerInfo",
            ),
            tonic_prost::ProstCodec::default(),
        )
        .await;
    assert_eq!(removed.unwrap_err().code(), tonic::Code::Unimplemented);
}
