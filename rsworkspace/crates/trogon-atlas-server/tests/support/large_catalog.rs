#![allow(clippy::unwrap_used)]

use std::time::Duration;

use trogon_atlas_store::NatsStore;

pub async fn store() -> NatsStore {
    // Building thousands of associations or scanning a full catalog under
    // coverage can delay renewal beyond the default 15-second writer lease.
    let mut config = trogon_atlas_testsupport::shared().await.store_config();
    config.lease_duration = Duration::from_secs(120);
    NatsStore::connect_with(config).await.unwrap()
}
