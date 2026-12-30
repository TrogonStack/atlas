//! Test helpers that spin up ephemeral backends using testcontainers: a
//! NATS `JetStream` instance vending ready-to-use [`NatsStore`] instances
//! with isolated bucket/stream names, and a SpiceDB instance for tests
//! that exercise the authorization path against the real thing.

pub mod discovery;
mod protection_registry;

use std::{
    process::Command,
    sync::{Mutex, Once},
};

pub use protection_registry::ProtectionRegistry;
use testcontainers::{
    core::{IntoContainerPort, WaitFor},
    ContainerAsync, GenericImage, ImageExt,
};
use testcontainers_modules::nats::Nats;
use tokio::sync::OnceCell;
use trogon_atlas_store::{NatsStore, NatsStoreConfig, StoreMetrics};

static SHARED: OnceCell<TestNats> = OnceCell::const_new();
static SHARED_SPICEDB: OnceCell<TestSpiceDb> = OnceCell::const_new();

// Containers held in the `shared()` statics never drop, and testcontainers has
// no reaper, so remove every started container when the test process exits.
static EXIT_CLEANUP_IDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static EXIT_CLEANUP_REGISTERED: Once = Once::new();

fn register_for_exit_cleanup(id: &str) {
    EXIT_CLEANUP_REGISTERED.call_once(|| unsafe {
        libc::atexit(cleanup_containers_at_exit);
    });
    if let Ok(mut ids) = EXIT_CLEANUP_IDS.lock() {
        ids.push(id.to_string());
    }
}

extern "C" fn cleanup_containers_at_exit() {
    let ids = EXIT_CLEANUP_IDS
        .lock()
        .map(|mut ids| std::mem::take(&mut *ids))
        .unwrap_or_default();
    for id in ids {
        let _ = Command::new("docker").args(["rm", "-f", &id]).output();
    }
}

/// An explicitly configured test service. Empty CI overrides mean local Docker.
pub fn external_url(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|url| !url.is_empty())
}

enum NatsBackend {
    Container(Box<ContainerAsync<Nats>>),
    Shared,
    Dedicated,
}

/// A local container or an externally provisioned NATS server.
///
/// The container lives as long as this value. In tests that call
/// [`shared`], the container lives for the duration of the process.
pub struct TestNats {
    pub url: String,
    backend: NatsBackend,
}

impl TestNats {
    /// Start a fresh NATS container with `JetStream` enabled.
    ///
    /// Returns an error when Docker is unavailable or the container fails to
    /// bind. Callers that want a panicking convenience shim should use
    /// [`TestNats::start`].
    pub async fn try_start() -> Result<Self, String> {
        Self::try_start_with(&["-c", "/etc/atlas-test-nats.conf"]).await
    }

    async fn try_start_with(args: &[&str]) -> Result<Self, String> {
        use testcontainers::runners::AsyncRunner;
        let container = Nats::default()
            .with_copy_to(
                "/etc/atlas-test-nats.conf",
                include_bytes!("../nats-server.conf").to_vec(),
            )
            .with_cmd(args.iter().copied())
            .start()
            .await
            .map_err(|e| {
                format!("testcontainers: NATS container failed to start (is Docker running?): {e}")
            })?;
        register_for_exit_cleanup(container.id());
        let port = container
            .get_host_port_ipv4(4222)
            .await
            .map_err(|e| format!("testcontainers: could not get NATS port: {e}"))?;
        let url = format!("nats://127.0.0.1:{port}");
        Ok(Self {
            url,
            backend: NatsBackend::Container(Box::new(container)),
        })
    }

    /// Start a fresh NATS container, panicking with a human-readable message
    /// when Docker is unavailable. Callers that need a `Result` instead of a
    /// panic should use [`TestNats::try_start`].
    pub async fn start() -> Self {
        Self::try_start().await.unwrap_or_else(|e| panic!("{e}"))
    }

    /// A separate server for a test that needs default names or owns its lifecycle.
    pub async fn dedicated(variable: &str) -> Self {
        match external_url(variable) {
            Some(url) => Self {
                url,
                backend: NatsBackend::Dedicated,
            },
            None => Self::start().await,
        }
    }

    /// A separate server with the stock NATS configuration, whose
    /// `max_payload` is 1 MiB.
    pub async fn dedicated_with_default_payload(variable: &str) -> Self {
        match external_url(variable) {
            Some(url) => Self {
                url,
                backend: NatsBackend::Dedicated,
            },
            None => Self::try_start_with(&["-js"])
                .await
                .unwrap_or_else(|e| panic!("{e}")),
        }
    }

    /// Build a [`NatsStore`] backed by this container with a unique
    /// bucket and stream name, so concurrent tests sharing one container
    /// are fully isolated from each other.
    ///
    /// Returns an error if the store fails to connect or configure.
    pub async fn try_store(&self) -> Result<NatsStore, String> {
        NatsStore::connect_with(self.store_config())
            .await
            .map_err(|e| format!("NatsStore::connect_with failed in test: {e}"))
    }

    /// The configuration [`TestNats::try_store`] connects with: bucket and
    /// stream names unique to this call.
    #[must_use]
    pub fn store_config(&self) -> NatsStoreConfig {
        let suffix = unique_suffix();
        let mut config = NatsStoreConfig::new(&self.url, StoreMetrics::default());
        config.bucket = format!("test-{suffix}");
        config.branches_bucket = format!("test-branches-{suffix}");
        config.changesets_bucket = format!("test-changesets-{suffix}");
        config.revisions_bucket = format!("test-revisions-{suffix}");
        config.batches_bucket = format!("test-batches-{suffix}");
        config.namespaces_bucket = format!("test-namespaces-{suffix}");
        if matches!(self.backend, NatsBackend::Shared) {
            config.operations_bucket = format!("test-operations-{suffix}");
        }
        config.lease_bucket = format!("test-writer-lease-{suffix}");
        config.stream = format!("TEST_{}", suffix.replace('-', "_").to_uppercase());
        config.subject_root = format!("test.{suffix}");
        config.changes_max_msgs = Some(10_000);
        config.changes_max_age = None;
        config
    }

    /// An isolated store plus direct access to its protection registry, for
    /// tests that need rows the server cannot read or keys it cannot
    /// enumerate.
    pub async fn store_with_protection_registry(&self) -> (NatsStore, ProtectionRegistry) {
        let config = self.store_config();
        let bucket = format!("{}-protections", config.namespaces_bucket);
        let store = Box::pin(NatsStore::connect_with(config))
            .await
            .unwrap_or_else(|e| panic!("NatsStore::connect_with failed in test: {e}"));
        let registry = ProtectionRegistry::open(&self.url, &bucket).await;
        (store, registry)
    }

    /// Build a [`NatsStore`], panicking with a clear message on failure.
    /// Callers that need a `Result` instead of a panic should use
    /// [`TestNats::try_store`].
    pub async fn store(&self) -> NatsStore {
        self.try_store().await.unwrap_or_else(|e| panic!("{e}"))
    }

    /// Stop a private container or signal the dedicated outage fixture.
    pub async fn stop(&self) -> Result<(), String> {
        match &self.backend {
            NatsBackend::Container(container) => container
                .stop_with_timeout(Some(0))
                .await
                .map_err(|e| format!("testcontainers: failed to stop NATS container: {e}")),
            NatsBackend::Shared => Err("cannot stop an external shared server".into()),
            NatsBackend::Dedicated => {
                let host = self
                    .url
                    .strip_prefix("nats://")
                    .and_then(|addr| addr.strip_suffix(":4222"))
                    .ok_or("expected a dedicated NATS service on port 4222")?;
                let control = tokio::net::TcpStream::connect((host, 4223))
                    .await
                    .map_err(|e| format!("NATS shutdown signal failed: {e}"))?;
                drop(control);
                for _ in 0..100 {
                    if tokio::net::TcpStream::connect((host, 4222)).await.is_err() {
                        return Ok(());
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                Err("dedicated NATS server did not stop".into())
            }
        }
    }
}

/// Return a process-wide shared [`TestNats`] container, starting it on
/// first call. Subsequent calls return the same instance without additional
/// container overhead.
///
/// Use this when you want a single container shared across many test
/// functions in a binary. Each call to [`TestNats::store`] still produces
/// an isolated bucket/stream, so tests do not interfere.
pub async fn shared() -> &'static TestNats {
    SHARED
        .get_or_init(|| async {
            match external_url("TROGON_ATLAS_TEST_NATS_URL") {
                Some(url) => TestNats {
                    url,
                    backend: NatsBackend::Shared,
                },
                None => TestNats::start().await,
            }
        })
        .await
}

/// Preshared key the test SpiceDB is started with. Not a secret: the
/// container is unreachable from outside the test run and dies with it.
pub const SPICEDB_PRESHARED_KEY: &str = "trogon-atlas-test-key";

/// An ephemeral SpiceDB server started by testcontainers, backed by the
/// in-memory datastore so each container starts with no schema and no
/// relationships.
pub struct TestSpiceDb {
    pub endpoint: String,
    _container: Option<ContainerAsync<GenericImage>>,
}

impl TestSpiceDb {
    /// Start a fresh SpiceDB container.
    ///
    /// The version is pinned rather than tracking `latest`, because the
    /// schema language and the permission semantics are the contract under
    /// test, so a silent upgrade turning a test red would be
    /// indistinguishable from a regression.
    ///
    /// Returns an error when Docker is unavailable or the container fails to
    /// become ready.
    pub async fn try_start() -> Result<Self, String> {
        use testcontainers::runners::AsyncRunner;
        let container = GenericImage::new("authzed/spicedb", "v1.53.0")
            .with_exposed_port(50051.tcp())
            .with_wait_for(WaitFor::message_on_stderr("grpc server started serving"))
            .with_cmd([
                "serve",
                "--grpc-preshared-key",
                SPICEDB_PRESHARED_KEY,
                "--skip-release-check",
            ])
            .start()
            .await
            .map_err(|e| {
                format!(
                    "testcontainers: SpiceDB container failed to start (is Docker running?): {e}"
                )
            })?;
        register_for_exit_cleanup(container.id());
        let port = container
            .get_host_port_ipv4(50051)
            .await
            .map_err(|e| format!("testcontainers: could not get SpiceDB port: {e}"))?;
        Ok(Self {
            endpoint: format!("http://127.0.0.1:{port}"),
            _container: Some(container),
        })
    }

    /// Start a fresh SpiceDB container, panicking with a human-readable
    /// message when Docker is unavailable.
    pub async fn start() -> Self {
        Self::try_start().await.unwrap_or_else(|e| panic!("{e}"))
    }
}

/// Return a process-wide shared [`TestSpiceDb`] container, starting it on
/// first call.
///
/// Unlike NATS there is no per-test namespace to isolate with, so tests
/// sharing this container must use object ids unique to themselves;
/// [`unique_suffix_for_test`] is there for that.
pub async fn shared_spicedb() -> &'static TestSpiceDb {
    SHARED_SPICEDB
        .get_or_init(|| async {
            match external_url("TROGON_ATLAS_TEST_SPICEDB_URL") {
                Some(endpoint) => TestSpiceDb {
                    endpoint,
                    _container: None,
                },
                None => TestSpiceDb::start().await,
            }
        })
        .await
}

fn unique_suffix() -> String {
    unique_suffix_for_test()
}

/// Return a name suffix unique across independent nextest processes, which
/// can share any externally configured service.
pub fn unique_suffix_for_test() -> String {
    uuid::Uuid::now_v7().simple().to_string()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::{io::BufRead, net::TcpStream, time::Duration};

    #[tokio::test]
    async fn external_stores_have_disjoint_names_and_cannot_stop_the_server() {
        let nats = super::TestNats {
            url: "nats://fixture:4222".into(),
            backend: super::NatsBackend::Shared,
        };
        let first = nats.store_config();
        let second = nats.store_config();
        assert_ne!(first.operations_bucket, second.operations_bucket);
        assert_ne!(first.stream, second.stream);
        assert_ne!(first.subject_root, second.subject_root);
        assert!(nats.stop().await.is_err());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn spawned_nats_advertises_configured_payload_capacity() {
        let server = super::shared().await;
        let stream = TcpStream::connect(server.url.strip_prefix("nats://").unwrap()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut greeting = String::new();
        std::io::BufReader::new(stream)
            .read_line(&mut greeting)
            .unwrap();
        assert!(greeting.starts_with("INFO "));
        let field = greeting.split_once("\"max_payload\"").unwrap().1;
        let value = field.trim_start().strip_prefix(':').unwrap().trim_start();
        let advertised = value
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<usize>()
            .unwrap();
        assert_eq!(advertised, 8 * 1024 * 1024);
    }
}
