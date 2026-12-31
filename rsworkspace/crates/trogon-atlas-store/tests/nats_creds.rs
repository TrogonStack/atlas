#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use nkeys::KeyPair;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use trogon_atlas_store::{NatsStoreConfig, StoreError, StoreMetrics};
use trogon_nats::{Location, NatsAuth, NatsIdentity};

const JWT: &str = "header.claims.signature";
const NONCE: &str = "a-server-nonce";

fn creds_file(contents: &str) -> tempfile::NamedTempFile {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(contents.as_bytes()).unwrap();
    file
}

fn creds(jwt: &str, seed: &str) -> String {
    format!(
        "-----BEGIN NATS USER JWT-----\n{jwt}\n------END NATS USER JWT------\n\n\
         -----BEGIN USER NKEY SEED-----\n{seed}\n------END USER NKEY SEED------\n"
    )
}

fn creds_auth(path: &std::path::Path) -> NatsAuth {
    NatsIdentity::Credentials(Location::Path(path.to_path_buf())).into()
}

#[tokio::test]
async fn a_creds_file_answers_the_server_nonce_with_its_jwt_and_signature() {
    let user = KeyPair::new_user();
    let file = creds_file(&creds(JWT, &user.seed().unwrap()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let info = serde_json::json!({
            "server_id": "fixture", "version": "2.15.3", "proto": 1, "headers": true,
            "max_payload": 1_048_576, "auth_required": true, "nonce": NONCE,
        });
        socket
            .write_all(format!("INFO {info}\r\n").as_bytes())
            .await
            .unwrap();
        let (read, mut write) = socket.split();
        let mut lines = BufReader::new(read).lines();
        let connect = lines.next_line().await.unwrap().unwrap();
        write.write_all(b"PONG\r\n").await.unwrap();
        serde_json::from_str::<serde_json::Value>(connect.strip_prefix("CONNECT ").unwrap())
            .unwrap()
    });

    let mut config = NatsStoreConfig::new(format!("nats://{address}"), StoreMetrics::default());
    config.connection.auth = Ok(creds_auth(file.path()));
    let _client = config
        .connection_options()
        .await
        .unwrap()
        .connect(&config.connection.servers)
        .await
        .unwrap();

    let connect = server.await.unwrap();
    assert_eq!(connect["jwt"], JWT);
    let signature = URL_SAFE_NO_PAD
        .decode(connect["sig"].as_str().unwrap())
        .unwrap();
    user.verify(NONCE.as_bytes(), &signature).unwrap();
}

#[tokio::test]
async fn an_unusable_creds_file_is_refused_without_quoting_it() {
    let file = creds_file(&creds(JWT, "NOT-A-REAL-SEED"));
    let missing = file.path().with_extension("absent");
    for path in [file.path(), missing.as_path()] {
        let mut config = NatsStoreConfig::new("nats://127.0.0.1:1", StoreMetrics::default());
        config.connection.auth = Ok(creds_auth(path));
        let error = config.connection_options().await.err().unwrap();
        assert!(matches!(error, StoreError::InvalidArgument(_)), "{error}");
        assert!(!error.to_string().contains("NOT-A-REAL-SEED"), "{error}");
        assert!(!error.to_string().contains(JWT), "{error}");
    }
}
