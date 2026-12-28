#![allow(clippy::unwrap_used)]

use axum::{body::Body, http::Request};
use serde_json::json;
use tower::ServiceExt;

use super::*;

const ORIGIN: &str = "https://studio.example.org";
const CALLBACK_URI: &str = "https://studio.example.org/auth/callback";
const ISSUER: &str = "https://issuer.example.org";

fn login() -> Login {
    login_with_limit(None)
}

fn login_with_limit(max_session: Option<Duration>) -> Login {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config =
        DirectOidcConfig::try_new(ISSUER, "studio", CALLBACK_URI, None, ["openid"]).unwrap();
    let client = OidcClient::from_metadata(
        serde_json::from_value(json!({
            "issuer": ISSUER,
            "authorization_endpoint": "https://issuer.example.org/login",
            "token_endpoint": "https://issuer.example.org/token",
            "jwks_uri": "https://issuer.example.org/keys"
        }))
        .unwrap(),
    )
    .unwrap();
    Login(Arc::new(Provider {
        config,
        client,
        auth: ClientAuthentication::Public,
        max_session,
        sessions: Mutex::default(),
    }))
}

fn set_cookie_value<'a>(response: &'a Response, name: &str) -> &'a str {
    let prefix = format!("{name}=");
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(&prefix))
        .unwrap()
}

fn max_age(response: &Response, name: &str) -> Option<u64> {
    set_cookie_value(response, name)
        .split("; ")
        .find_map(|part| part.strip_prefix("Max-Age=").map(|v| v.parse().unwrap()))
}

fn browser(response: &Response, name: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let value = set_cookie_value(response, name);
    for attr in ["Secure", "HttpOnly", "SameSite=Lax", "Path=/"] {
        assert!(value.split("; ").any(|part| part == attr));
    }
    headers.insert(
        header::COOKIE,
        value.split(';').next().unwrap().parse().unwrap(),
    );
    headers
}

fn verified() -> IdTokenClaims {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    serde_json::from_value(json!({
        "iss":ISSUER, "sub":"viewer", "aud":"studio", "iat":now, "exp":now+7200
    }))
    .unwrap()
}

async fn issue_session(
    provider: &Provider,
    headers: &HeaderMap,
    destination: &str,
    claims: IdTokenClaims,
    tokens: TokenResponse,
) -> Result<Response, StatusCode> {
    let browser = Uuid::new_v4();
    provider
        .sessions
        .lock()
        .await
        .exchanging
        .insert(browser, Instant::now() + Duration::from_secs(LOGIN_SECONDS));
    establish(
        provider,
        browser,
        headers,
        destination,
        Identity::Fixture(claims),
        tokens,
    )
    .await
}

fn tokens() -> TokenResponse {
    TokenResponse {
        access_token: SecretString::from(Uuid::new_v4().to_string()),
        token_type: "Bearer".to_owned(),
        expires_in: Some(120),
        refresh_token: None,
        id_token: None,
        scope: None,
    }
}

#[test]
fn partial_configuration_and_unusable_redirects_fail_closed() {
    assert!(configured(|_| None).unwrap().is_none());
    assert!(configured(|name| name.ends_with("_SCOPES").then(|| "openid".into())).is_err());
    let config = |uri: &str| {
        configured(|name| match name {
            "TROGON_ATLAS_STUDIO_OIDC_ISSUER" => Some(ISSUER.to_owned()),
            "TROGON_ATLAS_STUDIO_OIDC_CLIENT_ID" => Some("studio".to_owned()),
            "TROGON_ATLAS_STUDIO_OIDC_REDIRECT_URI" => Some(uri.to_owned()),
            _ => None,
        })
    };
    assert!(config(CALLBACK_URI).unwrap().is_some());
    for invalid in [
        "http://studio.example.org/auth/callback",
        "https://studio.example.org/",
        "https://studio.example.org/auth/callback?extra",
    ] {
        assert!(config(invalid).is_err());
    }
}

#[tokio::test]
async fn attempts_require_the_originating_browser_and_correct_single_use_state() {
    let login = login();
    let response = login
        .start(&Uri::from_static("/board?branch=main"), &HeaderMap::new())
        .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(max_age(&response, PENDING), Some(LOGIN_SECONDS));
    let headers = browser(&response, PENDING);
    let id = cookie(&headers, PENDING).unwrap();
    let location = url::Url::parse(response.headers()[header::LOCATION].to_str().unwrap()).unwrap();
    let query: HashMap<_, _> = location.query_pairs().collect();
    assert_eq!(query["code_challenge_method"], "S256");
    let state = &query["state"];
    let mut store = login.0.sessions.lock().await;
    assert!(store.consume(Uuid::new_v4(), state).is_none());
    assert!(store.consume(id, "wrong").is_none());
    let attempt = store.consume(id, state).unwrap();
    assert_eq!(attempt.destination, "/board?branch=main");
    assert!(store.consume(id, state).is_none());
}

#[tokio::test]
async fn signing_in_again_returns_to_a_local_board() {
    let login = login();
    for (path, expected) in [
        (
            "%2Fem%2Fshop%2Fcheckout%3Fbranch%3Dreview",
            "/em/shop/checkout?branch=review",
        ),
        ("%2F%2Foutside.example.org", "/"),
        ("%2Fauth%2Flogin", "/"),
    ] {
        let request = Request::get(format!("/auth/login?return_to={path}"))
            .body(Body::empty())
            .unwrap();
        let result = login.router().oneshot(request).await.unwrap();
        let id = cookie(&browser(&result, PENDING), PENDING).unwrap();
        assert_eq!(
            login.0.sessions.lock().await.pending[&id].destination,
            expected
        );
    }
}

#[tokio::test]
async fn expired_attempts_and_foreign_callbacks_cannot_establish_sessions() {
    let login = login();
    let response = login
        .start(
            &Uri::from_static("//external.example.org/"),
            &HeaderMap::new(),
        )
        .await;
    let headers = browser(&response, PENDING);
    let id = cookie(&headers, PENDING).unwrap();
    let state = {
        let mut sessions = login.0.sessions.lock().await;
        let pending = sessions.pending.get_mut(&id).unwrap();
        assert_eq!(pending.destination, "/");
        pending.expires = Instant::now();
        pending.attempt.state().to_owned()
    };
    for request_headers in [HeaderMap::new(), headers] {
        let mut request = Request::get(format!("{CALLBACK}?state={state}&code=test"))
            .body(Body::empty())
            .unwrap();
        *request.headers_mut() = request_headers;
        let result = login.router().oneshot(request).await.unwrap();
        assert_eq!(result.status(), StatusCode::UNAUTHORIZED);
    }
    assert!(login.0.sessions.lock().await.active.is_empty());
}

#[tokio::test]
async fn only_access_tokens_are_relayed_until_expiry_or_same_origin_logout() {
    let login = login();
    let tokens = tokens();
    let access = tokens.access_token.expose_secret().to_owned();
    let response = issue_session(&login.0, &HeaderMap::new(), "/", verified(), tokens)
        .await
        .unwrap();
    let mut headers = browser(&response, SESSION);
    assert!(!headers[header::COOKIE].to_str().unwrap().contains(&access));
    assert!(login
        .bearer(&headers)
        .await
        .is_ok_and(|token| token == access));
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://foreign.example.org"),
    );
    assert!(matches!(
        login.bearer(&headers).await,
        Err(SessionError::Unauthenticated)
    ));
    assert_eq!(
        logout(State(login.clone()), headers.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    headers.insert(header::ORIGIN, HeaderValue::from_static(ORIGIN));
    let renewed = issue_session(&login.0, &headers, "/", verified(), self::tokens())
        .await
        .unwrap();
    assert!(matches!(
        login.bearer(&headers).await,
        Err(SessionError::Unauthenticated)
    ));
    let mut next = browser(&renewed, SESSION);
    next.insert(header::ORIGIN, HeaderValue::from_static(ORIGIN));
    let signed_out = logout(State(login.clone()), next.clone()).await;
    assert_eq!(signed_out.status(), StatusCode::NO_CONTENT);
    assert_eq!(max_age(&signed_out, SESSION), Some(0));
    assert_eq!(max_age(&signed_out, PENDING), Some(0));
    assert!(matches!(
        login.bearer(&next).await,
        Err(SessionError::Unauthenticated)
    ));

    let response = issue_session(&login.0, &headers, "/", verified(), self::tokens())
        .await
        .unwrap();
    let mut headers = browser(&response, SESSION);
    let id = cookie(&headers, SESSION).unwrap();
    headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer"));
    assert!(matches!(
        login.bearer(&headers).await,
        Err(SessionError::Unauthenticated)
    ));
    headers.remove(header::AUTHORIZATION);
    let mut store = login.0.sessions.lock().await;
    let session = store.active.get_mut(&id).unwrap();
    assert!(session.expires.unwrap() <= Instant::now() + Duration::from_secs(120));
    session.expires = Some(Instant::now());
    drop(store);
    assert!(matches!(
        login.bearer(&headers).await,
        Err(SessionError::Unauthenticated)
    ));
}

#[tokio::test]
async fn malformed_identity_and_unusable_credentials_do_not_create_sessions() {
    let login = login();
    let mut empty = verified();
    empty.subject.clear();
    let mut delegated = verified();
    delegated
        .extra
        .insert("act".into(), serde_json::Value::Null);
    let mut expired = verified();
    expired.expires_at = 0;
    let mut invalid = tokens();
    invalid.token_type = "DPoP".to_owned();
    let mut inactive = tokens();
    inactive.expires_in = Some(0);
    for (identity, credentials) in [
        (empty, tokens()),
        (delegated, tokens()),
        (expired, tokens()),
        (verified(), invalid),
        (verified(), inactive),
    ] {
        let result = issue_session(&login.0, &HeaderMap::new(), "/", identity, credentials).await;
        assert_eq!(result.unwrap_err(), StatusCode::UNAUTHORIZED);
    }
    assert!(login.0.sessions.lock().await.active.is_empty());
}

#[cfg(feature = "embed")]
#[tokio::test]
async fn studio_protects_boards_and_api_with_the_same_browser_session() {
    use std::{net::SocketAddr, sync::atomic::AtomicBool};

    use axum::extract::ConnectInfo;
    let login = login();
    let (_stop, stop) = tokio::sync::watch::channel(false);
    let app = Arc::new(crate::Studio {
        bridge: crate::Bridge::new("http://127.0.0.1:1", Duration::from_secs(1)).unwrap(),
        login: Some(login.clone()),
        probe: None,
        passthrough: true,
        sse: true,
        max_pages: 50,
        ready: AtomicBool::new(false),
        stop,
        policy: crate::web::Policy::new(),
    });
    let routes = crate::router(app).layer(axum::Extension(ConnectInfo(SocketAddr::from((
        [127, 0, 0, 1],
        12345,
    )))));
    let get = |path: &str, headers: HeaderMap| {
        let mut request = Request::get(path).body(Body::empty()).unwrap();
        *request.headers_mut() = headers;
        routes.clone().oneshot(request)
    };
    let path = "/em/shop/checkout?branch=main";
    let redirect = get(path, HeaderMap::new()).await.unwrap();
    assert_eq!(redirect.status(), StatusCode::SEE_OTHER);
    let mut untrusted = HeaderMap::new();
    untrusted.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer invalid"),
    );
    let refused = get("/api/model", untrusted).await.unwrap();
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    let (backoff_headers, session) = renewable(&login).await;
    {
        let mut slot = session.grant.lock().await;
        let grant = slot.as_mut().unwrap();
        grant.expires = Instant::now();
        grant.renew_at = Instant::now() + REFRESH_BACKOFF;
    }
    for target in [path, "/api/model", "/api/changes/stream"] {
        let unavailable = get(target, backoff_headers.clone()).await.unwrap();
        assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(!unavailable.headers().contains_key(header::SET_COOKIE));
    }
    let issued = issue_session(&login.0, &HeaderMap::new(), path, verified(), tokens())
        .await
        .unwrap();
    let mut cookie = browser(&issued, SESSION);
    let board = get(path, cookie.clone()).await.unwrap();
    assert_eq!(board.status(), StatusCode::OK);
    assert_eq!(
        board.headers()[header::STRICT_TRANSPORT_SECURITY],
        "max-age=63072000; includeSubDomains"
    );
    let bytes = axum::body::to_bytes(board.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert!(std::str::from_utf8(&bytes)
        .unwrap()
        .contains(r#"<meta name="atlas-auth-mode" content="oidc">"#));
    cookie.insert(header::ORIGIN, HeaderValue::from_static(ORIGIN));
    let mut end = Request::post("/auth/logout").body(Body::empty()).unwrap();
    *end.headers_mut() = cookie.clone();
    assert_eq!(
        routes.clone().oneshot(end).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        get(path, cookie.clone()).await.unwrap().status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        get("/api/model", cookie).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

async fn renewable(login: &Login) -> (HeaderMap, Session) {
    let mut issued = tokens();
    issued.refresh_token = Some(SecretString::from(Uuid::new_v4().to_string()));
    let response = issue_session(&login.0, &HeaderMap::new(), "/", verified(), issued)
        .await
        .unwrap();
    let headers = browser(&response, SESSION);
    let id = cookie(&headers, SESSION).unwrap();
    let session = login.0.sessions.lock().await.active[&id].clone();
    assert_eq!(
        max_age(&response, SESSION),
        login.0.max_session.map(|limit| limit.as_secs())
    );
    assert_eq!(max_age(&response, PENDING), Some(0));
    assert_eq!(session.expires.is_some(), login.0.max_session.is_some());
    (headers, session)
}

#[tokio::test]
async fn concurrent_tabs_share_rotation_and_keep_the_last_refresh_token_when_omitted() {
    let login = login();
    let (headers, session) = renewable(&login).await;
    let rotated = SecretString::from(Uuid::new_v4().to_string());
    let mut next = tokens();
    next.refresh_token = Some(rotated.clone());
    let access = next.access_token.expose_secret().to_owned();
    let original = {
        let mut slot = session.grant.lock().await;
        let grant = slot.as_mut().unwrap();
        grant.renew_at = Instant::now();
        grant.refresh.clone().unwrap()
    };
    let renew = login.bearer_with(&headers, async |refresh| {
        assert!(refresh.expose_secret().eq(original.expose_secret()));
        tokio::task::yield_now().await;
        Ok(next)
    });
    let (first, second) = tokio::join!(biased; renew, login.bearer_with(&headers, async |_| {
        panic!("concurrent refresh")
    }));
    assert!(first.as_ref().is_ok_and(|token| *token == access) && second == first);
    for _ in 0..2 {
        session.grant.lock().await.as_mut().unwrap().expires = Instant::now();
        session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
        let issued = tokens();
        let expected = issued.access_token.expose_secret().to_owned();
        let renewed = login
            .bearer_with(&headers, async |refresh| {
                assert!(refresh.expose_secret().eq(rotated.expose_secret()));
                Ok(issued)
            })
            .await;
        assert!(renewed.is_ok_and(|value| value == expected));
    }
    let id = cookie(&headers, SESSION).unwrap();
    assert_eq!(
        login.0.sessions.lock().await.active[&id].expires,
        session.expires
    );
}

#[tokio::test]
async fn logout_during_refresh_cannot_restore_the_session() {
    let login = login();
    let (mut headers, session) = renewable(&login).await;
    headers.insert(header::ORIGIN, HeaderValue::from_static(ORIGIN));
    session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
    let result = login
        .bearer_with(&headers, async |_| {
            let response = logout(State(login.clone()), headers.clone()).await;
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
            Ok(tokens())
        })
        .await;
    assert!(matches!(result, Err(SessionError::Unauthenticated)));
    assert!(matches!(
        login.bearer(&headers).await,
        Err(SessionError::Unauthenticated)
    ));
}

#[tokio::test]
async fn rejected_or_malformed_refresh_invalidates_the_session() {
    let login = login();
    let mut invalid = tokens();
    invalid.token_type = "DPoP".into();
    let mut unverified = tokens();
    unverified.id_token = Some(SecretString::from(Uuid::new_v4().to_string()));
    for result in [
        Ok(unverified),
        Err(OidcError::HttpStatus(StatusCode::BAD_REQUEST)),
        Ok(invalid),
    ] {
        let (headers, session) = renewable(&login).await;
        session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
        assert!(login.bearer_with(&headers, async |_| result).await.is_err());
        assert!(login.0.sessions.lock().await.active.is_empty());
    }
}

#[tokio::test]
async fn issuer_overload_reuses_only_unexpired_access_and_backs_off() {
    let login = login();
    let (headers, session) = renewable(&login).await;
    let original = login.bearer(&headers).await;
    session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
    let unavailable =
        async |_: &SecretString| Err(OidcError::HttpStatus(StatusCode::SERVICE_UNAVAILABLE));
    let current = login.bearer_with(&headers, unavailable).await;
    assert!(original.is_ok() && current == original);
    assert!(login.bearer(&headers).await.eq(&original));
    {
        let mut slot = session.grant.lock().await;
        let grant = slot.as_mut().unwrap();
        grant.renew_at = Instant::now();
        grant.expires = Instant::now();
    }
    assert!(matches!(
        login.bearer_with(&headers, unavailable).await,
        Err(SessionError::Unavailable)
    ));
    assert!(matches!(
        login
            .bearer_with(&headers, async |_| panic!("retry during backoff"))
            .await,
        Err(SessionError::Unavailable)
    ));
    let original = {
        let mut slot = session.grant.lock().await;
        let grant = slot.as_mut().unwrap();
        assert!(grant.renew_at <= Instant::now() + REFRESH_BACKOFF);
        grant.renew_at = Instant::now();
        grant.refresh.clone().unwrap()
    };
    assert!(matches!(
        login
            .bearer_with(&headers, async |_| Err(OidcError::HttpStatus(
                StatusCode::TOO_MANY_REQUESTS
            )))
            .await,
        Err(SessionError::Unavailable)
    ));
    session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
    let fresh = tokens();
    let expected = fresh.access_token.expose_secret().to_owned();
    let result = login
        .bearer_with(&headers, async |refresh| {
            assert!(refresh.expose_secret().eq(original.expose_secret()));
            Ok(fresh)
        })
        .await;
    assert!(result.is_ok_and(|access| access == expected));
}

#[tokio::test]
async fn cancelled_exchange_cannot_replay_a_possibly_rotated_grant() {
    let login = login();
    let (headers, session) = renewable(&login).await;
    session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
    let (started, received) = tokio::sync::oneshot::channel();
    tokio::select! {
        _ = login.bearer_with(&headers, async |_| {
            let _ = started.send(());
            std::future::pending().await
        }) => panic!("exchange should still be in flight"),
        _ = received => {}
    }
    assert!(login
        .bearer_with(&headers, async |_| panic!("replayed grant"))
        .await
        .is_err());
}

#[tokio::test]
async fn absolute_session_deadline_prevents_refresh() {
    let login = login_with_limit(Some(Duration::from_secs(600)));
    let (headers, session) = renewable(&login).await;
    session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
    let id = cookie(&headers, SESSION).unwrap();
    login
        .0
        .sessions
        .lock()
        .await
        .active
        .get_mut(&id)
        .unwrap()
        .expires = Some(Instant::now());
    assert!(login
        .bearer_with(&headers, async |_| panic!("expired session"))
        .await
        .is_err());
    assert!(login.0.sessions.lock().await.active.is_empty());
}

#[tokio::test]
async fn issuer_can_grant_more_than_one_hour_without_refresh() {
    let login = login();
    let mut issued = tokens();
    issued.expires_in = Some(5400);
    let start = Instant::now();
    let response = issue_session(&login.0, &HeaderMap::new(), "/", verified(), issued)
        .await
        .unwrap();
    let id = cookie(&browser(&response, SESSION), SESSION).unwrap();
    let session = login.0.sessions.lock().await.active[&id].clone();
    let minimum = start + Duration::from_mins(90);
    assert_eq!(max_age(&response, SESSION), Some(5400));
    assert!(session.expires.unwrap() >= minimum);
    assert!(session.grant.lock().await.as_ref().unwrap().expires >= minimum);
}

#[tokio::test]
async fn rotation_preserves_the_operator_deadline_and_issuer_grant_lifetime() {
    let limit = Duration::from_mins(15);
    let login = login_with_limit(Some(limit));
    let start = Instant::now();
    let (headers, session) = renewable(&login).await;
    let deadline = session.expires.unwrap();
    assert!((start + limit..=Instant::now() + limit).contains(&deadline));
    session.grant.lock().await.as_mut().unwrap().renew_at = Instant::now();
    let mut next = tokens();
    next.expires_in = Some(7200);
    assert!(login
        .bearer_with(&headers, async |_| Ok(next))
        .await
        .is_ok());
    let id = cookie(&headers, SESSION).unwrap();
    let current = login.0.sessions.lock().await.active[&id].clone();
    assert_eq!(current.expires, Some(deadline));
    let mut slot = current.grant.lock().await;
    let grant = slot.as_mut().unwrap();
    assert!(grant.expires >= start + Duration::from_secs(7200));
    grant.renew_at = Instant::now();
    drop(slot);
    assert!(login
        .bearer_with(&headers, async |_| panic!("grant outlives session"))
        .await
        .is_ok());
}

#[tokio::test]
async fn cleanup_removes_expired_sessions_but_retains_refreshable_grants() {
    let login = login();
    let (headers, session) = renewable(&login).await;
    let renewable_id = cookie(&headers, SESSION).unwrap();
    session.grant.lock().await.as_mut().unwrap().expires = Instant::now();
    let response = issue_session(&login.0, &HeaderMap::new(), "/", verified(), tokens())
        .await
        .unwrap();
    let expired_id = cookie(&browser(&response, SESSION), SESSION).unwrap();
    let mut store = login.0.sessions.lock().await;
    store.active.get_mut(&expired_id).unwrap().expires = Some(Instant::now());
    store.prune();
    assert!(!store.active.contains_key(&expired_id));
    assert!(store.active.contains_key(&renewable_id));
}

#[test]
fn configured_session_limit_must_be_positive_and_fit_the_clock() {
    assert_eq!(session_limit("7200").unwrap(), Duration::from_secs(7200));
    for value in ["", "0", "-1", "1h", "18446744073709551615"] {
        assert!(session_limit(value).is_err());
    }
}

#[tokio::test]
async fn full_cache_reclaims_the_least_recently_used_session() {
    let login = login();
    let (headers, session) = renewable(&login).await;
    let id = cookie(&headers, SESSION).unwrap();
    let mut store = login.0.sessions.lock().await;
    let mut recent = session;
    recent.last_used += Duration::from_secs(1);
    for _ in 1..MAX_ENTRIES {
        store.active.insert(Uuid::new_v4(), recent.clone());
    }
    store.make_room();
    assert_eq!(store.active.len(), MAX_ENTRIES - 1);
    assert!(!store.active.contains_key(&id));
}

#[tokio::test]
async fn logout_cancels_the_consumed_attempt_before_it_can_issue_a_session() {
    let login = login();
    let response = login.start(&Uri::from_static("/"), &HeaderMap::new()).await;
    let mut headers = browser(&response, PENDING);
    let id = cookie(&headers, PENDING).unwrap();
    let pending = {
        let mut store = login.0.sessions.lock().await;
        let state = store.pending[&id].attempt.state().to_owned();
        store.consume(id, &state).unwrap()
    };
    headers.insert(header::ORIGIN, HeaderValue::from_static(ORIGIN));
    let response = logout(State(login.clone()), headers.clone()).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let result = establish(
        &login.0,
        id,
        &headers,
        &pending.destination,
        Identity::Fixture(verified()),
        tokens(),
    )
    .await;
    assert!(matches!(result, Err(StatusCode::UNAUTHORIZED)));
    assert!(login.0.sessions.lock().await.active.is_empty());
}

#[tokio::test]
async fn exchanging_attempts_count_towards_the_pending_limit_until_expiry() {
    let login = login();
    {
        let mut store = login.0.sessions.lock().await;
        let deadline = Instant::now() + Duration::from_secs(LOGIN_SECONDS);
        for _ in 0..MAX_ENTRIES {
            store.exchanging.insert(Uuid::new_v4(), deadline);
        }
    }
    let uri = Uri::from_static("/");
    assert_eq!(
        login.start(&uri, &HeaderMap::new()).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    *login
        .0
        .sessions
        .lock()
        .await
        .exchanging
        .values_mut()
        .next()
        .unwrap() = Instant::now();
    assert_eq!(
        login.start(&uri, &HeaderMap::new()).await.status(),
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn restarting_login_reclaims_only_the_same_browser_attempt() {
    let login = login();
    let uri = Uri::from_static("/");
    let other = login.start(&uri, &HeaderMap::new()).await;
    let first = login.start(&uri, &HeaderMap::new()).await;
    let headers = browser(&first, PENDING);
    let replacement = login.start(&uri, &headers).await;
    let store = login.0.sessions.lock().await;
    assert_eq!(store.pending.len(), 2);
    assert!(!store
        .pending
        .contains_key(&cookie(&headers, PENDING).unwrap()));
    for response in [other, replacement] {
        let id = cookie(&browser(&response, PENDING), PENDING).unwrap();
        assert!(store.pending.contains_key(&id));
    }
}
