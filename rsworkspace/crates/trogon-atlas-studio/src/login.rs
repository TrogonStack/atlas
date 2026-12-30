use std::{
    collections::HashMap,
    env,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{ensure, Context};
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Json, Router,
};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use trogon_claims::SubjectId;
use trogon_oidc::{
    AuthorizationAttempt, ClaimPolicy, ClientAuthentication, ClientSecret, DirectOidcConfig,
    IdTokenClaims, OidcClient, OidcError, TokenResponse, VerifiedIdToken,
};
use uuid::Uuid;

use crate::avatar::{AvatarUrl, AVATAR_URL_ENV};

const CALLBACK: &str = "/auth/callback";
const PENDING: &str = "__Host-atlas-login";
const SESSION: &str = "__Host-atlas-session";
const LOGIN_SECONDS: u64 = 300;
const MAX_SESSION_ENV: &str = "TROGON_ATLAS_STUDIO_OIDC_MAX_SESSION_SECONDS";
const AUTO_LOGIN_ENV: &str = "TROGON_ATLAS_STUDIO_OIDC_AUTO_LOGIN";
const MAX_ENTRIES: usize = 4096;
pub(crate) const REFRESH_BACKOFF: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SessionError {
    Unauthenticated,
    Unavailable,
}

#[derive(Clone)]
pub(crate) struct Login(Arc<Provider>);

struct Provider {
    config: DirectOidcConfig,
    client: OidcClient,
    auth: ClientAuthentication,
    max_session: Option<Duration>,
    avatar: Option<AvatarUrl>,
    auto_login: bool,
    sessions: std::sync::Mutex<Store>,
}

impl Provider {
    // Store operations never span I/O. A synchronous lock lets cancellation
    // release a login slot in Drop, even when the callback future is aborted.
    fn sessions(&self) -> std::sync::MutexGuard<'_, Store> {
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn begin_exchange(&self, browser: Uuid, state: &str) -> Option<Exchange<'_>> {
        let pending = self.sessions().consume(browser, state)?;
        Some(Exchange {
            provider: self,
            browser,
            pending,
        })
    }
}

struct Exchange<'a> {
    provider: &'a Provider,
    browser: Uuid,
    pending: Pending,
}

impl Drop for Exchange<'_> {
    fn drop(&mut self) {
        self.provider.sessions().exchanging.remove(&self.browser);
    }
}

#[derive(Default)]
struct Store {
    pending: HashMap<Uuid, Pending>,
    exchanging: HashMap<Uuid, Instant>,
    active: HashMap<Uuid, Session>,
}

struct Pending {
    attempt: AuthorizationAttempt,
    destination: String,
    expires: Instant,
}

enum Identity {
    Verified(VerifiedIdToken),
    #[cfg(test)]
    Fixture(IdTokenClaims),
}

impl Identity {
    fn claims(&self) -> &IdTokenClaims {
        match self {
            Self::Verified(identity) => identity.claims(),
            #[cfg(test)]
            Self::Fixture(claims) => claims,
        }
    }

    async fn verify_refresh(
        &self,
        client: &OidcClient,
        token: &SecretString,
    ) -> Result<(), OidcError> {
        match self {
            Self::Verified(original) => {
                let verified = client
                    .verify_refreshed_id_token(
                        token.expose_secret(),
                        original,
                        &ClaimPolicy::default(),
                    )
                    .await?;
                if verified.claims().extra.contains_key("act") {
                    return Err(OidcError::InvalidIdToken);
                }
                Ok(())
            }
            #[cfg(test)]
            Self::Fixture(_) => Err(OidcError::InvalidIdToken),
        }
    }
}

#[derive(Clone)]
struct Session {
    identity: Arc<Identity>,
    expires: Option<Instant>,
    last_used: Instant,
    grant: Arc<Mutex<Option<Grant>>>,
}

struct Grant {
    access: SecretString,
    refresh: Option<SecretString>,
    expires: Instant,
    renew_at: Instant,
    pending_verification: Option<PendingVerification>,
}

struct PendingVerification {
    token: SecretString,
    retry_at: Instant,
}

impl Grant {
    fn new(tokens: TokenResponse, previous: Option<SecretString>) -> Option<Self> {
        let access = tokens.access_token.expose_secret();
        let ttl = tokens.expires_in?;
        let refresh = tokens.refresh_token.or(previous);
        if ttl == 0
            || !tokens.token_type.eq_ignore_ascii_case("Bearer")
            || access.is_empty()
            || !access.bytes().all(|b| b.is_ascii_graphic())
            || refresh
                .as_ref()
                .is_some_and(|r| r.expose_secret().trim().is_empty())
        {
            return None;
        }
        let lifetime = Duration::from_secs(ttl);
        let expires = Instant::now().checked_add(lifetime)?;
        let lead = (lifetime / 5).min(Duration::from_secs(30));
        Some(Self {
            access: tokens.access_token,
            refresh,
            expires,
            renew_at: expires.checked_sub(lead)?,
            pending_verification: tokens.id_token.map(|token| PendingVerification {
                token,
                retry_at: Instant::now(),
            }),
        })
    }
}

impl Store {
    fn prune(&mut self) {
        let now = Instant::now();
        self.pending.retain(|_, entry| entry.expires > now);
        self.exchanging.retain(|_, expires| *expires > now);
        self.active
            .retain(|_, entry| entry.expires.is_none_or(|end| end > now));
    }

    // A closed browser can leave a renewable session with no known deadline.
    // Reclaim the least recently used slot only when a new login needs it.
    fn make_room(&mut self) {
        if self.active.len() >= MAX_ENTRIES {
            if let Some((&id, _)) = self
                .active
                .iter()
                .min_by_key(|(_, session)| session.last_used)
            {
                self.active.remove(&id);
            }
        }
    }

    fn cancel_login(&mut self, headers: &HeaderMap) {
        if let Some(id) = cookie(headers, PENDING) {
            self.pending.remove(&id);
            self.exchanging.remove(&id);
        }
    }

    fn consume(&mut self, browser: Uuid, state: &str) -> Option<Pending> {
        self.prune();
        self.pending
            .get(&browser)?
            .attempt
            .validate_state(state)
            .ok()?;
        let pending = self.pending.remove(&browser)?;
        // Logout can still cancel the attempt while the provider is responding.
        self.exchanging.insert(browser, pending.expires);
        Some(pending)
    }
}

fn configured(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Option<DirectOidcConfig>> {
    let issuer = get("TROGON_ATLAS_STUDIO_OIDC_ISSUER");
    let client = get("TROGON_ATLAS_STUDIO_OIDC_CLIENT_ID");
    let redirect = get("TROGON_ATLAS_STUDIO_OIDC_REDIRECT_URI");
    let secret = get("TROGON_ATLAS_STUDIO_OIDC_CLIENT_SECRET_FILE");
    let scopes = get("TROGON_ATLAS_STUDIO_OIDC_SCOPES");
    if [&issuer, &client, &redirect, &secret, &scopes]
        .iter()
        .all(|value| value.is_none())
    {
        return Ok(None);
    }
    let config = DirectOidcConfig::try_new(
        issuer.context("missing TROGON_ATLAS_STUDIO_OIDC_ISSUER")?,
        client.context("missing TROGON_ATLAS_STUDIO_OIDC_CLIENT_ID")?,
        redirect.context("missing TROGON_ATLAS_STUDIO_OIDC_REDIRECT_URI")?,
        secret,
        scopes
            .as_deref()
            .unwrap_or("openid")
            .split_ascii_whitespace(),
    )?;
    let url = config.redirect_uri.as_url();
    ensure!(
        url.scheme() == "https" && url.path() == CALLBACK && url.query().is_none(),
        "Studio redirect URI must be HTTPS with path /auth/callback and no query"
    );
    Ok(Some(config))
}

fn session_limit(raw: &str) -> anyhow::Result<Duration> {
    let seconds = raw
        .parse::<std::num::NonZeroU64>()
        .with_context(|| format!("{MAX_SESSION_ENV} must be a positive integer"))?;
    let duration = Duration::from_secs(seconds.get());
    ensure!(
        Instant::now().checked_add(duration).is_some(),
        "{MAX_SESSION_ENV} exceeds the clock range"
    );
    Ok(duration)
}

fn auto_login(raw: &str) -> anyhow::Result<bool> {
    raw.parse()
        .with_context(|| format!("{AUTO_LOGIN_ENV} must be true or false"))
}

impl Login {
    pub(crate) async fn from_env() -> anyhow::Result<Option<Self>> {
        let Some(config) =
            configured(|key| env::var_os(key).map(|v| v.into_string().unwrap_or_default()))?
        else {
            return Ok(None);
        };
        let max_session = env::var_os(MAX_SESSION_ENV)
            .map(|v| session_limit(v.to_str().unwrap_or_default()))
            .transpose()?;
        let avatar = env::var_os(AVATAR_URL_ENV)
            .map(|v| AvatarUrl::parse(v.to_str().unwrap_or_default()))
            .transpose()?;
        let auto_login = env::var_os(AUTO_LOGIN_ENV)
            .map_or(Ok(true), |v| auto_login(v.to_str().unwrap_or_default()))?;
        let auth = match &config.client_secret_file {
            Some(path) => {
                let secret = SecretString::from(
                    tokio::fs::read_to_string(path.as_str())
                        .await
                        .context("reading Studio OIDC client secret file")?,
                );
                ClientAuthentication::ClientSecretBasic(ClientSecret::try_new(
                    secret.expose_secret().trim(),
                )?)
            }
            None => ClientAuthentication::Public,
        };
        let client = OidcClient::discover(config.issuer.as_str())
            .await
            .map_err(|_| anyhow::anyhow!("Studio OIDC discovery failed"))?;
        Ok(Some(Self(Arc::new(Provider {
            config,
            client,
            auth,
            max_session,
            avatar,
            auto_login,
            sessions: std::sync::Mutex::default(),
        }))))
    }

    pub(crate) fn avatar_origin(&self) -> Option<&str> {
        self.0.avatar.as_ref().map(AvatarUrl::origin)
    }

    pub(crate) fn auto_login(&self) -> bool {
        self.0.auto_login
    }

    pub(crate) fn router(&self) -> Router {
        Router::new()
            .route(
                "/auth/login",
                get(
                    |State(login): State<Self>, headers: HeaderMap, Query(query): Query<SignIn>| async move {
                        let target = query
                            .return_to
                            .and_then(|path| path.parse().ok())
                            .unwrap_or_else(|| Uri::from_static("/"));
                        login.start(&target, &headers)
                    },
                ),
            )
            .route(CALLBACK, get(callback))
            .route("/auth/session", get(session))
            .route("/auth/logout", post(logout))
            .with_state(self.clone())
    }

    pub(crate) fn start(&self, uri: &Uri, headers: &HeaderMap) -> Response {
        if headers.contains_key(header::AUTHORIZATION) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let config = &self.0.config;
        let scopes: Vec<_> = config
            .scopes
            .as_slice()
            .iter()
            .map(String::as_str)
            .collect();
        let Ok(attempt) = self.0.client.authorization(
            config.client_id.as_str(),
            config.redirect_uri.as_str(),
            &scopes,
        ) else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let mut sessions = self.0.sessions();
        sessions.prune();
        sessions.cancel_login(headers);
        if sessions.pending.len() + sessions.exchanging.len() >= MAX_ENTRIES {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
        let browser = Uuid::new_v4();
        let mut response = Redirect::to(attempt.url().as_str()).into_response();
        set_cookie(&mut response, PENDING, browser, Some(LOGIN_SECONDS));
        let destination = uri.path_and_query().map_or("/", |pq| pq.as_str());
        let destination = if destination.starts_with('/')
            && !destination.starts_with("//")
            && !destination.starts_with("/auth/")
            && !destination.contains('\\')
        {
            destination
        } else {
            "/"
        };
        sessions.pending.insert(
            browser,
            Pending {
                attempt,
                destination: destination.to_owned(),
                expires: Instant::now() + Duration::from_secs(LOGIN_SECONDS),
            },
        );
        response
    }

    fn same_origin(&self, headers: &HeaderMap) -> bool {
        let origin = self
            .0
            .config
            .redirect_uri
            .as_url()
            .origin()
            .ascii_serialization();
        headers
            .get(header::ORIGIN)
            .is_some_and(|h| h == origin.as_str())
    }

    pub(crate) async fn bearer(&self, headers: &HeaderMap) -> Result<String, SessionError> {
        self.bearer_with(headers, async |refresh| {
            self.0
                .client
                .refresh_token(&self.0.config.client_id, refresh, &self.0.auth)
                .await
        })
        .await
    }

    async fn bearer_with(
        &self,
        headers: &HeaderMap,
        renew: impl AsyncFnOnce(&SecretString) -> Result<TokenResponse, OidcError>,
    ) -> Result<String, SessionError> {
        self.bearer_with_verifier(headers, renew, async |identity, token| {
            identity.verify_refresh(&self.0.client, token).await
        })
        .await
    }

    async fn bearer_with_verifier(
        &self,
        headers: &HeaderMap,
        renew: impl AsyncFnOnce(&SecretString) -> Result<TokenResponse, OidcError>,
        verify: impl AsyncFnOnce(&Identity, &SecretString) -> Result<(), OidcError>,
    ) -> Result<String, SessionError> {
        use SessionError::{Unauthenticated, Unavailable};

        if headers.contains_key(header::AUTHORIZATION)
            || (headers.contains_key(header::ORIGIN) && !self.same_origin(headers))
        {
            return Err(Unauthenticated);
        }
        let id = cookie(headers, SESSION).ok_or(Unauthenticated)?;
        let session = self
            .0
            .sessions()
            .active
            .get(&id)
            .cloned()
            .ok_or(Unauthenticated)?;
        // Only block other requests for this session while contacting the issuer.
        let mut slot = session.grant.lock().await;
        if session.expires.is_some_and(|end| end <= Instant::now()) || slot.is_none() {
            self.0.sessions().active.remove(&id);
            return Err(Unauthenticated);
        }
        let current = slot.as_ref().ok_or(Unauthenticated)?;
        if current.pending_verification.is_none()
            && current.refresh.is_some()
            && current.renew_at <= Instant::now()
            && session.expires.is_none_or(|end| current.expires < end)
        {
            // A cancelled exchange may have rotated the grant. Never replay it.
            let mut old = slot.take().ok_or(Unauthenticated)?;
            *slot = match renew(old.refresh.as_ref().ok_or(Unauthenticated)?).await {
                Ok(tokens) => Grant::new(tokens, old.refresh),
                Err(OidcError::HttpStatus(status))
                    if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS =>
                {
                    old.renew_at = Instant::now() + REFRESH_BACKOFF;
                    Some(old)
                }
                Err(_) => None,
            };
        }
        // The issuer may already have rotated the refresh token. Keep the
        // replacement quarantined until we can verify its ID token.
        if let Some(grant) = slot.as_mut() {
            if let Some(check) = &mut grant.pending_verification {
                if check.retry_at <= Instant::now() {
                    match verify(&session.identity, &check.token).await {
                        Ok(()) => grant.pending_verification = None,
                        Err(error) if temporary_key_failure(&error) => {
                            check.retry_at = Instant::now() + REFRESH_BACKOFF;
                        }
                        Err(_) => *slot = None,
                    }
                }
            }
        }
        // Logout or a new sign-in may have removed the session during I/O.
        let mut sessions = self.0.sessions();
        let active = sessions.active.get_mut(&id).ok_or(Unauthenticated)?;
        let now = Instant::now();
        if active.expires.is_some_and(|end| end <= now) || slot.is_none() {
            sessions.active.remove(&id);
            return Err(Unauthenticated);
        }
        let grant = slot.as_ref().ok_or(Unauthenticated)?;
        if grant.pending_verification.is_some() || grant.expires <= now {
            return Err(Unavailable);
        }
        active.last_used = now;
        Ok(grant.access.expose_secret().to_owned())
    }
}

fn temporary_key_failure(error: &OidcError) -> bool {
    match error {
        OidcError::JwksUnavailable | OidcError::Http(_) => true,
        OidcError::HttpStatus(status) => {
            status.is_server_error() || *status == StatusCode::TOO_MANY_REQUESTS
        }
        _ => false,
    }
}

#[derive(Deserialize)]
struct SignIn {
    return_to: Option<String>,
}

#[derive(Deserialize)]
struct Callback {
    state: String,
    code: String,
    error: Option<String>,
    iss: Option<String>,
}

async fn callback(
    State(login): State<Login>,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Result<Response, StatusCode> {
    let provider = &login.0;
    let browser = cookie(&headers, PENDING).ok_or(StatusCode::UNAUTHORIZED)?;
    if query.error.is_some()
        || query
            .iss
            .as_deref()
            .is_some_and(|iss| iss != provider.config.issuer.as_str())
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let exchange = provider
        .begin_exchange(browser, &query.state)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let pending = &exchange.pending;
    let tokens = provider
        .client
        .exchange_code(&pending.attempt, &query.state, &query.code, &provider.auth)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let id_token = tokens.id_token.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let identity = provider
        .client
        .verify_id_token_with_policy(
            id_token.expose_secret(),
            &pending.attempt,
            &ClaimPolicy::default(),
        )
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    establish(
        provider,
        browser,
        &headers,
        &pending.destination,
        Identity::Verified(identity),
        tokens,
    )
}

fn establish(
    provider: &Provider,
    browser: Uuid,
    headers: &HeaderMap,
    destination: &str,
    identity: Identity,
    tokens: TokenResponse,
) -> Result<Response, StatusCode> {
    let claims = identity.claims();
    let subject =
        SubjectId::try_from(claims.subject.as_str()).map_err(|_| StatusCode::UNAUTHORIZED)?;
    let subject = subject.as_str();
    if subject.len() > 255
        || !subject.is_ascii()
        || subject.trim() != subject
        || subject.chars().any(char::is_control)
        || claims.extra.contains_key("act")
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .as_secs();
    let identity_lifetime = claims.expires_at.saturating_sub(now);
    if identity_lifetime == 0 {
        return Err(StatusCode::UNAUTHORIZED);
    }
    // An ID token authenticates sign-in. Only the issuer knows how long a
    // renewable grant will remain valid, including after rotation.
    let mut tokens = tokens;
    // The callback already verified the initial ID token.
    tokens.id_token = None;
    let ttl = if tokens.refresh_token.is_some() && tokens.expires_in.is_some() {
        provider.max_session
    } else {
        let seconds = identity_lifetime.min(tokens.expires_in.unwrap_or(identity_lifetime));
        tokens.expires_in = Some(seconds);
        tokens.refresh_token = None;
        let lifetime = Duration::from_secs(seconds);
        Some(
            provider
                .max_session
                .map_or(lifetime, |limit| limit.min(lifetime)),
        )
    };
    let started = Instant::now();
    let expires = match ttl {
        Some(duration) => Some(
            started
                .checked_add(duration)
                .ok_or(StatusCode::UNAUTHORIZED)?,
        ),
        None => None,
    };
    let grant = Grant::new(tokens, None).ok_or(StatusCode::UNAUTHORIZED)?;
    let mut sessions = provider.sessions();
    sessions.prune();
    sessions
        .exchanging
        .remove(&browser)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if let Some(old) = cookie(headers, SESSION) {
        sessions.active.remove(&old);
    }
    sessions.make_room();
    let id = Uuid::new_v4();
    sessions.active.insert(
        id,
        Session {
            identity: Arc::new(identity),
            last_used: started,
            grant: Arc::new(Mutex::new(Some(grant))),
            expires,
        },
    );
    let mut response = Redirect::to(destination).into_response();
    set_cookie(&mut response, PENDING, Uuid::nil(), Some(0));
    set_cookie(&mut response, SESSION, id, ttl.map(|d| d.as_secs()));
    Ok(response)
}

/// What the browser may show about the person who is signed in.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Profile {
    name: Option<String>,
    username: Option<String>,
    email: Option<String>,
    avatar_url: Option<String>,
}

impl Profile {
    fn new(claims: &IdTokenClaims, avatar: Option<&AvatarUrl>) -> Self {
        let claim = |key: &str| {
            let value = claims.extra.get(key)?.as_str()?.trim();
            (!value.is_empty()).then(|| value.to_owned())
        };
        let username = claim("preferred_username");
        Self {
            name: claim("name"),
            avatar_url: avatar
                .zip(username.as_deref())
                .and_then(|(avatar, username)| avatar.for_username(username)),
            username,
            email: claim("email"),
        }
    }
}

async fn session(State(login): State<Login>, headers: HeaderMap) -> Result<Response, StatusCode> {
    login.bearer(&headers).await.map_err(|error| match error {
        SessionError::Unauthenticated => StatusCode::UNAUTHORIZED,
        SessionError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    })?;
    let identity = cookie(&headers, SESSION)
        .and_then(|id| {
            let sessions = login.0.sessions();
            sessions.active.get(&id).map(|s| s.identity.clone())
        })
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let profile = Profile::new(identity.claims(), login.0.avatar.as_ref());
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(profile)).into_response())
}

async fn logout(State(login): State<Login>, headers: HeaderMap) -> Response {
    if !login.same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut sessions = login.0.sessions();
    if let Some(id) = cookie(&headers, SESSION) {
        sessions.active.remove(&id);
    }
    sessions.cancel_login(&headers);
    let mut response = StatusCode::NO_CONTENT.into_response();
    set_cookie(&mut response, SESSION, Uuid::nil(), Some(0));
    set_cookie(&mut response, PENDING, Uuid::nil(), Some(0));
    response
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<Uuid> {
    let mut found = None;
    for header in headers.get_all(header::COOKIE) {
        for raw in header.to_str().ok()?.split(';') {
            if let Some((key, value)) = raw.trim().split_once('=') {
                if key == name {
                    if found.is_some() {
                        return None;
                    }
                    found = Some(Uuid::parse_str(value).ok()?);
                }
            }
        }
    }
    found
}

fn set_cookie(response: &mut Response, name: &str, id: Uuid, seconds: Option<u64>) {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    let age = seconds
        .map(|s| format!("; Max-Age={s}"))
        .unwrap_or_default();
    if let Ok(mut value) = HeaderValue::from_str(&format!(
        "{name}={id}; Path=/{age}; HttpOnly; Secure; SameSite=Lax"
    )) {
        value.set_sensitive(true);
        headers.append(header::SET_COOKIE, value);
    }
}

#[cfg(test)]
mod tests;
