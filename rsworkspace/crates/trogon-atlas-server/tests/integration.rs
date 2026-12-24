//! Every integration test of this crate, built as one test binary.
//!
//! Each module below was once its own test target. Linking one binary per
//! file cost most of the build, so `autotests` is off for this crate and a
//! new file under `tests/` runs only once it is declared here.
//! `every_test_file_is_declared` fails when one is missing.

mod support;

mod account_deletion_fixture;
mod agent_metadata_acceptance_backend;
mod agent_metadata_backend;
mod architecture_fixture;
mod architecture_resources;
mod architecture_validation_context;
mod artifact_download_budget;
mod artifact_namespace_authority;
mod artifact_retained_content;
mod artifact_retries;
mod artifact_staging_recovery;
mod artifact_storage_safety;
mod artifact_workflow;
mod artifact_writer_fence;
mod attested_export;
mod auth_stack;
mod authorization_freshness;
mod backing_report;
mod batch_recovery_gating;
mod batch_referenced_delete;
mod branch_ancestry;
mod branch_name_property;
mod branch_namespace_tenure;
mod branching;
mod business_data;
mod catalog_context_boundaries_backend;
mod catalog_context_composed;
mod catalog_context_fault_backend;
mod catalog_docs;
mod change_assessment;
mod changesets;
mod channel_storage_backend;
mod channel_storage_browser_fixture;
mod channel_storage_capacity_backend;
mod communication_intent_acceptance;
mod communication_intent_backend;
mod connected_architecture_fixture;
mod connection_ids;
mod consequence_delta;
mod cross_tenant_reads;
mod data_product_backend;
mod data_product_fixture;
mod decision_approval;
mod decision_document_backend;
mod decision_document_fixture;
mod decision_document_replacement_diagnostics;
mod decision_log_backend;
mod decision_record_profile_backend;
mod decision_record_profile_hidden_backend;
mod design_topology_acceptance;
mod design_topology_backend;
mod design_topology_branch_backend;
mod design_topology_source_backend;
mod document_catalog_auth_lifecycle_backend;
mod document_catalog_context_backend;
mod document_catalog_incoming_paging_backend;
mod document_selection_diagnostics;
mod document_source_acceptance_backend;
mod domain_query_membership;
mod dry_run_side_effects;
mod entity_history;
mod entity_protection;
mod example_manifests_validate;
mod get_latest_version_cap;
mod git_import_history;
mod glossary_backend;
mod glossary_boundaries_backend;
mod glossary_lean_and_code_backend;
mod glossary_lifecycle_acceptance;
mod glossary_missing_evidence_budget;
mod graph_load_all;
mod handler_tests;
mod health_http;
mod human_interaction_backend;
mod human_interaction_browser_fixture;
mod impact_classification;
mod invariant_gates;
mod jev_handlers;
mod llm_handlers;
mod llm_http;
mod mcp_http;
mod merge_delete_preview;
mod message_claims_acceptance;
mod namespace_deletion_writer_boundary;
mod namespace_ownership;
mod namespace_release_race;
mod namespace_scope;
mod namespace_service_parity;
mod native_metadata_authz_backend;
mod native_metadata_digest_backend;
mod native_metadata_malformed_backend;
mod native_metadata_refs_backend;
mod noop_put;
mod oidc;
mod operation_receipts;
mod otlp_metrics;
mod phase1;
mod phase10_ecommerce_fixture;
mod phase11_reliability_entities;
mod phase8_git_mirror;
mod protect_baseline;
mod read_path_truncation;
mod reference_history;
mod reference_pagination;
mod resource_association_acceptance;
mod resource_association_backend;
mod resource_delete_scope;
mod resource_landing_lifecycle;
mod resource_retargeting;
mod responsibility_backend;
mod responsibility_diff;
mod responsibility_fixture;
mod scenario_validation;
mod schema_variant_source_backend;
mod scoped_validation;
mod secret_help_output;
mod snapshot_coverage;
mod snapshot_id;
mod source_integration_backend;
mod source_integration_fixture;
mod source_lifecycle_acceptance;
mod source_retention_sweep;
mod specification_fixture;
mod specification_resources;
mod spicedb_authorizer;
mod stale_preconditions;
mod strategic_write_validation;
mod stream_changes;
mod suppression_reasons;
mod system_group_acceptance;
mod system_group_backend;
mod system_group_composed;
mod system_group_gates;
mod system_relationship_acceptance;
mod system_relationship_backend;
mod term_domain_backend;
mod term_source_backend;
mod tls_http;
mod two_tenants;
mod type_library_entity;
mod ui_hosting_admission;
mod ui_hosting_backend;
mod ui_hosting_provenance;
mod ui_hosting_source_backend;
mod unbridged_removals;
mod unknown_annotation_types;
mod validation_coverage_states;
mod validation_property;
mod write_validation_coverage;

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
