//! Every integration test of this crate, built as one test binary.
//!
//! Each module below was once its own test target. Linking one binary per
//! file cost most of the build, so `autotests` is off for this crate and a
//! new file under `tests/` runs only once it is declared here.
//! `every_test_file_is_declared` fails when one is missing.

mod agent_metadata_manifest;
mod apply_integration;
mod architectural_relationship_manifest;
mod association_manifest;
mod channel_messages_transport;
mod communication_manifest;
mod composite_access_manifest;
mod data_product_manifest;
mod decision_document_manifest;
mod decision_document_transport;
mod decision_log_transport;
mod design_topology_transport;
mod document_inspection;
mod enumeration_manifest;
mod export_integration;
mod glossary_transport;
mod human_interaction_transport;
mod message_claim_manifest;
mod openslo_conversion;
mod openslo_integration;
mod prune_integration;
mod resource_association_manifest;
mod responsibility_manifest;
mod responsibility_transport;
mod responsibility_views;
mod schema_ref_manifest;
mod source_backend_roundtrip;
mod source_input;
mod source_transport;
mod system_group_manifest;
mod term_domain_transport;
mod ui_hosting_manifest;
mod walk_scenarios;

#[test]
#[allow(clippy::expect_used)]
fn every_test_file_is_declared() {
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let declared = include_str!("integration.rs");
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&tests).expect("tests directory is readable") {
        let path = entry.expect("tests directory entry is readable").path();
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        let module = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("test file names are UTF-8");
        if module != "integration" && !declared.contains(&format!("\nmod {module};\n")) {
            missing.push(module.to_owned());
        }
    }
    assert!(
        missing.is_empty(),
        "declare these test modules in tests/integration.rs: {missing:?}"
    );
}
