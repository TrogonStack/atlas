#![allow(clippy::unwrap_used, clippy::expect_used)]

use prost::Message as _;
use trogon_atlas_proto as pb;
use trogon_atlas_store::{
    store::MutationOp, ChangesetRef, NatsStore, Store, StoreError, WriteContext,
};
use trogon_atlas_testsupport::TestNats;

const KIND: pb::EntityKind = pb::EntityKind::Event;
/// Half of what remains of a 1 MiB payload after the record envelope.
const LIMIT: usize = (1024 * 1024 - 64 * 1024) / 2;

fn event(slug: &str, title: &str, doc: usize) -> pb::Entity {
    pb::Entity {
        kind: Some(pb::entity::Kind::Event(pb::Event {
            id: Some(id(slug)),
            title: title.into(),
            doc: "x".repeat(doc),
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

fn changeset(id: &str) -> ChangesetRef<'_> {
    ChangesetRef {
        id,
        author: "fixture",
        rpc: "BatchMutate",
        operation_id: None,
        approval: None,
    }
}

fn put(entity: pb::Entity) -> MutationOp {
    MutationOp::Put {
        kind: KIND,
        entity,
        if_match: None,
        force: false,
    }
}

/// An event whose stored form, system stamp included, is exactly [`LIMIT`].
async fn create_largest(store: &NatsStore, slug: &str) -> usize {
    let probe = store
        .create(
            KIND,
            &event("probe", "Before", 400_000),
            WriteContext::baseline(),
        )
        .await
        .unwrap();
    let doc = 400_000 + LIMIT - probe.entity.encoded_len() - (slug.len() - "probe".len());
    let stored = store
        .create(KIND, &event(slug, "Before", doc), WriteContext::baseline())
        .await
        .unwrap();
    assert_eq!(stored.entity.encoded_len(), LIMIT);
    doc
}

#[tokio::test(flavor = "multi_thread")]
async fn a_default_nats_records_every_edit_of_the_largest_entity_it_accepts() {
    let nats =
        TestNats::dedicated_with_default_payload("TROGON_ATLAS_TEST_NATS_DEFAULT_PAYLOAD_URL")
            .await;
    let store = NatsStore::connect_with(nats.store_config()).await.unwrap();
    let doc = create_largest(&store, "owner").await;

    let batch = uuid::Uuid::now_v7().to_string();
    store
        .batch_apply(
            &[put(event("owner", "Second", doc))],
            WriteContext::baseline().attributed(changeset(&batch)),
        )
        .await
        .unwrap();
    let revision = store
        .get_entity_revision(KIND, &id("owner"), &batch, None)
        .await
        .unwrap();
    assert!(revision.before.is_some() && revision.after.is_some());

    store.create_branch("draft", "").await.unwrap();
    let draft = uuid::Uuid::now_v7().to_string();
    store
        .batch_apply(
            &[put(event("owner", "Third!", doc))],
            WriteContext::branch("draft").attributed(changeset(&draft)),
        )
        .await
        .unwrap();
    store
        .get_entity_revision(KIND, &id("owner"), &draft, Some("draft"))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_default_nats_refuses_an_oversized_entity_before_writing_anything() {
    let nats =
        TestNats::dedicated_with_default_payload("TROGON_ATLAS_TEST_NATS_DEFAULT_PAYLOAD_URL")
            .await;
    let store = NatsStore::connect_with(nats.store_config()).await.unwrap();
    let doc = create_largest(&store, "owner").await;
    let before = store.get(KIND, &id("owner"), None).await.unwrap();

    let refused = |error: &StoreError| matches!(error, StoreError::InvalidArgument(m) if m.contains("max_payload"));
    let error = store
        .put(
            KIND,
            &event("owner", "Before", doc + 1),
            true,
            WriteContext::baseline(),
        )
        .await
        .unwrap_err();
    assert!(refused(&error), "{error}");

    let batch = uuid::Uuid::now_v7().to_string();
    let error = store
        .batch_apply(
            &[
                put(event("other", "Fits", 10)),
                put(event("owner", "Before", doc + 1)),
            ],
            WriteContext::baseline().attributed(changeset(&batch)),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&error, StoreError::BatchFailed { index: 1, source } if refused(source)),
        "{error}"
    );

    let after = store.get(KIND, &id("owner"), None).await.unwrap();
    assert_eq!(after.etag, before.etag);
    assert_eq!(after.entity, before.entity);
    assert!(matches!(
        store.get(KIND, &id("other"), None).await,
        Err(StoreError::NotFound)
    ));
    // Unavailable while any batch is waiting for recovery.
    store.read_marker().await.unwrap();
}
