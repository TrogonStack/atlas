#![allow(clippy::unwrap_used)]
use super::*;
#[tokio::test]
async fn https_starts_a_tls_handshake_offering_http2() -> anyhow::Result<()> {
    use tokio::io::AsyncReadExt;

    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let timeout = Duration::from_secs(5);
    let upstream = Upstream::new(&format!("https://{}", listener.local_addr()?), timeout)?;
    let handshake = async {
        let (mut stream, _) = listener.accept().await?;
        let mut acceptor = rustls::server::Acceptor::default();
        let mut buffer = [0_u8; 2048];
        loop {
            let count = stream.read(&mut buffer).await?;
            anyhow::ensure!(count > 0, "connection closed before the TLS ClientHello");
            let mut bytes = &buffer[..count];
            while !bytes.is_empty() {
                acceptor.read_tls(&mut bytes)?;
            }
            if let Some(accepted) = acceptor.accept().map_err(|(error, _)| error)? {
                let hello = accepted.client_hello();
                assert!(hello
                    .alpn()
                    .is_some_and(|mut protocols| protocols.any(|p| p == b"h2")));
                return Ok::<_, anyhow::Error>(());
            }
        }
    };
    let (hello, response) = tokio::join!(
        tokio::time::timeout(timeout, handshake),
        upstream.info(None)
    );
    hello??;
    assert!(response.is_err(), "the peer never presented a certificate");
    Ok(())
}

#[tokio::test]
async fn forwards_the_callers_branch_and_identity() -> anyhow::Result<()> {
    let upstream =
        Upstream::new("http://127.0.0.1:1", Duration::from_secs(5))?.with_request_id("test-id");
    let request = upstream.request(GetEntityRequest::default(), Some("fixture"), Some("review"))?;
    let metadata = request.metadata();
    assert!(metadata
        .get("authorization")
        .is_some_and(|v| v == "Bearer fixture" && v.is_sensitive()));
    assert_eq!(metadata.get("x-request-id").unwrap(), "test-id");
    assert_eq!(metadata.get("x-trogon-atlas-branch").unwrap(), "review");
    Ok(())
}

#[tokio::test]
async fn changes_deadline_includes_response_body_and_trailers() -> anyhow::Result<()> {
    use axum::{body::Body, http::HeaderMap, routing::post, Router};
    use tonic::transport::{server::TcpIncoming, Server};

    for send_message in [false, true] {
        let listener = TcpIncoming::bind("127.0.0.1:0".parse()?)?;
        let reads = Reads {
            upstream: Upstream::new(
                &listener.local_addr()?.to_string(),
                Duration::from_millis(500),
            )?,
            token: None,
            branch: None,
            max_pages: 1,
        };
        let (started, mut observed) = tokio::sync::mpsc::channel(1);
        let routes = Router::new().route(
            "/trogonatlas.api.v1alpha1.AtlasService/ListChanges",
            post(move |headers: HeaderMap| async move {
                let body = async_stream::stream! {
                    if send_message {
                        // An empty protobuf message, with no following gRPC trailers.
                        yield Ok::<_, std::convert::Infallible>([0_u8; 5].as_slice());
                    }
                    let _ = started.send(headers.contains_key("grpc-timeout")).await;
                    std::future::pending::<()>().await;
                };
                (
                    [("content-type", "application/grpc")],
                    Body::from_stream(body),
                )
            }),
        );
        let server = tokio::spawn(
            Server::builder()
                .add_routes(routes.into())
                .serve_with_incoming(listener),
        );
        let result = tokio::time::timeout(Duration::from_secs(3), reads.changes("")).await;
        server.abort();
        assert_eq!(
            observed.try_recv(),
            Ok(true),
            "server must enter the stalled body with a deadline"
        );
        assert_eq!(result?.unwrap_err().code(), tonic::Code::DeadlineExceeded);
    }
    Ok(())
}
