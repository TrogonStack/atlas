//! NS04: method-to-role parity after renaming EventModelService to AtlasService.

use prost_reflect::DescriptorPool;
use trogon_atlas_server::auth::{required_role, Role};

const ATLAS_SERVICE: &str = "trogonatlas.api.v1alpha1.AtlasService";
const DECISION_LOG_SERVICE: &str = "trogonatlas.api.adr.v1alpha1.DecisionLogService";
const RETIRED_SERVICE: &str = "trogonatlas.api.eventmodel.v1alpha1.EventModelService";

/// Roles captured from HEAD 1ee26142 before the service rename.
/// Method names stay stable; only the service prefix changes.
const HEAD_ROLES: &[(&str, Role)] = &[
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

#[test]
fn renamed_service_keeps_head_roles_and_rejects_the_retired_prefix() {
    for &(method, role) in HEAD_ROLES {
        let service = if matches!(
            method,
            "ListDecisionLogs" | "ListDecisionRecords" | "GetDecisionRecord"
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
        let current = path(ATLAS_SERVICE, method.name());
        assert!(
            required_role(&current).is_some(),
            "missing role for {current} ({} -> {})",
            method.input().full_name(),
            method.output().full_name(),
        );
        let expected = HEAD_ROLES
            .iter()
            .find(|(name, _)| *name == method.name())
            .map(|(_, role)| *role);
        assert_eq!(required_role(&current), expected, "{current}");
    }

    let mut head_atlas: Vec<_> = HEAD_ROLES
        .iter()
        .filter(|(method, _)| {
            !matches!(
                *method,
                "ListDecisionLogs" | "ListDecisionRecords" | "GetDecisionRecord"
            )
        })
        .map(|(method, _)| (*method).to_owned())
        .collect();
    descriptor_methods.sort();
    head_atlas.sort();
    assert_eq!(
        descriptor_methods, head_atlas,
        "AtlasService method set drifted"
    );

    let stream = atlas
        .methods()
        .find(|method| method.name() == "StreamChanges")
        .expect("StreamChanges");
    assert!(stream.is_server_streaming());
    assert!(!stream.is_client_streaming());
    assert_eq!(
        stream.input().full_name(),
        "trogonatlas.api.v1alpha1.StreamChangesRequest"
    );
    assert_eq!(
        stream.output().full_name(),
        "trogonatlas.catalog.v1alpha1.ChangeEvent"
    );

    let logs = pool
        .get_service_by_name(DECISION_LOG_SERVICE)
        .expect("DecisionLogService");
    let mut log_methods = Vec::new();
    for method in logs.methods() {
        log_methods.push(method.name().to_owned());
        let current = path(DECISION_LOG_SERVICE, method.name());
        assert_eq!(required_role(&current), Some(Role::Reader), "{current}");
        assert!(!method.input().full_name().is_empty());
        assert!(!method.output().full_name().is_empty());
    }
    log_methods.sort();
    assert_eq!(
        log_methods,
        [
            "GetDecisionRecord".to_owned(),
            "ListDecisionLogs".to_owned(),
            "ListDecisionRecords".to_owned()
        ]
    );
}
