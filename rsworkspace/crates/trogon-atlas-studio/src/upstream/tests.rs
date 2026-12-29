#![allow(clippy::unwrap_used)]
use super::*;
#[tokio::test]
async fn https_starts_a_tls_handshake_offering_http2() -> anyhow::Result<()> {
    use tokio::io::AsyncReadExt;

    let _ = rustls::crypto::ring::default_provider().install_default();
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
