#![allow(clippy::unwrap_used, clippy::expect_used)]

use trogon_atlas_proto as pb;
use trogon_atlas_store::{NatsStore, Store, StoreError, WriteContext};
use trogon_atlas_testsupport::TestNats;

const KIND: pb::EntityKind = pb::EntityKind::Event;

fn event(slug: &str, doc: &str) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(slug)),
            title: "Fixture".into(),
            doc: doc.into(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn id(slug: &str) -> pb::Id {
    pb::Id {
        namespace: "payload".into(),
        slug: slug.into(),
        version: 1,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_default_nats_stores_ordinary_entities_and_refuses_an_oversized_one_intact() {
    let nats =
        TestNats::dedicated_with_default_payload("TROGON_ATLAS_TEST_NATS_DEFAULT_PAYLOAD_URL")
            .await;
    let store = NatsStore::connect_with(nats.store_config()).await.unwrap();
    let before = store
        .create(KIND, &event("owner", "small"), WriteContext::baseline())
        .await
        .unwrap();

    let oversized = event("owner", &"x".repeat(1024 * 1024));
    let error = store
        .put(KIND, &oversized, true, WriteContext::baseline())
        .await
        .unwrap_err();
    // Operators alert on this text, so it has to survive into the logged error.
    assert!(
        matches!(&error, StoreError::Backend(message) if message.contains("Payload size limit of")),
        "{error}"
    );

    let after = store.get(KIND, &id("owner"), None).await.unwrap();
    assert_eq!(after.etag, before.etag);
    assert_eq!(after.entity, before.entity);
    store
        .create(KIND, &event("next", "small"), WriteContext::baseline())
        .await
        .unwrap();
}
