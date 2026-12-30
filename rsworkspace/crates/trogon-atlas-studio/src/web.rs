use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::{login::SessionError, number, setting, App};

struct Bucket {
    since: Instant,
    requests: usize,
    assets: usize,
    slots: Arc<Semaphore>,
}
pub struct Policy {
    buckets: Mutex<HashMap<IpAddr, Bucket>>,
    window: Duration,
    rate: usize,
    static_rate: usize,
    streams: usize,
    origins: Vec<String>,
    csp: HeaderValue,
    hsts: bool,
}
impl Policy {
    pub fn new(avatar_origin: Option<&str>) -> Self {
        let ws = setting("TROGON_ATLAS_STUDIO_NATS_WS_URL")
            .and_then(|s| url::Url::parse(&s).ok())
            .filter(|u| matches!(u.scheme(), "ws" | "wss"))
            .map(|url| format!(" {}", url.origin().ascii_serialization()))
            .unwrap_or_default();
        let avatars = avatar_origin
            .map(|origin| format!(" {origin}"))
            .unwrap_or_default();
        let csp = format!("default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:{avatars}; connect-src 'self'{ws}; frame-ancestors 'none'");
        Self {
            buckets: Mutex::default(),
            window: Duration::from_millis(number("RATE_WINDOW_MS", 60000) as u64),
            rate: number("RATE_MAX", 600),
            static_rate: number("STATIC_RATE_MAX", 1000),
            streams: number("SSE_MAX_PER_IP", 4).min(Semaphore::MAX_PERMITS),
            origins: setting("TROGON_ATLAS_STUDIO_CORS_ORIGINS")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            csp: csp
                .parse()
                .unwrap_or_else(|_| HeaderValue::from_static("default-src 'self'")),
            hsts: setting("NODE_ENV").as_deref() == Some("production") || cfg!(feature = "embed"),
        }
    }
    fn admit(&self, ip: IpAddr, path: &str) -> Result<Option<OwnedSemaphorePermit>, u64> {
        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if buckets.len() >= 10000 && !buckets.contains_key(&ip) {
            buckets.retain(|_, b| {
                b.since.elapsed() < self.window || b.slots.available_permits() != self.streams
            });
            if buckets.len() >= 10000 {
                return Err(30);
            }
        }
        let bucket = buckets.entry(ip).or_insert_with(|| Bucket {
            since: Instant::now(),
            requests: 0,
            assets: 0,
            slots: Arc::new(Semaphore::new(self.streams)),
        });
        if bucket.since.elapsed() >= self.window {
            bucket.since = Instant::now();
            bucket.requests = 0;
            bucket.assets = 0;
        }
        let (count, max) = if path.starts_with("/api/") || path.starts_with("/auth/") {
            (&mut bucket.requests, self.rate)
        } else {
            (&mut bucket.assets, self.static_rate)
        };
        if self.rate > 0 && max > 0 && *count >= max {
            return Err(self.window.saturating_sub(bucket.since.elapsed()).as_secs() + 1);
        }
        *count += 1;
        if path == "/api/changes/stream" {
            return bucket
                .slots
                .clone()
                .try_acquire_owned()
                .map(Some)
                .map_err(|_| 30);
        }
        Ok(None)
    }
}
pub struct StreamSlot {
    _permit: OwnedSemaphorePermit,
}
pub async fn guard(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut req: Request,
    next: Next,
) -> Response {
    let started = Instant::now();
    let path = req.uri().path().to_owned();
    let probe = matches!(path.as_str(), "/-/readiness" | "/-/liveness");
    let p = &app.policy;
    let origin = req
        .headers()
        .get("origin")
        .filter(|o| {
            p.origins
                .iter()
                .any(|v| v == "*" || o.as_bytes() == v.as_bytes())
        })
        .cloned();
    let id = req
        .headers()
        .get("x-request-id")
        .filter(|v| !v.is_empty() && v.len() <= 128 && v.to_str().is_ok())
        .cloned()
        .unwrap_or_else(|| HeaderValue::from(uuid::Uuid::new_v4().as_u64_pair().0));
    req.headers_mut().insert("x-request-id", id.clone());
    let mut response = if req.method() == Method::OPTIONS {
        if origin.is_some() {
            StatusCode::NO_CONTENT
        } else {
            StatusCode::METHOD_NOT_ALLOWED
        }
        .into_response()
    } else if probe {
        next.run(req).await
    } else {
        match p.admit(peer.ip(), &path) {
            Err(seconds) => (
                StatusCode::TOO_MANY_REQUESTS,
                [("retry-after", seconds.to_string())],
                Json(json!({"error":"rate limit exceeded"})),
            )
                .into_response(),
            Ok(slot) => {
                if let Some(permit) = slot {
                    req.extensions_mut()
                        .insert(Arc::new(StreamSlot { _permit: permit }));
                }
                next.run(req).await
            }
        }
    };
    if !probe {
        eprintln!(
            "{}",
            json!({"event":"http_request","status":response.status().as_u16(),"duration_ms":started.elapsed().as_millis(),"path":path,"ip":peer.ip(),"request_id":id.to_str().ok()})
        );
    }
    let h = response.headers_mut();
    h.insert("x-request-id", id);
    for (key, value) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-resource-policy", "same-origin"),
        ("cross-origin-opener-policy", "same-origin"),
        (
            "permissions-policy",
            "geolocation=(), microphone=(), camera=()",
        ),
        ("cache-control", "no-store"),
    ] {
        h.insert(key, HeaderValue::from_static(value));
    }
    h.insert("content-security-policy", p.csp.clone());
    if p.hsts {
        h.insert(
            "strict-transport-security",
            HeaderValue::from_static("max-age=63072000; includeSubDomains"),
        );
    }
    if let Some(origin) = origin {
        let rpc = path
            .strip_prefix("/api/rpc")
            .and_then(crate::rpc::read)
            .is_some();
        h.insert("access-control-allow-origin", origin);
        h.insert("vary", HeaderValue::from_static("Origin"));
        h.insert(
            "access-control-allow-methods",
            HeaderValue::from_static(if rpc { "POST, OPTIONS" } else { "GET, OPTIONS" }),
        );
        h.insert(
            "access-control-allow-headers",
            HeaderValue::from_static(
                "Content-Type, Authorization, X-Request-Id, x-trogon-atlas-branch, X-Grpc-Web, X-User-Agent, Grpc-Timeout",
            ),
        );
        if rpc {
            h.insert(
                "access-control-expose-headers",
                HeaderValue::from_static("Grpc-Status, Grpc-Message, X-Request-Id"),
            );
        }
        h.insert("access-control-max-age", HeaderValue::from_static("600"));
        h.insert(
            "cross-origin-resource-policy",
            HeaderValue::from_static("cross-origin"),
        );
    }
    response
}

#[cfg(feature = "embed")]
fn read(path: &str) -> std::future::Ready<Option<Vec<u8>>> {
    use rust_embed::RustEmbed;
    #[derive(RustEmbed)]
    #[folder = "../../../tsworkspace/webapps/studio/dist/"]
    struct Assets;
    std::future::ready(Assets::get(path).map(|f| f.data.into_owned()))
}
#[cfg(not(feature = "embed"))]
async fn read(path: &str) -> Option<Vec<u8>> {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tsworkspace/webapps/studio/dist");
    let root = tokio::fs::canonicalize(dist).await.ok()?;
    let file = tokio::fs::canonicalize(root.join(path)).await.ok()?;
    if !file.starts_with(root) {
        return None;
    }
    tokio::fs::read(file).await.ok()
}
fn oidc_document(data: Vec<u8>, signed_in: bool) -> Option<Vec<u8>> {
    let mut html = String::from_utf8(data).ok()?;
    let end = html.find("</head>")?;
    if !signed_in {
        html.insert_str(
            end,
            r#"<meta name="atlas-auth-state" content="signed-out">"#,
        );
    }
    html.insert_str(end, r#"<meta name="atlas-auth-mode" content="oidc">"#);
    Some(html.into_bytes())
}

pub async fn assets(State(app): State<App>, uri: Uri, headers: HeaderMap) -> Response {
    let mut path = uri.path().trim_start_matches('/');
    if path.starts_with("auth/")
        || path
            .split('/')
            .any(|part| part.starts_with('.') || part.contains('\\'))
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let document = headers.get("accept").is_none_or(|v| {
        v.to_str().is_ok_and(|s| {
            s.is_empty()
                || s.split(',').any(|part| {
                    matches!(
                        part.split(';').next().unwrap_or_default().trim(),
                        "text/html" | "application/xhtml+xml"
                    )
                })
        })
    });
    if path.is_empty() {
        path = "index.html";
    }
    let mut data = if let Some(content) = read(path).await {
        content
    } else if document {
        path = "index.html";
        let Some(content) = read(path).await else {
            return StatusCode::NOT_FOUND.into_response();
        };
        content
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if path == "index.html" {
        if let Some(login) = &app.login {
            let signed_in = match login.bearer(&headers).await {
                Ok(_) => true,
                Err(SessionError::Unauthenticated) if login.auto_login() => {
                    return login.start(&uri, &headers)
                }
                Err(SessionError::Unauthenticated) => false,
                Err(SessionError::Unavailable) => {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response()
                }
            };
            let Some(html) = oidc_document(data, signed_in) else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            data = html;
        }
    }
    (
        [(
            "content-type",
            mime_guess::from_path(path)
                .first_or_octet_stream()
                .to_string(),
        )],
        data,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oidc_requires_a_place_to_declare_cookie_authentication() {
        assert!(oidc_document(b"<html><body></body></html>".to_vec(), true).is_none());
        assert!(oidc_document(vec![0xff], true).is_none());
    }

    #[test]
    fn pictures_load_only_from_the_configured_host() {
        let images = |origin| {
            let policy = Policy::new(origin);
            let csp = policy.csp.to_str().unwrap_or_default().to_owned();
            csp.split("; ")
                .find(|directive| directive.starts_with("img-src"))
                .map(str::to_owned)
        };
        assert_eq!(images(None).as_deref(), Some("img-src 'self' data:"));
        assert_eq!(
            images(Some("https://avatars.example.org")).as_deref(),
            Some("img-src 'self' data: https://avatars.example.org")
        );
    }

    #[test]
    fn stream_reservation_covers_the_upstream_auth_check() {
        let policy = Policy {
            streams: 1,
            rate: 0,
            ..Policy::new(None)
        };
        let ip = IpAddr::from([127, 0, 0, 1]);
        let reserve = || policy.admit(ip, "/api/changes/stream");
        let first = reserve();
        assert!(matches!(first, Ok(Some(_))));
        assert!(reserve().is_err());
        drop(first);
        assert!(matches!(reserve(), Ok(Some(_))));
    }
}
