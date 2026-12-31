use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::{
    extract::{Path, Request, State},
    http::{HeaderMap, Method, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    Json,
};
use secrecy::ExposeSecret;
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tonic::{Code, Status};
use trogon_oidc::bearer_token;

use crate::{login::SessionError, safe, upstream::Upstream, web::StreamSlot, App};

pub struct Reads {
    pub(crate) upstream: Upstream,
    pub(crate) token: Option<String>,
    pub(crate) branch: Option<String>,
    pub max_pages: usize,
}
type Params = HashMap<String, String>;
type Result<T> = std::result::Result<T, Status>;

fn bad() -> Status {
    Status::invalid_argument("invalid request")
}
fn error(status: &Status) -> Response {
    let http = match status.code() {
        Code::InvalidArgument => 400,
        Code::DeadlineExceeded => 504,
        Code::NotFound => 404,
        Code::AlreadyExists | Code::Aborted => 409,
        Code::PermissionDenied => 403,
        Code::ResourceExhausted => 429,
        Code::FailedPrecondition => 412,
        Code::Unimplemented => 501,
        Code::Unavailable => 503,
        Code::Unauthenticated => 401,
        Code::DataLoss => 502,
        _ => 500,
    };
    let message = match status.code() {
        Code::Unauthenticated => "unauthenticated",
        _ if http == 500 => "upstream request failed",
        _ if status.message().to_ascii_lowercase().contains("bearer ")
            || status.message().contains("://") =>
        {
            "request failed"
        }
        _ => status.message(),
    };
    (
        StatusCode::from_u16(http).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(json!({"error":message})),
    )
        .into_response()
}
pub(crate) fn valid_branch(raw: &str) -> bool {
    let name = if let Some(owned) = raw.strip_prefix('@') {
        let Some((owner, name)) = owned.split_once(':') else {
            return false;
        };
        if !safe(owner) {
            return false;
        }
        name
    } else {
        raw
    };
    !name.eq_ignore_ascii_case("meta") && name.split('/').count() <= 2 && name.split('/').all(safe)
}
fn changeset_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|v| v.to_string() == id)
}
fn component(raw: &str) -> Result<&str> {
    safe(raw).then_some(raw).ok_or_else(bad)
}
fn namespaces(raw: &str) -> Result<Vec<&str>> {
    if raw.len() > 4096 {
        return Err(bad());
    }
    raw.split(',')
        .filter(|v| !v.is_empty())
        .map(component)
        .collect()
}
fn parse_params(query: &str) -> Result<Params> {
    let mut map = Params::new();
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if name.contains('[') || map.insert(name.into_owned(), value.into_owned()).is_some() {
            return Err(bad());
        }
    }
    Ok(map)
}
pub(crate) async fn credential(app: &App, headers: &HeaderMap) -> Result<Option<String>> {
    let denied = || Status::unauthenticated("unauthenticated");
    if let Some(login) = &app.login {
        // Atlas Server verifies the token. An unusable header is refused here, so
        // it never acts through the browser session it arrived with.
        if app.api_tokens {
            if let Some(token) = bearer_token(headers).map_err(|_| denied())? {
                return Ok(Some(token.expose_secret().to_owned()));
            }
        }
        return login
            .bearer(headers)
            .await
            .map(Some)
            .map_err(|error| match error {
                SessionError::Unauthenticated => denied(),
                SessionError::Unavailable => Status::unavailable("sign-in provider unavailable"),
            });
    }
    if headers.get_all("authorization").iter().count() > 1 {
        return Err(denied());
    }
    let provided = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if app.passthrough {
        return provided.map(|v| Some(v.to_owned())).ok_or_else(denied);
    }
    if let Some(expected) = &app.probe {
        if !bool::from(
            Sha256::digest(expected).ct_eq(&Sha256::digest(provided.ok_or_else(denied)?)),
        ) {
            return Err(denied());
        }
    }
    Ok(app.probe.clone())
}

pub async fn handle(State(app): State<App>, Path(path): Path<String>, req: Request) -> Response {
    match dispatch(app, &path, req).await {
        Ok(response) => response,
        Err(status) => error(&status),
    }
}
async fn dispatch(app: App, path: &str, req: Request) -> Result<Response> {
    if !matches!(*req.method(), Method::GET | Method::HEAD) {
        return Err(Status::permission_denied("Studio is read-only"));
    }
    if req.uri().path().to_ascii_lowercase().contains("%2f") {
        return Err(bad());
    }
    let headers = req.headers().clone();
    let token = if path == "info" {
        app.probe.clone()
    } else {
        credential(&app, &headers).await?
    };
    let q = parse_params(req.uri().query().unwrap_or_default())?;
    let header = |key: &str| headers.get(key).and_then(|v| v.to_str().ok());
    let branch = if matches!(path, "info" | "nats-auth") {
        None
    } else {
        q.get("branch")
            .map(String::as_str)
            .or_else(|| header("x-trogon-atlas-branch"))
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    if branch.as_deref().is_some_and(|v| !valid_branch(v)) {
        return Err(bad());
    }
    let reads = Reads {
        upstream: app
            .upstream
            .with_request_id(header("x-request-id").unwrap_or_default()),
        token,
        branch,
        max_pages: app.max_pages,
    };
    if matches!(path, "nats-auth" | "changes/stream") {
        if app.passthrough {
            reads.upstream.info(reads.token.as_deref()).await?;
        }
        if path == "nats-auth" {
            return Ok(
                Json(json!({"token":null,"transport":if app.sse{"sse"}else{"nats"}}))
                    .into_response(),
            );
        }
        let cursor = header("last-event-id")
            .or_else(|| q.get("after").map(String::as_str))
            .unwrap_or_default()
            .to_owned();
        let slot = req
            .extensions()
            .get::<Arc<StreamSlot>>()
            .cloned()
            .ok_or_else(|| Status::internal("missing slot"))?;
        return Ok(stream(app, reads, cursor, slot, headers));
    }
    let namespace = q.get("namespace").map_or("", String::as_str);
    let parts = path.split('/').collect::<Vec<_>>();
    let data = match parts.as_slice() {
        ["info"] => reads.server_info().await?,
        ["model" | "overview" | "event-models"] => {
            reads.list_view(path, namespaces(namespace)?).await?
        }
        ["type-libraries", "messages"] => reads.messages(component(namespace)?).await?,
        ["event-model", ns, slug] => {
            let at = q.get("asOf").map_or("", String::as_str);
            if !at.is_empty() && reads.branch.is_some() {
                return Err(Status::invalid_argument(
                    "asOf reads baseline history only; drop branch",
                ));
            }
            if !at.is_empty() && !changeset_id(at) {
                return Err(bad());
            }
            reads
                .board(
                    trogon_atlas_proto::Id {
                        namespace: component(ns)?.into(),
                        slug: component(slug)?.into(),
                        version: 1,
                    },
                    at,
                )
                .await?
        }
        _ => return Err(Status::not_found("not found")),
    };
    Ok(Json(data).into_response())
}

fn stream(
    app: App,
    mut reads: Reads,
    mut cursor: String,
    slot: Arc<StreamSlot>,
    headers: HeaderMap,
) -> Response {
    let mut stop = app.stop.clone();
    let events = async_stream::stream! {
        let _slot = slot;
        // Flush through buffering proxies even when the first change page is empty.
        yield Ok::<_,std::convert::Infallible>(Event::default().comment("connected"));
        let mut failures = 0;
        while !*stop.borrow() {
            if app.login.is_some() {
                match credential(&app, &headers).await {
                    Ok(token) => reads.token = token,
                    Err(status) if status.code() == Code::Unauthenticated => break,
                    Err(_) => {
                        yield Ok(Event::default().event("error").data(r#"{"message":"sign-in provider unavailable"}"#));
                        break;
                    }
                }
            }
            let next = tokio::select! {
                _ = stop.changed() => break,
                result = reads.changes(&cursor) => result,
            };
            let delay = match next {
                Ok(page) => {
                    failures = 0;
                    if let Some(token) = page["nextToken"].as_str() {
                        if token.contains(['\r','\n','\0']) { break; }
                        cursor = token.to_owned();
                    }
                    if page["events"].as_array().is_some_and(|v|!v.is_empty()) {
                        let data = json!({"events":page["events"],"nextToken":cursor});
                        yield Ok(Event::default().id(&cursor).data(data.to_string()));
                    }
                    Duration::from_millis(750)
                }
                Err(e) => {
                    failures += 1;
                    let fatal = failures >= 10 || matches!(e.code(), Code::Unauthenticated | Code::PermissionDenied);
                    let event = if fatal { "fatal" } else { "error" };
                    yield Ok(Event::default().event(event).data(r#"{"message":"upstream unavailable"}"#));
                    if fatal { break; }
                    Duration::from_secs((1u64 << (failures - 1)).min(30))
                }
            };
            tokio::select! { _ = stop.changed() => break, () = tokio::time::sleep(delay) => {} }
        }
    };
    Sse::new(events)
        .keep_alive(KeepAlive::default())
        .into_response()
}
