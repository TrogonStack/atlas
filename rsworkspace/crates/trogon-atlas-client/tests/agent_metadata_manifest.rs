#![allow(clippy::unwrap_used)]

use serde_json::json;
use trogon_atlas_client::{export, manifest, manifest_schema};
use trogon_atlas_core::transcode::TranscodePool;

fn fixture() -> serde_json::Value {
    let target = json!({"kind":"ENTITY_KIND_COMPONENT","id":{"namespace":"catalog","slug":"target","version":"18446744073709551615"}});
    let raw = json!({"apiVersion":"architecture.atlas.trogonstack.com/v1alpha1","kind":"Component","metadata":{"namespace":"catalog","name":"agent","version":"9007199254740993"},"spec":{"title":"Agent","metadata":[
        {"@type":"type.googleapis.com/trogonatlas.architecture.v1alpha1.AgentAnnotation","model":{"version":{"value":"opaque preview"}},"tools":[{"name":{"value":"lookup"},"type":{"value":"manual"},"description":{"value":"Inert description"},"icon":{"value":"unknown:token"},"url":{"value":"https://example.test/tool"}},{"name":{"value":"lookup"},"type":{"value":"other"}}]},
        {"@type":"type.googleapis.com/trogonatlas.annotation.v1alpha1.LifecycleAnnotation","status":"draft","draft":{"message":{"value":"Review required"}}},
        {"@type":"type.googleapis.com/trogonatlas.annotation.v1alpha1.BadgesAnnotation","badges":[{"content":{"value":"Preview"},"backgroundColor":{"value":"#aAbBcC"},"textColor":{"value":"#FFFFFF"}}]},
        {"@type":"type.googleapis.com/trogonatlas.annotation.v1alpha1.ResourceGroupsAnnotation","groups":[{"groupId":{"value":"10000000-0000-4000-8000-000000000001"},"displayLimit":{"value":1},"sidebar":false,"items":[{"connectionId":{"value":"10000000-0000-4000-8000-000000000002"},"target":target},{"connectionId":{"value":"10000000-0000-4000-8000-000000000003"},"target":target}]}]}
    ]}});
    raw
}

#[test]
fn expanded_native_metadata_preserves_presence_order_and_exact_occurrences() {
    let raw = fixture();
    assert!(
        jsonschema::validator_for(&manifest_schema::generate().unwrap())
            .unwrap()
            .is_valid(&raw)
    );
    let loaded = manifest::parse_str(&raw.to_string(), "agent.yaml").unwrap();
    let types = TranscodePool::builtin().unwrap();
    let output =
        export::render_board(std::slice::from_ref(&loaded[0].entity), &[], &types).unwrap();
    assert_eq!(output.skipped, []);
    assert_eq!(
        manifest::parse_str(&output.manifests, "export.yaml").unwrap()[0].entity,
        loaded[0].entity
    );
    assert!(output.manifests.contains("18446744073709551615"));
    assert!(output.manifests.contains("sidebar: false"));
}

#[test]
fn inspector_retains_expanded_metadata_and_refuses_missing_type_context() {
    let raw = fixture();
    let entity = &manifest::parse_str(&raw.to_string(), "agent.yaml").unwrap()[0].entity;
    let types = TranscodePool::builtin().unwrap();
    let description = trogon_atlas_client::view::describe(entity, &types, &[], &[]).unwrap();
    assert_eq!(
        description.metadata,
        raw["spec"]["metadata"].as_array().unwrap().clone()
    );
    assert!(trogon_atlas_client::view::render_description(&description).contains("opaque preview"));
    let mut unknown = raw;
    unknown["spec"]["metadata"]
        .as_array_mut()
        .unwrap()
        .push(json!(        {"@type":"type.googleapis.com/catalog.notes.Note","text":"retained"}));
    assert!(manifest::parse_str(&unknown.to_string(), "unknown.yaml").is_err());
    let mut retired = fixture();
    retired["spec"]["metadata"].as_array_mut().unwrap()[0]["@type"] =
        json!("type.googleapis.com/trogonatlas.eventmodel.v1alpha1.AgentAnnotation");
    assert!(manifest::parse_str(&retired.to_string(), "retired.yaml").is_err());
}

#[test]
fn inspector_rejects_corrupt_known_any_and_unavailable_tenant_any() {
    let original = manifest::parse_str(&fixture().to_string(), "agent.yaml")
        .unwrap()
        .remove(0)
        .entity;
    for (type_url, value) in [
        (
            "type.googleapis.com/trogonatlas.architecture.v1alpha1.AgentAnnotation",
            vec![255],
        ),
        ("type.googleapis.com/catalog.notes.Note", vec![]),
    ] {
        let mut entity = original.clone();
        let trogon_atlas_proto::entity::Kind::Component(body) = entity.kind.as_mut().unwrap()
        else {
            panic!("expected component")
        };
        body.metadata = vec![prost_types::Any {
            type_url: type_url.into(),
            value,
        }];
        assert!(trogon_atlas_client::view::describe(
            &entity,
            &TranscodePool::builtin().unwrap(),
            &[],
            &[]
        )
        .is_err());
    }
}

fn record_decision(template: &str) -> serde_json::Value {
    let document =
        json!({"id":{"namespace":"catalog","slug":"platform-0007","version":"9007199254740993"}});
    json!({"apiVersion":"decision.atlas.trogonstack.com/v1alpha1","kind":"Decision","metadata":{"namespace":"catalog","name":"platform-0007","version":1},"spec":{
        "title":{"value":"Adopt the log"},
        "documents":[{"document":{"document":document.clone()}}],
        "metadata":[{"@type":"type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation","log":{"value":"platform"},"recordId":{"value":" 0007 "},"sourceStatus":{"value":"Accepted"},"template":template,"source":{"document":document,"digest":{"value":"a".repeat(64)}}}]
    }})
}

#[test]
fn record_profile_round_trips_through_manifest_and_export_and_keeps_bytes() {
    let raw = record_decision("RECORD_TEMPLATE_MADR");
    assert!(
        jsonschema::validator_for(&manifest_schema::generate().unwrap())
            .unwrap()
            .is_valid(&raw)
    );
    let loaded = manifest::parse_str(&raw.to_string(), "decision.yaml").unwrap();
    let types = TranscodePool::builtin().unwrap();
    let output =
        export::render_board(std::slice::from_ref(&loaded[0].entity), &[], &types).unwrap();
    assert_eq!(output.skipped, []);
    assert!(output
        .manifests
        .contains("trogonatlas.adr.v1alpha1.RecordAnnotation"));
    assert!(output.manifests.contains("9007199254740993"));
    assert_eq!(
        manifest::parse_str(&output.manifests, "export.yaml").unwrap()[0].entity,
        loaded[0].entity
    );
    let description =
        trogon_atlas_client::view::describe(&loaded[0].entity, &types, &[], &[]).unwrap();
    assert_eq!(
        description.metadata,
        raw["spec"]["metadata"].as_array().unwrap().clone()
    );
}

#[test]
fn record_profile_rejects_unknown_template_and_unknown_fields_in_manifests() {
    let mut raw = record_decision("RECORD_TEMPLATE_MADR");
    raw["spec"]["metadata"][0]["template"] = json!("RECORD_TEMPLATE_UNKNOWN_KIND");
    assert!(manifest::parse_str(&raw.to_string(), "bad-template.yaml").is_err());
    let mut raw = record_decision("RECORD_TEMPLATE_MADR");
    raw["spec"]["metadata"][0]["surprise"] = json!(true);
    assert!(manifest::parse_str(&raw.to_string(), "bad-field.yaml").is_err());
}

fn participant_decision() -> serde_json::Value {
    let mut raw = record_decision("RECORD_TEMPLATE_MADR");
    raw["spec"]["metadata"][0]["participants"] = json!([
        {"person":{"id":{"namespace":"people","slug":"ada","version":"9007199254740993"}},"role":"PARTICIPANT_ROLE_AUTHOR"},
        {"person":{"id":{"namespace":"people","slug":"grace","version":"1"}},"role":"PARTICIPANT_ROLE_REVIEWER","verdict":"REVIEW_VERDICT_APPROVED","verdictOn":{"value":"2026-03-04"}},
        {"team":{"id":{"namespace":"people","slug":"platform","version":"1"}},"role":"PARTICIPANT_ROLE_INFORMED"}
    ]);
    raw
}

#[test]
fn participants_round_trip_through_manifest_export_and_description() {
    let raw = participant_decision();
    assert!(
        jsonschema::validator_for(&manifest_schema::generate().unwrap())
            .unwrap()
            .is_valid(&raw)
    );
    let loaded = manifest::parse_str(&raw.to_string(), "decision.yaml").unwrap();
    let types = TranscodePool::builtin().unwrap();
    let output =
        export::render_board(std::slice::from_ref(&loaded[0].entity), &[], &types).unwrap();
    assert_eq!(output.skipped, []);
    assert!(output.manifests.contains("REVIEW_VERDICT_APPROVED"));
    assert!(output.manifests.contains("9007199254740993"));
    assert_eq!(
        manifest::parse_str(&output.manifests, "export.yaml").unwrap()[0].entity,
        loaded[0].entity
    );
    let description =
        trogon_atlas_client::view::describe(&loaded[0].entity, &types, &[], &[]).unwrap();
    assert_eq!(
        description.metadata,
        raw["spec"]["metadata"].as_array().unwrap().clone()
    );
}

#[test]
fn participants_reject_unknown_roles_verdicts_and_fields_in_manifests() {
    for (field, value) in [
        ("role", json!("PARTICIPANT_ROLE_DECIDER")),
        ("verdict", json!("REVIEW_VERDICT_MAYBE")),
        ("surprise", json!(true)),
    ] {
        let mut raw = participant_decision();
        raw["spec"]["metadata"][0]["participants"][1][field] = value;
        assert!(
            manifest::parse_str(&raw.to_string(), "bad-participant.yaml").is_err(),
            "{field}"
        );
    }
}
