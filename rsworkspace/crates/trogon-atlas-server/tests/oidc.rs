//! Per-caller identity across the production gRPC and Streamable HTTP listener.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rmcp::model::CallToolRequestParams;
use serde_json::json;
use tonic::Code;
use trogon_atlas_proto::{self as pb, atlas_service_client::AtlasServiceClient};
use trogon_atlas_server::auth::TokenRegistry;
use wiremock::{
    matchers::{basic_auth, body_string_contains, method, path},
    Mock, MockServer, ResponseTemplate,
};

use crate::{
    mcp_http::{tool_call, who_am_i_body, McpHttp},
    support::two_tenants::{authed, event_entity_titled, put_req},
};

const NS: &str = "oidc-history";

async fn start() -> (MockServer, McpHttp) {
    let issuer = MockServer::start().await;
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let fixture = tempfile::tempdir().unwrap();
    let credential = uuid::Uuid::now_v7().to_string();
    std::fs::write(fixture.path().join("client"), &credential).unwrap();
    for (token, subject, audience) in [
        ("east-session", "101", "atlas"),
        ("east-studio", "101", "atlas-studio"),
        ("west-session", "102", "atlas"),
        ("review-session", "103", "atlas"),
        ("unknown-session", "east", "atlas"),
    ] {
        Mock::given(method("POST"))
            .and(path("/introspect"))
            .and(basic_auth("atlas", &credential))
            .and(body_string_contains(format!("token={token}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "active": true,
                "token_type": "Bearer",
                "iss": issuer.uri(),
                "aud": [audience],
                "client_id": "atlas",
                "sub": subject,
                "username": "east",
                "iat": now,
                "nbf": now,
                "exp": now + 300,
            })))
            .mount(&issuer)
            .await;
    }
    let config = format!(
        r#"
[oidc]
issuer = "{url}"
introspection_endpoint = "{url}/introspect"
client_id = "atlas"
client_secret_file = "client"
audiences = {{ atlas = "writer", atlas-studio = "reader" }}

[principals.east]
role = "writer"
oidc_subject = "101"

[principals.west]
role = "writer"
oidc_subject = "102"

[principals.reviewer]
role = "reader"
oidc_subject = "103"

[principals.probe]
role = "reader"
tokens = ["local-probe"]
"#,
        url = issuer.uri()
    );
    let file = toml::from_str(&config).unwrap();
    let registry = TokenRegistry::from_file_contents_in(file, fixture.path()).unwrap();
    (issuer, McpHttp::start(registry).await)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_issuer_outage_denies_access_without_reusing_credentials() {
    let (issuer, http) = start().await;
    issuer.reset().await;
    Mock::given(method("POST"))
        .and(path("/introspect"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&issuer)
        .await;
    let mut grpc = AtlasServiceClient::connect(format!("http://{}", http.addr))
        .await
        .unwrap();
    let me = || pb::WhoAmIRequest {};
    let probe = grpc
        .who_am_i(authed(me(), "local-probe"))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(probe.name, "probe");
    let mut ambiguous = authed(me(), "local-probe");
    ambiguous
        .metadata_mut()
        .append("authorization", "Bearer east-session".parse().unwrap());
    assert_eq!(
        grpc.who_am_i(ambiguous).await.unwrap_err().code(),
        Code::Unauthenticated
    );
    let err = grpc
        .who_am_i(authed(me(), "east-session"))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unavailable);
    http.shut_down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn grpc_and_mcp_writes_record_the_verified_caller_on_each_changeset() {
    let (_issuer, http) = start().await;
    let mut grpc = AtlasServiceClient::connect(format!("http://{}", http.addr))
        .await
        .unwrap();
    let mcp = http.client(Some("west-session")).await;
    let (east, west) = tokio::join!(
        grpc.who_am_i(authed(pb::WhoAmIRequest {}, "east-session")),
        mcp.call_tool(CallToolRequestParams::new("who_am_i")),
    );
    assert_eq!(east.unwrap().into_inner().name, "east");
    assert_eq!(who_am_i_body(&west.unwrap())["name"], "west");

    let mut request = authed(
        put_req(event_entity_titled(NS, "placed", "Order placed")),
        "east-session",
    );
    for header in ["x-trogon-atlas-author-name", "x-forwarded-user"] {
        request
            .metadata_mut()
            .insert(header, "west".parse().unwrap());
    }
    grpc.put_entity(request).await.unwrap();
    let write = mcp
        .call_tool(tool_call(
            "put_entity_json",
            json!({
                "entity_json": {
                    "event": {
                        "id": {"namespace": NS, "slug": "shipped", "version": 1},
                        "title": "Order shipped"
                    }
                },
                "create_only": true
            }),
        ))
        .await
        .unwrap();
    assert!(!write.is_error.unwrap_or(false), "{write:?}");

    let history = grpc
        .list_changesets(authed(
            pb::ListChangesetsRequest {
                namespace: NS.into(),
                ..Default::default()
            },
            "review-session",
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(history.changesets.len(), 2);
    let mut authors = std::collections::BTreeMap::new();
    for entry in history.changesets {
        let change = grpc
            .get_changeset(authed(
                pb::GetChangesetRequest { id: entry.id },
                "review-session",
            ))
            .await
            .unwrap()
            .into_inner()
            .changeset
            .unwrap();
        assert_eq!(change.rpc, "PutEntity");
        assert_eq!(change.ops.len(), 1);
        let id = change.ops[0].entity.as_ref().unwrap().id.as_ref().unwrap();
        authors.insert(id.slug.clone(), change.author);
    }
    assert_eq!(authors["placed"], "east");
    assert_eq!(authors["shipped"], "west");
    http.shut_down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unmapped_subject_cannot_claim_a_writer_name_and_a_reader_cannot_write() {
    let (_issuer, http) = start().await;
    let mut grpc = AtlasServiceClient::connect(format!("http://{}", http.addr))
        .await
        .unwrap();
    let browser = grpc
        .who_am_i(authed(pb::WhoAmIRequest {}, "east-studio"))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(browser.name, "east");
    assert_eq!(browser.role, pb::Role::Reader as i32);
    for (session, expected) in [
        ("east-studio", Code::PermissionDenied),
        ("unknown-session", Code::Unauthenticated),
        ("review-session", Code::PermissionDenied),
    ] {
        let mut request = authed(
            put_req(event_entity_titled("oidc-denied", "placed", "Order placed")),
            session,
        );
        request
            .metadata_mut()
            .insert("x-forwarded-user", "east".parse().unwrap());
        assert_eq!(grpc.put_entity(request).await.unwrap_err().code(), expected);
    }
    http.shut_down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_writer_loses_access_on_the_same_grpc_connection() {
    let (issuer, http) = start().await;
    let mut grpc = AtlasServiceClient::connect(format!("http://{}", http.addr))
        .await
        .unwrap();
    let me = grpc
        .who_am_i(authed(pb::WhoAmIRequest {}, "east-session"))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(me.role, pb::Role::Writer as i32);

    issuer.reset().await;
    Mock::given(method("POST"))
        .and(path("/introspect"))
        .and(body_string_contains("token=east-session"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"active": false})))
        .expect(1)
        .mount(&issuer)
        .await;
    let error = grpc
        .put_entity(authed(
            put_req(event_entity_titled(
                "oidc-revoked",
                "placed",
                "Order placed",
            )),
            "east-session",
        ))
        .await
        .unwrap_err();
    assert_eq!(error.code(), Code::Unauthenticated);
    http.shut_down().await;
}
