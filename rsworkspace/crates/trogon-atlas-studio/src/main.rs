mod api;
mod avatar;
mod board;
mod login;
mod rpc;
mod upstream;
mod web;

use std::{
    env,
    future::{Future, IntoFuture},
    net::SocketAddr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use axum::{
    extract::State,
    http::{StatusCode, Uri},
    middleware,
    routing::get,
    Router,
};
use login::Login;
use tokio::{net::TcpListener, signal, sync::watch, time};
use upstream::Upstream;

const DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
const API_TOKENS_ENV: &str = "TROGON_ATLAS_STUDIO_API_TOKENS";

struct Studio {
    upstream: Upstream,
    login: Option<Login>,
    api_tokens: bool,
    probe: Option<String>,
    passthrough: bool,
    sse: bool,
    max_pages: usize,
    ready: AtomicBool,
    stop: watch::Receiver<bool>,
    policy: web::Policy,
}
type App = Arc<Studio>;

fn setting(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}
fn number(name: &str, default: usize) -> usize {
    setting(&format!("TROGON_ATLAS_STUDIO_{name}"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
fn safe(value: &str) -> bool {
    (1..=200).contains(&value.len())
        && !value.starts_with('.')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn require_secure_upstream(endpoint: &str, externally_secured: Option<&str>) -> anyhow::Result<()> {
    anyhow::ensure!(
        endpoint.starts_with("https://") || externally_secured == Some("true"),
        "Studio OIDC requires an HTTPS TROGON_ATLAS_GRPC endpoint or TROGON_ATLAS_STUDIO_GRPC_EXTERNALLY_SECURED=true for a protected transport"
    );
    Ok(())
}

fn require_login_for_api_tokens(api_tokens: bool, login: bool) -> anyhow::Result<()> {
    anyhow::ensure!(
        login || !api_tokens,
        "{API_TOKENS_ENV} adds API tokens to native OIDC sign-in; without it use TROGON_ATLAS_AUTH_PASSTHROUGH"
    );
    Ok(())
}

impl Studio {
    async fn new(stop: watch::Receiver<bool>) -> anyhow::Result<App> {
        let login = Login::from_env().await?;
        let api_tokens = setting(API_TOKENS_ENV).as_deref() == Some("true");
        require_login_for_api_tokens(api_tokens, login.is_some())?;
        let probe = setting("TROGON_ATLAS_AUTH_TOKEN");
        let passthrough =
            login.is_some() || setting("TROGON_ATLAS_AUTH_PASSTHROUGH").as_deref() == Some("true");
        let sse = passthrough || probe.is_some() || setting("NATS_WS_AUTH_TOKEN").is_some();
        let endpoint =
            setting("TROGON_ATLAS_GRPC").unwrap_or_else(|| "http://127.0.0.1:50069".into());
        if login.is_some() {
            require_secure_upstream(
                &endpoint,
                setting("TROGON_ATLAS_STUDIO_GRPC_EXTERNALLY_SECURED").as_deref(),
            )?;
        }
        let ms = number("GRPC_TIMEOUT_MS", 15000);
        let timeout = Duration::from_millis(if ms == 0 { 15000 } else { ms as u64 });
        let policy = web::Policy::new(login.as_ref().and_then(Login::avatar_origin));
        Ok(Arc::new(Self {
            upstream: Upstream::new(&endpoint, timeout)?,
            login,
            api_tokens,
            probe,
            passthrough,
            sse,
            max_pages: number("MAX_PAGES", 50).max(1),
            ready: AtomicBool::new(false),
            stop,
            policy,
        }))
    }
    async fn monitor(self: Arc<Self>) {
        let mut timer = time::interval(Duration::from_secs(10));
        loop {
            timer.tick().await;
            let check = self.upstream.info(self.probe.as_deref());
            let ready = match time::timeout(Duration::from_secs(2), check).await {
                Ok(Ok(())) => true,
                Ok(Err(e)) => {
                    self.passthrough
                        && self.probe.is_none()
                        && e.code() == tonic::Code::Unauthenticated
                }
                Err(_) => false,
            };
            self.ready.store(ready, Ordering::Relaxed);
        }
    }
}

async fn health(State(app): State<App>, uri: Uri) -> (StatusCode, String) {
    let live = uri.path() == "/-/liveness";
    let mut checks = vec![("ping", true)];
    if !live {
        checks.extend([
            ("upstream", app.ready.load(Ordering::Relaxed)),
            ("shutdown", !*app.stop.borrow()),
        ]);
    }
    let ok = checks.iter().all(|(_, pass)| *pass);
    let mut text = if ok { "ok\n" } else { "not ready\n" }.to_owned();
    if uri
        .query()
        .is_some_and(|q| q.split('&').any(|v| v.split('=').next() == Some("verbose")))
    {
        text = checks
            .into_iter()
            .map(|(name, pass)| {
                if pass {
                    format!("[+]{name} ok\n")
                } else {
                    format!("[-]{name} failed\n")
                }
            })
            .collect();
        use std::fmt::Write;
        let _ = writeln!(
            text,
            "{} check {}",
            if live { "liveness" } else { "readiness" },
            if ok { "passed" } else { "failed" }
        );
    }
    (
        if ok {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        },
        text,
    )
}

fn router(app: App) -> Router {
    let mut routes = Router::new()
        .route("/-/liveness", get(health))
        .route("/-/readiness", get(health))
        .route(
            "/api",
            axum::routing::any(|| async {
                (
                    StatusCode::NOT_FOUND,
                    axum::Json(serde_json::json!({"error":"not found"})),
                )
            }),
        )
        .route(
            "/api/rpc/{service}/{method}",
            axum::routing::post(rpc::handle),
        )
        .route("/api/{*path}", axum::routing::any(api::handle))
        .fallback(get(web::assets))
        .with_state(app.clone());
    if let Some(login) = &app.login {
        routes = routes.merge(login.router());
    }
    routes.layer(middleware::from_fn_with_state(app, web::guard))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let host = setting("HOST").unwrap_or_else(|| "127.0.0.1".into());
    let port = setting("PORT")
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(8787);
    let (tx, stop) = watch::channel(false);
    let app = Studio::new(stop).await?;
    let listener = TcpListener::bind((host.as_str(), port)).await?;
    if !listener.local_addr()?.ip().is_loopback() && !app.passthrough && app.probe.is_none() {
        eprintln!("Warning: Studio reads are unauthenticated on a non-loopback address");
    }
    eprintln!("Studio listening on {}", listener.local_addr()?);
    tokio::spawn(app.clone().monitor());
    serve(listener, router(app), tx, shutdown_signal(), DRAIN_TIMEOUT).await?;
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut term) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
        tokio::select! {
            _ = term.recv() => {}
            _ = signal::ctrl_c() => {}
        }
        return;
    }
    let _ = signal::ctrl_c().await;
}

async fn serve(
    listener: TcpListener,
    routes: Router,
    stop: watch::Sender<bool>,
    shutdown: impl Future<Output = ()>,
    drain_timeout: Duration,
) -> std::io::Result<()> {
    let mut draining = stop.subscribe();
    let server = axum::serve(
        listener,
        routes.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = draining.changed().await;
    })
    .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => return result,
        () = shutdown => {}
    }
    stop.send_replace(true);
    if let Ok(result) = time::timeout(drain_timeout, server).await {
        result
    } else {
        eprintln!("Studio shutdown deadline reached with requests still in flight");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, routing::post};
    use tokio::{io::AsyncWriteExt, net::TcpStream, sync::Notify};

    use super::*;

    #[test]
    fn oidc_requires_tls_or_explicitly_protected_transport() {
        assert!(require_secure_upstream("https://atlas.example.org:50069", None).is_ok());
        for endpoint in [
            "http://atlas:50069",
            "atlas:50069",
            "http://127.0.0.1:50069",
        ] {
            assert!(require_secure_upstream(endpoint, None).is_err());
            assert!(require_secure_upstream(endpoint, Some("false")).is_err());
            assert!(require_secure_upstream(endpoint, Some("true")).is_ok());
        }
    }

    #[test]
    fn api_tokens_are_an_addition_to_native_sign_in() {
        assert!(require_login_for_api_tokens(true, false).is_err());
        for (api_tokens, login) in [(true, true), (false, true), (false, false)] {
            assert!(require_login_for_api_tokens(api_tokens, login).is_ok());
        }
    }

    #[tokio::test]
    async fn stalled_request_body_cannot_extend_shutdown() -> anyhow::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let (stop, mut draining) = watch::channel(false);
        let entered = Arc::new(Notify::new());
        let started = entered.clone();
        let routes = Router::new().route(
            "/",
            post(move |body: Body| async move {
                started.notify_one();
                let _ = axum::body::to_bytes(body, 100).await;
            }),
        );
        let timeout = Duration::from_millis(50);
        let server = tokio::spawn(serve(
            listener,
            routes,
            stop,
            async move {
                entered.notified().await;
            },
            timeout,
        ));
        let mut client = TcpStream::connect(address).await?;
        let before_request = time::Instant::now();
        client
            .write_all(b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 100\r\n\r\na")
            .await?;
        time::timeout(Duration::from_secs(2), draining.changed()).await??;
        assert!(*draining.borrow());
        time::timeout(Duration::from_secs(2), server).await???;
        assert!(before_request.elapsed() >= timeout);
        drop(client);
        Ok(())
    }
}
