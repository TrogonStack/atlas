//! Mixed-version gate: every surface asks `GetServerInfo` before mutating and
//! refuses when the server would read the request differently than the
//! client means it (see `docs/explanation/wire-compatibility.md`).

use std::fmt;

use trogon_atlas_proto as pb;

use crate::client::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Mutations,
    ValidateOnly,
    BranchScopedRequests,
    StatePreconditions,
    WhoAmI,
    TypeLibraries,
    ImpactClassification,
    EntityProtection,
    AsOfTime,
    ExploreVocabularies,
    LandingApproval,
}

impl Capability {
    fn advertised_by(self, features: &pb::get_server_info_response::Features) -> bool {
        match self {
            Capability::Mutations => features.mutations,
            Capability::ValidateOnly => features.validate_only,
            Capability::BranchScopedRequests => features.branch_scoped_requests,
            Capability::StatePreconditions => features.state_preconditions,
            Capability::WhoAmI => features.who_am_i,
            Capability::TypeLibraries => features.type_libraries,
            Capability::ImpactClassification => features.impact_classification,
            Capability::EntityProtection => features.entity_protection,
            Capability::AsOfTime => features.as_of_time,
            Capability::ExploreVocabularies => features.explore_vocabularies,
            Capability::LandingApproval => features.landing_approval,
        }
    }

    #[must_use]
    pub fn feature_flag(self) -> &'static str {
        match self {
            Capability::Mutations => "mutations",
            Capability::ValidateOnly => "validate_only",
            Capability::BranchScopedRequests => "branch_scoped_requests",
            Capability::StatePreconditions => "state_preconditions",
            Capability::WhoAmI => "who_am_i",
            Capability::TypeLibraries => "type_libraries",
            Capability::ImpactClassification => "impact_classification",
            Capability::EntityProtection => "entity_protection",
            Capability::AsOfTime => "as_of_time",
            Capability::ExploreVocabularies => "explore_vocabularies",
            Capability::LandingApproval => "landing_approval",
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.feature_flag())
    }
}

/// What the caller is about to ask the server to do, which decides the
/// capabilities the server must advertise first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MutationIntent {
    /// The request relies on the server not persisting (validate_only,
    /// DRY_RUN, dry_run).
    pub validate_only: bool,
    /// The client sends `x-trogon-atlas-branch`, so a server that ignores it
    /// would write to baseline instead.
    pub branch_scoped: bool,
    /// The request is a decision planned from earlier reads (apply, conflict
    /// resolution), so the server must report and enforce the revisions it
    /// was planned against; one that does not would let it overwrite a
    /// concurrent change.
    pub state_preconditions: bool,
}

impl MutationIntent {
    #[must_use]
    pub fn required_capabilities(self) -> Vec<Capability> {
        let mut required = vec![Capability::Mutations];
        if self.validate_only {
            required.push(Capability::ValidateOnly);
        }
        if self.branch_scoped {
            required.push(Capability::BranchScopedRequests);
        }
        if self.state_preconditions {
            required.push(Capability::StatePreconditions);
        }
        required
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CompatibilityError {
    #[error("server discovery (GetServerInfo) failed: {0}")]
    Discovery(#[source] Box<tonic::Status>),

    #[error(
        "server implements schema {server:?} but this client speaks {client:?}; refusing to mutate"
    )]
    SchemaMismatch {
        server: String,
        client: &'static str,
    },

    #[error(
        "server contract revision {server} is older than revision {minimum} this client requires; upgrade the server"
    )]
    ServerTooOld { server: u32, minimum: u32 },

    #[error(
        "client contract revision {client} is older than revision {minimum} the server requires; upgrade this client before mutating"
    )]
    ClientTooOld { client: u32, minimum: u32 },

    #[error(
        "server does not advertise the {0} capability (GetServerInfo.features.{0}); refusing to mutate"
    )]
    MissingCapability(Capability),

    #[error(
        "server does not advertise the {0} capability (GetServerInfo.features.{0}); upgrade the server to use it"
    )]
    UnsupportedQuery(Capability),
}

/// Pure decision over a discovery response, so every unsupported
/// combination is testable without a server.
pub fn check(
    info: &pb::GetServerInfoResponse,
    intent: MutationIntent,
) -> Result<(), CompatibilityError> {
    check_requiring(info, intent, &[])
}

/// [`check`], plus capabilities the specific RPC needs beyond what the
/// intent implies.
pub fn check_requiring(
    info: &pb::GetServerInfoResponse,
    intent: MutationIntent,
    also: &[Capability],
) -> Result<(), CompatibilityError> {
    if info.schema_version != pb::SCHEMA_VERSION {
        return Err(CompatibilityError::SchemaMismatch {
            server: info.schema_version.clone(),
            client: pb::SCHEMA_VERSION,
        });
    }
    if info.contract_revision < pb::MIN_SERVER_CONTRACT_REVISION {
        return Err(CompatibilityError::ServerTooOld {
            server: info.contract_revision,
            minimum: pb::MIN_SERVER_CONTRACT_REVISION,
        });
    }
    writer_revision_decision(pb::CONTRACT_REVISION, info.min_client_contract_revision)?;
    let absent = pb::get_server_info_response::Features::default();
    let features = info.features.as_ref().unwrap_or(&absent);
    match intent
        .required_capabilities()
        .into_iter()
        .chain(also.iter().copied())
        .find(|capability| !capability.advertised_by(features))
    {
        Some(missing) => Err(CompatibilityError::MissingCapability(missing)),
        None => Ok(()),
    }
}

/// Refuse a writer whose revision is below the server's advertised client floor.
///
/// `check` always evaluates the revision compiled into this client. Callers
/// proving an older writer pass that writer's revision explicitly. The
/// comparison is the same one `check` uses before a mutation is sent.
pub fn writer_revision_decision(
    writer_revision: u32,
    minimum: u32,
) -> Result<(), CompatibilityError> {
    if writer_revision < minimum {
        Err(CompatibilityError::ClientTooOld {
            client: writer_revision,
            minimum,
        })
    } else {
        Ok(())
    }
}

/// Ask the server what it supports and refuse before the mutation is sent.
pub async fn ensure_can_mutate(
    client: &mut Client,
    intent: MutationIntent,
) -> Result<(), CompatibilityError> {
    ensure_can_mutate_requiring(client, intent, &[]).await
}

/// [`ensure_can_mutate`] for an RPC that needs capabilities beyond what the
/// intent implies, answered from the same discovery call.
pub async fn ensure_can_mutate_requiring(
    client: &mut Client,
    intent: MutationIntent,
    also: &[Capability],
) -> Result<(), CompatibilityError> {
    let info = client
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .map_err(|status| CompatibilityError::Discovery(Box::new(status)))?
        .into_inner();
    check_requiring(&info, intent, also)
}

/// Whether the server advertises `capability`. A server too old to know the
/// flag reads as not advertising it.
pub async fn advertises(
    client: &mut Client,
    capability: Capability,
) -> Result<bool, CompatibilityError> {
    let info = client
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .map_err(|status| CompatibilityError::Discovery(Box::new(status)))?
        .into_inner();
    Ok(info
        .features
        .as_ref()
        .is_some_and(|features| capability.advertised_by(features)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn current_server() -> pb::GetServerInfoResponse {
        pb::GetServerInfoResponse {
            schema_version: pb::SCHEMA_VERSION.into(),
            server_version: "test".into(),
            features: Some(pb::get_server_info_response::Features {
                mutations: true,
                validate_only: true,
                branch_scoped_requests: true,
                state_preconditions: true,
                ..Default::default()
            }),
            limits: None,
            contract_revision: pb::CONTRACT_REVISION,
            min_client_contract_revision: pb::MIN_CLIENT_CONTRACT_REVISION,
            writer_status: None,
        }
    }

    fn every_intent() -> [MutationIntent; 5] {
        [
            MutationIntent::default(),
            MutationIntent {
                validate_only: true,
                ..Default::default()
            },
            MutationIntent {
                branch_scoped: true,
                ..Default::default()
            },
            MutationIntent {
                validate_only: true,
                branch_scoped: true,
                ..Default::default()
            },
            MutationIntent {
                validate_only: true,
                branch_scoped: true,
                state_preconditions: true,
            },
        ]
    }

    #[test]
    fn who_am_i_capability_reflects_the_feature_flag() {
        assert_eq!(Capability::WhoAmI.feature_flag(), "who_am_i");
        let mut features = pb::get_server_info_response::Features::default();
        assert!(!Capability::WhoAmI.advertised_by(&features));
        features.who_am_i = true;
        assert!(Capability::WhoAmI.advertised_by(&features));
    }

    #[test]
    fn type_libraries_capability_reflects_the_feature_flag() {
        assert_eq!(Capability::TypeLibraries.feature_flag(), "type_libraries");
        let mut features = pb::get_server_info_response::Features::default();
        assert!(!Capability::TypeLibraries.advertised_by(&features));
        features.type_libraries = true;
        assert!(Capability::TypeLibraries.advertised_by(&features));
    }

    #[test]
    fn as_of_time_capability_reflects_the_feature_flag() {
        assert_eq!(Capability::AsOfTime.feature_flag(), "as_of_time");
        let mut features = pb::get_server_info_response::Features::default();
        assert!(!Capability::AsOfTime.advertised_by(&features));
        features.as_of_time = true;
        assert!(Capability::AsOfTime.advertised_by(&features));
    }

    #[test]
    fn impact_classification_capability_reflects_the_feature_flag() {
        assert_eq!(
            Capability::ImpactClassification.feature_flag(),
            "impact_classification"
        );
        let mut features = pb::get_server_info_response::Features::default();
        assert!(!Capability::ImpactClassification.advertised_by(&features));
        features.impact_classification = true;
        assert!(Capability::ImpactClassification.advertised_by(&features));
    }

    #[test]
    fn explore_vocabularies_capability_reflects_the_feature_flag() {
        let capability = Capability::ExploreVocabularies;
        assert_eq!(capability.feature_flag(), "explore_vocabularies");
        let mut features = pb::get_server_info_response::Features::default();
        assert!(!capability.advertised_by(&features));
        features.explore_vocabularies = true;
        assert!(capability.advertised_by(&features));
    }

    #[test]
    fn a_server_without_entity_protection_refuses_protection_writes() {
        assert_eq!(
            Capability::EntityProtection.feature_flag(),
            "entity_protection"
        );
        let also = [Capability::EntityProtection];
        assert!(matches!(
            check_requiring(&current_server(), MutationIntent::default(), &also),
            Err(CompatibilityError::MissingCapability(
                Capability::EntityProtection
            ))
        ));
        let mut server = current_server();
        server.features.as_mut().unwrap().entity_protection = true;
        check_requiring(&server, MutationIntent::default(), &also).unwrap();
    }

    #[test]
    fn current_server_accepts_every_mutation_intent() {
        for intent in every_intent() {
            check(&current_server(), intent).unwrap();
        }
    }

    #[test]
    fn server_that_predates_contract_revisions_is_refused() {
        let info = pb::GetServerInfoResponse {
            schema_version: pb::SCHEMA_VERSION.into(),
            features: Some(pb::get_server_info_response::Features {
                search: true,
                change_feed: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(matches!(
            check(&info, MutationIntent::default()),
            Err(CompatibilityError::ServerTooOld { server: 0, .. })
        ));
    }

    #[test]
    fn other_schema_is_refused() {
        let info = pb::GetServerInfoResponse {
            schema_version: "eventmodel.v2".into(),
            ..current_server()
        };
        let err = check(&info, MutationIntent::default()).unwrap_err();
        assert!(matches!(err, CompatibilityError::SchemaMismatch { .. }));
        assert!(err.to_string().contains("eventmodel.v2"));
    }

    #[test]
    fn schema_version_is_the_api_package() {
        assert_eq!(pb::SCHEMA_VERSION, "trogonatlas.api.v1alpha1");
        assert_eq!(pb::CONTRACT_REVISION, 36);
        assert_eq!(pb::MIN_SERVER_CONTRACT_REVISION, 35);
        assert_eq!(pb::MIN_CLIENT_CONTRACT_REVISION, 35);
    }

    #[test]
    fn retired_eventmodel_schema_label_is_refused() {
        let info = pb::GetServerInfoResponse {
            schema_version: "trogonatlas.eventmodel.v1alpha1".into(),
            ..current_server()
        };
        let err = check(&info, MutationIntent::default()).unwrap_err();
        assert!(matches!(
            err,
            CompatibilityError::SchemaMismatch { ref server, .. }
                if server == "trogonatlas.eventmodel.v1alpha1"
        ));
        assert!(err.to_string().contains("trogonatlas.eventmodel.v1alpha1"));
    }

    #[test]
    fn revision_20_refuses_an_older_writer_before_mutation() {
        const {
            assert!(pb::CONTRACT_REVISION >= 20);
            assert!(pb::MIN_SERVER_CONTRACT_REVISION >= 20);
            assert!(pb::MIN_CLIENT_CONTRACT_REVISION >= 20);
        }
        let server_requires_newer_writer = pb::GetServerInfoResponse {
            contract_revision: pb::CONTRACT_REVISION,
            min_client_contract_revision: pb::CONTRACT_REVISION + 1,
            ..current_server()
        };
        let writer = check(&server_requires_newer_writer, MutationIntent::default()).unwrap_err();
        assert!(matches!(
            writer,
            CompatibilityError::ClientTooOld { client, minimum }
                if client == pb::CONTRACT_REVISION && minimum == pb::CONTRACT_REVISION + 1
        ));
        assert!(
            writer
                .to_string()
                .contains("upgrade this client before mutating"),
            "{writer}"
        );
        let older_server = pb::GetServerInfoResponse {
            contract_revision: 18,
            min_client_contract_revision: 18,
            ..current_server()
        };
        let server = check(&older_server, MutationIntent::default()).unwrap_err();
        assert!(matches!(
            server,
            CompatibilityError::ServerTooOld { server: 18, minimum }
                if minimum == pb::MIN_SERVER_CONTRACT_REVISION
        ));
        assert!(
            server.to_string().contains("upgrade the server"),
            "{server}"
        );
    }

    #[test]
    fn server_requiring_newer_client_is_refused() {
        let info = pb::GetServerInfoResponse {
            contract_revision: pb::CONTRACT_REVISION + 1,
            min_client_contract_revision: pb::CONTRACT_REVISION + 1,
            ..current_server()
        };
        assert!(matches!(
            check(&info, MutationIntent::default()),
            Err(CompatibilityError::ClientTooOld { .. })
        ));
    }

    const LAST_REVISION_WITHOUT_DESIGN_GRAPH: u32 = 18;

    #[test]
    fn server_from_before_design_graph_is_refused_for_every_intent() {
        let info = pb::GetServerInfoResponse {
            contract_revision: LAST_REVISION_WITHOUT_DESIGN_GRAPH,
            min_client_contract_revision: LAST_REVISION_WITHOUT_DESIGN_GRAPH,
            ..current_server()
        };
        for intent in every_intent() {
            assert!(matches!(
                check(&info, intent),
                Err(CompatibilityError::ServerTooOld {
                    server: LAST_REVISION_WITHOUT_DESIGN_GRAPH,
                    ..
                })
            ));
        }
    }

    #[test]
    fn older_writers_cannot_replace_terms_with_fields_they_do_not_preserve() {
        let info = current_server();
        for revision in [28, 29] {
            assert!(matches!(
                writer_revision_decision(revision, info.min_client_contract_revision),
                Err(CompatibilityError::ClientTooOld { client, minimum }) if client == revision && minimum >= 30
            ));
        }
    }

    #[test]
    fn writer_from_before_design_graph_falls_below_the_advertised_client_floor() {
        let advertised = current_server().min_client_contract_revision;
        let refused =
            writer_revision_decision(LAST_REVISION_WITHOUT_DESIGN_GRAPH, advertised).unwrap_err();
        assert!(matches!(
            refused,
            CompatibilityError::ClientTooOld {
                client: LAST_REVISION_WITHOUT_DESIGN_GRAPH,
                minimum
            } if minimum == pb::MIN_CLIENT_CONTRACT_REVISION
        ));
        assert!(
            refused
                .to_string()
                .contains("upgrade this client before mutating"),
            "{refused}"
        );
    }

    #[test]
    fn writer_below_revision_20_is_refused_before_any_mutation() {
        let advertised = current_server();
        assert_eq!(advertised.contract_revision, pb::CONTRACT_REVISION);
        assert!(advertised.min_client_contract_revision >= 20);
        for intent in every_intent() {
            check(&advertised, intent).unwrap();
        }
        let refused =
            writer_revision_decision(19, advertised.min_client_contract_revision).unwrap_err();
        assert!(matches!(
            refused,
            CompatibilityError::ClientTooOld { client: 19, minimum }
                if minimum == pb::MIN_CLIENT_CONTRACT_REVISION
        ));
        assert!(
            refused
                .to_string()
                .contains("upgrade this client before mutating"),
            "{refused}"
        );
        let raised = pb::GetServerInfoResponse {
            min_client_contract_revision: pb::CONTRACT_REVISION + 1,
            ..advertised
        };
        let live = check(&raised, MutationIntent::default()).unwrap_err();
        assert!(matches!(
            live,
            CompatibilityError::ClientTooOld { client, minimum }
                if client == pb::CONTRACT_REVISION && minimum == pb::CONTRACT_REVISION + 1
        ));
        assert!(
            live.to_string()
                .contains("upgrade this client before mutating"),
            "{live}"
        );
    }

    #[test]
    fn newer_server_that_still_accepts_this_client_is_allowed() {
        let info = pb::GetServerInfoResponse {
            contract_revision: pb::CONTRACT_REVISION + 3,
            ..current_server()
        };
        for intent in every_intent() {
            check(&info, intent).unwrap();
        }
    }

    #[test]
    fn dry_run_against_server_without_validate_only_is_refused() {
        let mut info = current_server();
        info.features.as_mut().unwrap().validate_only = false;
        check(&info, MutationIntent::default()).unwrap();
        let err = check(
            &info,
            MutationIntent {
                validate_only: true,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(matches!(
            err,
            CompatibilityError::MissingCapability(Capability::ValidateOnly)
        ));
        assert!(err.to_string().contains("features.validate_only"));
    }

    #[test]
    fn branch_write_against_server_ignoring_branch_header_is_refused() {
        let mut info = current_server();
        info.features.as_mut().unwrap().branch_scoped_requests = false;
        check(&info, MutationIntent::default()).unwrap();
        assert!(matches!(
            check(
                &info,
                MutationIntent {
                    branch_scoped: true,
                    ..Default::default()
                },
            ),
            Err(CompatibilityError::MissingCapability(
                Capability::BranchScopedRequests
            ))
        ));
    }

    #[test]
    fn planned_write_against_server_without_state_preconditions_is_refused() {
        let mut info = current_server();
        info.features.as_mut().unwrap().state_preconditions = false;
        check(&info, MutationIntent::default()).unwrap();
        let err = check(
            &info,
            MutationIntent {
                state_preconditions: true,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(matches!(
            err,
            CompatibilityError::MissingCapability(Capability::StatePreconditions)
        ));
        assert!(err.to_string().contains("features.state_preconditions"));
    }

    #[test]
    fn read_only_server_refuses_every_mutation() {
        let mut info = current_server();
        info.features.as_mut().unwrap().mutations = false;
        for intent in every_intent() {
            assert!(matches!(
                check(&info, intent),
                Err(CompatibilityError::MissingCapability(Capability::Mutations))
            ));
        }
    }

    #[test]
    fn missing_features_block_is_refused() {
        let info = pb::GetServerInfoResponse {
            features: None,
            ..current_server()
        };
        assert!(matches!(
            check(&info, MutationIntent::default()),
            Err(CompatibilityError::MissingCapability(Capability::Mutations))
        ));
    }
}
