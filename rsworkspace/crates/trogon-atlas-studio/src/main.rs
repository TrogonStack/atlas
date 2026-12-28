mod api;
mod board;
mod bridge;
mod login;
mod web;

use std::{
    env,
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
use bridge::Bridge;
use login::Login;
use tokio::{signal, sync::watch, time};

struct Studio {
    bridge: Bridge,
    login: Option<Login>,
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

impl Studio {
    async fn new(stop: watch::Receiver<bool>) -> anyhow::Result<App> {
        let login = Login::from_env().await?;
        let probe = setting("TROGON_ATLAS_AUTH_TOKEN");
        let passthrough =
            login.is_some() || setting("TROGON_ATLAS_AUTH_PASSTHROUGH").as_deref() == Some("true");
        let sse = passthrough || probe.is_some() || setting("NATS_WS_AUTH_TOKEN").is_some();
        let endpoint =
            setting("TROGON_ATLAS_GRPC").unwrap_or_else(|| "http://127.0.0.1:50069".into());
        let ms = number("GRPC_TIMEOUT_MS", 15000);
        let timeout = Duration::from_millis(if ms == 0 { 15000 } else { ms as u64 });
        Ok(Arc::new(Self {
            bridge: Bridge::new(&endpoint, timeout)?,
            login,
            probe,
            passthrough,
            sse,
            max_pages: number("MAX_PAGES", 50).max(1),
            ready: AtomicBool::new(false),
            stop,
            policy: web::Policy::new(),
        }))
    }
    async fn monitor(self: Arc<Self>) {
        let mut timer = time::interval(Duration::from_secs(10));
        loop {
            timer.tick().await;
            let check = self.bridge.call(
                "getServerInfo",
                serde_json::json!({}),
                self.probe.as_deref(),
                None,
            );
            let ready = match time::timeout(Duration::from_secs(2), check).await {
                Ok(Ok(_)) => true,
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
    let _ = rustls::crypto::ring::default_provider().install_default();
    let host = setting("HOST").unwrap_or_else(|| "127.0.0.1".into());
    let port = setting("PORT")
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(8787);
    let (tx, stop) = watch::channel(false);
    let app = Studio::new(stop).await?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    if !listener.local_addr()?.ip().is_loopback() && !app.passthrough && app.probe.is_none() {
        eprintln!("Warning: Studio reads are unauthenticated on a non-loopback address");
    }
    eprintln!("Studio listening on {}", listener.local_addr()?);
    tokio::spawn(app.clone().monitor());
    axum::serve(
        listener,
        router(app).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        #[cfg(unix)]
        if let Ok(mut term) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            tokio::select! {_=term.recv()=>{},_=signal::ctrl_c()=>{}}
            tx.send_replace(true);
            return;
        }
        let _ = signal::ctrl_c().await;
        tx.send_replace(true);
    })
    .await?;
    Ok(())
}
