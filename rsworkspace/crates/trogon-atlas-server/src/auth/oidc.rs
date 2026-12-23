//! Resolve opaque access tokens through the configured issuer's RFC 7662 endpoint.

use std::{
    collections::BTreeMap,
    fmt,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use tonic::Status;

use super::{read_token_file, Role, TokenDigest};

const MAX_RESPONSE_BYTES: usize = 32 * 1024;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OidcConfig {
    pub issuer: String,
    pub introspection_endpoint: String,
    pub client_id: String,
    pub client_secret_file: PathBuf,
    pub audiences: BTreeMap<String, Role>,
}

#[derive(Clone)]
pub(super) struct Introspector {
    config: OidcConfig,
    endpoint: Url,
    client: Client,
    encoded_client_id: Arc<str>,
    encoded_secret: Arc<str>,
    secret_digest: TokenDigest,
}

impl fmt::Debug for Introspector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Introspector(redacted)")
    }
}

impl PartialEq for Introspector {
    fn eq(&self, other: &Self) -> bool {
        self.config == other.config && self.secret_digest.matches(&other.secret_digest)
    }
}

impl Introspector {
    pub(super) fn new(config: OidcConfig, base_dir: &Path) -> Result<Self, String> {
        let issuer = parse_url(&config.issuer)?;
        let endpoint = parse_url(&config.introspection_endpoint)?;
        let local = is_local_http(&issuer) && is_local_http(&endpoint);
        if !local && (issuer.scheme() != "https" || endpoint.scheme() != "https") {
            return Err("OIDC issuer and introspection endpoint require HTTPS".into());
        }
        if !valid_identifier(&config.client_id) {
            return Err("invalid OIDC client_id".into());
        }
        if config.audiences.is_empty() || config.audiences.keys().any(|a| !valid_identifier(a)) {
            return Err("OIDC audiences must be nonempty identifiers".into());
        }
        let secret = read_token_file(&base_dir.join(&config.client_secret_file))?;
        let mut builder = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5));
        if local {
            builder = builder.no_proxy();
        }
        let client = builder
            .build()
            .map_err(|_| "could not build OIDC introspection client")?;
        Ok(Self {
            encoded_client_id: form_component(&config.client_id),
            encoded_secret: form_component(&secret),
            config,
            endpoint,
            client,
            secret_digest: TokenDigest::of(&secret),
        })
    }

    pub(super) fn issuer(&self) -> &str {
        &self.config.issuer
    }

    pub(super) async fn subject(&self, token: &str) -> Result<VerifiedSubject, Status> {
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(invalid_token());
        }
        let mut response = self
            .client
            .post(self.endpoint.clone())
            .basic_auth(&self.encoded_client_id, Some(&self.encoded_secret))
            .form(&[("token", token), ("token_type_hint", "access_token")])
            .send()
            .await
            .map_err(|_| unavailable())?;
        if response.status() != StatusCode::OK {
            return Err(unavailable());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
            if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
                return Err(unavailable());
            }
            body.extend_from_slice(&chunk);
        }
        let claims: Claims = serde_json::from_slice(&body).map_err(|_| invalid_token())?;
        claims.subject(
            self.issuer(),
            &self.config.audiences,
            time::OffsetDateTime::now_utc().unix_timestamp(),
        )
    }
}

// RFC 6749 §2.3.1 requires each component to be encoded before Basic joins them.
fn form_component(value: &str) -> Arc<str> {
    form_urlencoded::byte_serialize(value.as_bytes())
        .collect::<String>()
        .into()
}

fn parse_url(value: &str) -> Result<Url, String> {
    let url = Url::parse(value).map_err(|_| "invalid OIDC URL")?;
    if !valid_identifier(value)
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("invalid OIDC URL".into());
    }
    Ok(url)
}

fn is_local_http(url: &Url) -> bool {
    url.scheme() == "http"
        && url
            .host_str()
            .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
            .is_some_and(|ip| ip.is_loopback())
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty() && value.trim() == value && !value.chars().any(char::is_control)
}

pub(super) fn valid_subject(subject: &str) -> bool {
    subject.len() <= 255 && subject.is_ascii() && valid_identifier(subject)
}

fn invalid_token() -> Status {
    Status::unauthenticated("invalid or missing bearer token")
}

fn unavailable() -> Status {
    Status::unavailable("OIDC introspection unavailable")
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    fn role_limit(&self, allowed: &BTreeMap<String, Role>) -> Option<Role> {
        let values = match self {
            Self::One(value) => std::slice::from_ref(value),
            Self::Many(values) => values.as_slice(),
        };
        values
            .iter()
            .filter_map(|value| allowed.get(value))
            .min()
            .copied()
    }
}

#[derive(Debug)]
pub(super) struct VerifiedSubject {
    pub(super) id: String,
    pub(super) role_limit: Role,
}

#[derive(Deserialize)]
struct Claims {
    active: bool,
    iss: String,
    sub: String,
    aud: Audience,
    exp: i64,
    #[serde(default)]
    nbf: i64,
    #[serde(default = "bearer")]
    token_type: String,
    #[serde(default, rename = "act", deserialize_with = "reject_delegation")]
    _actor: (),
}

fn bearer() -> String {
    "Bearer".into()
}

// Until the audit record can identify both parties, do not treat a delegate
// as the user on whose behalf it acts.
fn reject_delegation<'de, D: serde::Deserializer<'de>>(_: D) -> Result<(), D::Error> {
    Err(serde::de::Error::custom("delegated token"))
}

impl Claims {
    fn subject(
        self,
        issuer: &str,
        audiences: &BTreeMap<String, Role>,
        now: i64,
    ) -> Result<VerifiedSubject, Status> {
        if !self.active
            || self.iss != issuer
            || !valid_subject(&self.sub)
            || !self.token_type.eq_ignore_ascii_case("Bearer")
            || self.nbf > now
            || self.exp <= now
        {
            return Err(invalid_token());
        }
        Ok(VerifiedSubject {
            id: self.sub,
            role_limit: self.aud.role_limit(audiences).ok_or_else(invalid_token)?,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::{json, Value};
    use tonic::Code;
    use wiremock::{
        matchers::{basic_auth, body_string, header, method, path},
        Mock, MockServer, ResponseTemplate,
    };

    use super::*;

    fn config(issuer: &str) -> OidcConfig {
        OidcConfig {
            issuer: issuer.to_owned(),
            introspection_endpoint: format!("{issuer}/introspect"),
            client_id: "atlas".into(),
            client_secret_file: "client".into(),
            audiences: BTreeMap::from([
                ("atlas-api".into(), Role::Writer),
                ("atlas-studio".into(), Role::Reader),
            ]),
        }
    }

    fn credential(dir: &Path) -> String {
        let value = uuid::Uuid::now_v7().to_string();
        std::fs::write(dir.join("client"), format!("{value}\n")).unwrap();
        value
    }

    #[test]
    fn accepts_https_or_numeric_loopback_and_reloads_rotated_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let secret = credential(dir.path());
        let make = |issuer| Introspector::new(config(issuer), dir.path()).unwrap();
        let original = make("https://idp.example");
        assert_eq!(original, make("https://idp.example"));
        assert!(!format!("{original:?}").contains(&secret));
        assert_ne!(original, make("https://idp.example/other"));
        credential(dir.path());
        assert_ne!(original, make("https://idp.example"));
        make("http://[::1]:8000");
    }

    #[test]
    fn refuses_cleartext_or_ambiguous_urls_before_sending_credentials() {
        let dir = tempfile::tempdir().unwrap();
        credential(dir.path());
        for url in [
            "http://idp.example",
            "http://localhost",
            "http://127.0.0.1.example",
            "ftp://127.0.0.1",
            "https://user@[::1]",
            "https://idp.example?query",
            "https://idp.example#fragment",
        ] {
            assert!(
                Introspector::new(config(url), dir.path()).is_err(),
                "accepted forbidden URL {url}"
            );
        }
        let mut empty = config("https://idp.example");
        empty.audiences.clear();
        assert!(Introspector::new(empty, dir.path()).is_err());
        let mut mixed = config("https://idp.example");
        mixed.introspection_endpoint = "http://127.0.0.1/introspect".into();
        assert!(Introspector::new(mixed, dir.path()).is_err());
    }

    #[tokio::test]
    async fn posts_opaque_token_and_only_returns_verified_subject() {
        let server = MockServer::start().await;
        let dir = tempfile::tempdir().unwrap();
        let suffix = uuid::Uuid::now_v7();
        std::fs::write(dir.path().join("client"), format!("+:/% {suffix}\n")).unwrap();
        let mut provider = config(&server.uri());
        provider.client_id = "atlas:api+test client".into();
        let client = Introspector::new(provider, dir.path()).unwrap();
        Mock::given(method("POST"))
            .and(path("/introspect"))
            .and(basic_auth(
                "atlas%3Aapi%2Btest+client",
                format!("%2B%3A%2F%25+{suffix}"),
            ))
            .and(header("content-type", "application/x-www-form-urlencoded"))
            .and(body_string(
                "token=opaque%2B%2F%3D&token_type_hint=access_token",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "active": true, "iss": server.uri(), "aud": ["client", "atlas-api"],
                "sub": "1234", "username": "untrusted-name", "token_type": "Bearer",
                "exp": time::OffsetDateTime::now_utc().unix_timestamp() + 60,
            })))
            .mount(&server)
            .await;
        assert_eq!(client.subject("opaque+/=").await.unwrap().id, "1234");
    }

    #[tokio::test]
    async fn inactive_and_malformed_responses_never_authorize() {
        let server = MockServer::start().await;
        let dir = tempfile::tempdir().unwrap();
        credential(dir.path());
        let client = Introspector::new(config(&server.uri()), dir.path()).unwrap();
        for response in [
            ResponseTemplate::new(200).set_body_json(json!({"active": false})),
            ResponseTemplate::new(200).set_body_string("invalid response"),
        ] {
            let _mock = Mock::given(path("/introspect"))
                .respond_with(response)
                .mount_as_scoped(&server)
                .await;
            let error = client.subject("opaque").await.unwrap_err();
            assert_eq!(error.code(), Code::Unauthenticated);
        }
    }

    #[test]
    fn requires_current_unambiguous_identity_and_the_expected_resource() {
        let valid = json!({
            "active": true, "iss": "https://idp.example", "aud": "atlas-api",
            "sub": "1234", "exp": 101, "nbf": 100
        });
        let audiences = config("https://idp.example").audiences;
        let verify = |value: Value| {
            serde_json::from_value::<Claims>(value)
                .ok()
                .and_then(|c| c.subject("https://idp.example", &audiences, 100).ok())
        };
        assert_eq!(verify(valid.clone()).unwrap().role_limit, Role::Writer);
        let mut both = valid.clone();
        both["aud"] = json!(["atlas-api", "atlas-studio"]);
        assert_eq!(verify(both).unwrap().role_limit, Role::Reader);
        for key in ["active", "iss", "aud", "sub", "exp"] {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(verify(missing).is_none(), "missing {key}");
        }
        for (key, value) in [
            ("active", json!(false)),
            ("iss", json!("https://idp.example/")),
            ("aud", json!("other")),
            ("aud", json!(["other"])),
            ("sub", json!("")),
            ("sub", json!("1234\n")),
            ("sub", json!("a".repeat(256))),
            ("exp", json!(100)),
            ("nbf", json!(101)),
            ("token_type", json!("refresh_token")),
            ("act", json!({"sub":"agent"})),
            ("act", Value::Null),
        ] {
            let mut invalid = valid.clone();
            invalid[key] = value;
            assert!(verify(invalid).is_none(), "invalid {key}");
        }
    }

    #[tokio::test]
    async fn rejects_redirects_oversize_bodies_and_provider_errors_without_leaks() {
        let server = MockServer::start().await;
        let dir = tempfile::tempdir().unwrap();
        let secret = credential(dir.path());
        let client = Introspector::new(config(&server.uri()), dir.path()).unwrap();
        Mock::given(path("/moved"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        for response in [
            ResponseTemplate::new(307).insert_header("location", "/moved"),
            ResponseTemplate::new(200).set_body_string(" ".repeat(MAX_RESPONSE_BYTES + 1)),
            ResponseTemplate::new(500).set_body_string(&secret),
        ] {
            let _mock = Mock::given(path("/introspect"))
                .respond_with(response)
                .mount_as_scoped(&server)
                .await;
            let error = client.subject("opaque").await.unwrap_err();
            assert_eq!(error.code(), Code::Unavailable);
            assert!(!format!("{error:?}").contains(&secret));
        }
    }
}
