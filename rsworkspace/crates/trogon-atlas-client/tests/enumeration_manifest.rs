#![allow(clippy::unwrap_used)]

use serde_json::json;
use trogon_atlas_client::{manifest, manifest_schema};
use trogon_atlas_core::refs::outbound_refs;
use trogon_atlas_proto as pb;

#[test]
fn enumeration_manifest_preserves_values_and_validates_against_committed_schema() {
    let raw = json!({
        "apiVersion": "schema.atlas.trogonstack.com/v1alpha1",
        "kind": "Enumeration",
        "metadata": {"namespace": "shop", "name": "order-status"},
        "spec": {
            "title": "Order status",
            "doc": "Lifecycle of an order.",
            "values": ["open", "closed"]
        }
    });
    let loaded = manifest::parse_str(&raw.to_string(), "enumeration.yaml").unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].kind, pb::EntityKind::Enumeration);
    let pb::entity::Kind::Enumeration(enumeration) = loaded[0].entity.kind.as_ref().unwrap() else {
        panic!("expected enumeration");
    };
    assert_eq!(enumeration.values, ["open", "closed"]);

    let generated = manifest_schema::generate().unwrap();
    jsonschema::validator_for(&generated)
        .unwrap()
        .validate(&raw)
        .unwrap();
    let committed = serde_json::from_str(include_str!("../manifest.schema.json")).unwrap();
    jsonschema::validator_for(&committed)
        .unwrap()
        .validate(&raw)
        .unwrap();
}

#[test]
fn enum_ref_manifest_is_an_outbound_enumeration_edge() {
    let raw = json!({
        "apiVersion": "schema.atlas.trogonstack.com/v1alpha1",
        "kind": "Schema",
        "metadata": {"namespace": "shop", "name": "order"},
        "spec": {"fields": [{
            "name": "status",
            "type": {"enumeration": {"ref": "shop/order-status@1"}}
        }]}
    });
    let loaded = manifest::parse_str(&raw.to_string(), "schema-enum-ref.yaml").unwrap();
    let refs = outbound_refs(&loaded[0].entity).unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].to_kind, Some(pb::EntityKind::Enumeration));
    assert_eq!(
        refs[0].to_id,
        pb::Id {
            namespace: "shop".into(),
            slug: "order-status".into(),
            version: 1,
        }
    );
    assert_eq!(refs[0].from_field, "fields[0].enumeration.ref");

    let generated = manifest_schema::generate().unwrap();
    jsonschema::validator_for(&generated)
        .unwrap()
        .validate(&raw)
        .unwrap();
}

#[test]
fn inline_enum_manifest_keeps_values() {
    let raw = json!({
        "apiVersion": "schema.atlas.trogonstack.com/v1alpha1",
        "kind": "Schema",
        "metadata": {"namespace": "shop", "name": "order"},
        "spec": {
            "title": "Order",
            "fields": [{
                "name": "channel",
                "type": {"enumeration": {"values": ["web", "store"]}}
            }]
        }
    });
    let loaded = manifest::parse_str(&raw.to_string(), "schema-inline-enum.yaml").unwrap();
    let pb::entity::Kind::Schema(schema) = loaded[0].entity.kind.as_ref().unwrap() else {
        panic!("expected schema");
    };
    let enum_type = match schema.fields[0]
        .r#type
        .as_ref()
        .and_then(|t| t.kind.as_ref())
    {
        Some(pb::field_type::Kind::Enumeration(enum_type)) => enum_type,
        other => panic!("expected inline enum, got {other:?}"),
    };
    assert_eq!(enum_type.values, ["web", "store"]);
    assert!(enum_type.r#ref.is_none());
    assert!(outbound_refs(&loaded[0].entity)
        .unwrap()
        .iter()
        .all(|reference| reference.to_kind != Some(pb::EntityKind::Enumeration)));

    let generated = manifest_schema::generate().unwrap();
    jsonschema::validator_for(&generated)
        .unwrap()
        .validate(&raw)
        .unwrap();
}
