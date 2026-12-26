//! Verify the access policy and RPC shapes across the Atlas service rename.

#![expect(
    clippy::expect_used,
    reason = "missing services or methods fail the contract"
)]

use prost_reflect::DescriptorPool;
use trogon_atlas_server::auth::{required_role, Role};

const ATLAS_SERVICE: &str = "trogonatlas.api.v1alpha1.AtlasService";
const DECISION_LOG_SERVICE: &str = "trogonatlas.api.adr.v1alpha1.DecisionLogService";
const RETIRED_SERVICE: &str = "trogonatlas.api.eventmodel.v1alpha1.EventModelService";

/// Required roles by method before the service rename.
const EXPECTED_ROLES: &[(&str, Role)] = &[
    ("GetArtifactStorageInfo", Role::Reader),
    ("GetArtifact", Role::Reader),
    ("GetArtifactDownload", Role::Reader),
    ("GetArtifactContent", Role::Reader),
    ("BeginArtifactUpload", Role::Writer),
    ("UploadArtifactContent", Role::Writer),
    ("CompleteArtifactUpload", Role::Writer),
    ("CreateSourceRegistration", Role::Admin),
    ("UpdateSourceRegistration", Role::Admin),
    ("GetSourceRegistration", Role::Reader),
    ("ListSourceRegistrations", Role::Reader),
    ("DeleteSourceRegistration", Role::Admin),
    ("AcceptSourceSnapshot", Role::Writer),
    ("GetSourceSnapshot", Role::Reader),
    ("ListSourceSnapshots", Role::Reader),
    ("CreateSourceMapping", Role::Writer),
    ("UpdateSourceMapping", Role::Writer),
    ("GetSourceMapping", Role::Reader),
    ("ListSourceMappings", Role::Reader),
    ("DeleteSourceMapping", Role::Writer),
    ("GetSourceOverlay", Role::Reader),
    ("PreviewSourceRun", Role::Writer),
    ("ApplySourceRun", Role::Writer),
    ("CancelSourceRun", Role::Writer),
    ("GetSourceRun", Role::Reader),
    ("ListSourceRuns", Role::Reader),
    ("RecoverSourceRun", Role::Writer),
    ("ListSourceRunResults", Role::Reader),
    ("ListSourceRunOperations", Role::Reader),
    ("GetServerInfo", Role::Reader),
    ("ListNamespaces", Role::Reader),
    ("WhoAmI", Role::Reader),
    ("CompileTypeLibrary", Role::Reader),
    ("ResolveType", Role::Reader),
    ("GetTypeLibraryDescriptorSet", Role::Reader),
    ("RegisterNamespace", Role::Writer),
    ("MoveNamespace", Role::Admin),
    ("DeleteNamespace", Role::Admin),
    ("GetSnapshotId", Role::Reader),
    ("ProtectEntity", Role::Admin),
    ("UnprotectEntity", Role::Admin),
    ("GetEntityProtection", Role::Reader),
    ("ListEntityProtections", Role::Reader),
    ("GetBackingReport", Role::Reader),
    ("GetEntity", Role::Reader),
    ("InspectDataProduct", Role::Reader),
    ("InspectHumanInteraction", Role::Reader),
    ("ListChannelMessages", Role::Reader),
    ("ListSubjectAssignments", Role::Reader),
    ("ListAssigneeResponsibilities", Role::Reader),
    ("ListTeamMembers", Role::Reader),
    ("ListPersonTeams", Role::Reader),
    ("GetTeamContacts", Role::Reader),
    ("ListDecisionAmendments", Role::Reader),
    ("ListSubjectDecisions", Role::Reader),
    ("ListSubjectDocuments", Role::Reader),
    ("GetDecisionDetail", Role::Reader),
    ("ListDecisionLogs", Role::Reader),
    ("ListDecisionRecords", Role::Reader),
    ("GetDecisionRecord", Role::Reader),
    ("ListDecisionRevisions", Role::Reader),
    ("GetDocumentDetail", Role::Reader),
    ("ListTermDomainDeclarations", Role::Reader),
    ("ListGlossaryPointers", Role::Reader),
    ("GetGlossaryDefinition", Role::Reader),
    ("CheckGlossaryCodeUsage", Role::Reader),
    ("ListGlossaryEntries", Role::Reader),
    ("GetGlossaryTerm", Role::Reader),
    ("InspectGlossarySources", Role::Reader),
    ("CompareGlossaries", Role::Reader),
    ("CheckGlossaryUsage", Role::Reader),
    ("InspectGlossaryRefresh", Role::Reader),
    ("ListIncomingDecisionDeclarations", Role::Reader),
    ("ListIncomingDocumentDeclarations", Role::Reader),
    ("GetDesignGraphDetail", Role::Reader),
    ("ListSubjectDesignGraphs", Role::Reader),
    ("TraverseDesignGraphTopology", Role::Reader),
    ("ListIncomingDesignGraphSubflows", Role::Reader),
    ("BatchGetEntities", Role::Reader),
    ("ListEntities", Role::Reader),
    ("SearchEntities", Role::Reader),
    ("ListVersions", Role::Reader),
    ("GetLatestVersion", Role::Reader),
    ("GetSupersessionChain", Role::Reader),
    ("GetIncomingReferences", Role::Reader),
    ("GetOutgoingReferences", Role::Reader),
    ("GetImpact", Role::Reader),
    ("ClassifyImpact", Role::Reader),
    ("GetSliceProjection", Role::Reader),
    ("GetStoryboardProjection", Role::Reader),
    ("GetEventModelProjection", Role::Reader),
    ("ExtractSubgraph", Role::Reader),
    ("ExportEventModelManifests", Role::Reader),
    ("ExportAttestedModel", Role::Reader),
    ("DiffEntities", Role::Reader),
    ("PutEntity", Role::Writer),
    ("ReviewGlossaryTerm", Role::Writer),
    ("DeleteEntity", Role::Writer),
    ("BatchMutate", Role::Writer),
    ("ListChanges", Role::Reader),
    ("StreamChanges", Role::Reader),
    ("ListChangesets", Role::Reader),
    ("GetChangeset", Role::Reader),
    ("GetEntityHistory", Role::Reader),
    ("GetReferenceHistory", Role::Reader),
    ("RevertChangeset", Role::Writer),
    ("ValidateEventModel", Role::Reader),
    ("ListValidationRules", Role::Reader),
    ("ValidateProject", Role::Reader),
    ("DeleteByQuery", Role::Admin),
    ("ListEntityKinds", Role::Reader),
    ("ExploreVocabularies", Role::Reader),
    ("ListEntitiesByDomain", Role::Reader),
    ("InferDataFlow", Role::Writer),
    ("CheckInformationCompleteness", Role::Writer),
    ("DetectLatentTypeCouplings", Role::Writer),
    ("RetargetReferences", Role::Writer),
    ("CreateBranch", Role::Writer),
    ("ListBranches", Role::Reader),
    ("DeleteBranch", Role::Writer),
    ("DiffBranch", Role::Reader),
    ("MergeBranch", Role::Writer),
    ("UpdateBranch", Role::Writer),
    ("ResolveBranchEntry", Role::Writer),
    ("GetOperation", Role::Writer),
];

fn pool() -> DescriptorPool {
    DescriptorPool::decode(trogon_atlas_proto::FILE_DESCRIPTOR_SET)
        .expect("FILE_DESCRIPTOR_SET must decode")
}

fn path(service: &str, method: &str) -> String {
    format!("/{service}/{method}")
}

fn assert_atlas_rpc_shape(method: &prost_reflect::MethodDescriptor) {
    let name = method.name();
    // Shared request and response types are part of the original API contract.
    let (request, response) = match name {
        "ListGlossaryPointers" => ("ListGlossaryEntries", name),
        "GetGlossaryDefinition" => ("GetGlossaryTerm", name),
        "CheckGlossaryCodeUsage" => ("CheckGlossaryUsage", "CheckGlossaryUsage"),
        "ReviewGlossaryTerm" => (name, "GetGlossaryTerm"),
        "GetIncomingReferences" | "GetOutgoingReferences" => ("GetReferences", "GetReferences"),
        _ => (name, name),
    };
    let output = if name == "StreamChanges" {
        "trogonatlas.catalog.v1alpha1.ChangeEvent".to_owned()
    } else {
        format!("trogonatlas.api.v1alpha1.{response}Response")
    };
    assert_eq!(
        method.input().full_name(),
        format!("trogonatlas.api.v1alpha1.{request}Request"),
        "{name}"
    );
    assert_eq!(method.output().full_name(), output, "{name}");
    assert!(!method.is_client_streaming(), "{name}");
    assert_eq!(
        method.is_server_streaming(),
        name == "StreamChanges",
        "{name}"
    );
}

#[test]
fn renamed_service_keeps_method_roles_and_rejects_the_retired_prefix() {
    for &(method, role) in EXPECTED_ROLES {
        let service = if matches!(
            method,
            "ListDecisionLogs"
                | "ListDecisionRecords"
                | "GetDecisionRecord"
                | "ListDecisionRevisions"
        ) {
            DECISION_LOG_SERVICE
        } else {
            ATLAS_SERVICE
        };
        let current = path(service, method);
        assert_eq!(required_role(&current), Some(role), "{current}");
        if service == ATLAS_SERVICE {
            assert_eq!(
                required_role(&path(RETIRED_SERVICE, method)),
                None,
                "retired path must not authorize {method}"
            );
        }
    }

    assert_eq!(
        required_role(&path(ATLAS_SERVICE, "PutEntity")),
        Some(Role::Writer)
    );
    assert!(Role::Reader < Role::Writer);
    assert!(Role::Writer < Role::Admin);
    assert_eq!(required_role(&path(ATLAS_SERVICE, "NoSuchRPC")), None);
    assert_eq!(required_role("/other.Service/Method"), None);
}

#[test]
fn descriptors_match_roles_request_types_and_stream_direction() {
    let pool = pool();
    assert!(
        pool.get_service_by_name(RETIRED_SERVICE).is_none(),
        "retired EventModelService must be absent"
    );

    let atlas = pool
        .get_service_by_name(ATLAS_SERVICE)
        .expect("AtlasService must exist after proto regeneration");
    let mut descriptor_methods = Vec::new();
    for method in atlas.methods() {
        descriptor_methods.push(method.name().to_owned());
        assert_atlas_rpc_shape(&method);
        let current = path(ATLAS_SERVICE, method.name());
        assert!(
            required_role(&current).is_some(),
            "missing role for {current} ({} -> {})",
            method.input().full_name(),
            method.output().full_name(),
        );
        let expected = EXPECTED_ROLES
            .iter()
            .find(|(name, _)| *name == method.name())
            .map(|(_, role)| *role);
        assert_eq!(required_role(&current), expected, "{current}");
    }

    let mut expected_atlas: Vec<_> = EXPECTED_ROLES
        .iter()
        .filter(|(method, _)| {
            !matches!(
                *method,
                "ListDecisionLogs"
                    | "ListDecisionRecords"
                    | "GetDecisionRecord"
                    | "ListDecisionRevisions"
            )
        })
        .map(|(method, _)| (*method).to_owned())
        .collect();
    descriptor_methods.sort();
    expected_atlas.sort();
    assert_eq!(
        descriptor_methods, expected_atlas,
        "AtlasService method set drifted"
    );

    let logs = pool
        .get_service_by_name(DECISION_LOG_SERVICE)
        .expect("DecisionLogService");
    let mut log_methods = Vec::new();
    for method in logs.methods() {
        log_methods.push(method.name().to_owned());
        let current = path(DECISION_LOG_SERVICE, method.name());
        assert_eq!(required_role(&current), Some(Role::Reader), "{current}");
        let base = format!("trogonatlas.api.adr.v1alpha1.{}", method.name());
        assert_eq!(method.input().full_name(), format!("{base}Request"));
        assert_eq!(method.output().full_name(), format!("{base}Response"));
        assert!(!method.is_client_streaming());
        assert!(!method.is_server_streaming());
    }
    log_methods.sort();
    assert_eq!(
        log_methods,
        [
            "GetDecisionRecord".to_owned(),
            "ListDecisionLogs".to_owned(),
            "ListDecisionRecords".to_owned(),
            "ListDecisionRevisions".to_owned()
        ]
    );
}
