//! Every integration test of this crate, built as one test binary.
//!
//! Each module below was once its own test target. Linking one binary per
//! file cost most of the build, so `autotests` is off for this crate and a
//! new file under `tests/` runs only once it is declared here.
//! `every_test_file_is_declared` fails when one is missing.

mod agent_metadata;
mod agent_metadata_acceptance;
mod agent_metadata_nested_schema;
mod architectural_relationships;
mod authored_date;
mod business_data;
mod channel_links;
mod communication_intent;
mod data_product;
mod decision_document;
mod decision_document_reference_provenance;
mod decision_record_profile;
mod design_topology_identity;
mod document_catalog_context;
mod glossary;
mod message_claims;
mod partial_restore_identity;
mod resource_association_source;
mod resource_associations;
mod resource_connections;
mod responsibility;
mod source_bundle;
mod source_bundle_vectors;
mod source_integration;
mod specification;
mod storage_claims;
mod system_group;
mod term_domain;
mod term_properties;
mod timestamp;
mod ui_hostings;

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
