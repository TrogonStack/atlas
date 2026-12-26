//! Connected acceptance for the decision log service. Every call crosses a
//! real gRPC listener behind the same bearer authentication and authorization
//! layers `main` mounts, so the auth mapping is proven on the wire rather
//! than assumed from the handler.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use prost::Message;
use tokio::net::TcpListener;
use tonic::{service::interceptor::InterceptedService, transport::Channel, Code, Request};
use trogon_atlas_proto::{
    self as pb,
    atlas_service_client::AtlasServiceClient,
    atlas_service_server::AtlasServiceServer,
    decision_log::{
        self as api, applied_revision::Outcome,
        decision_log_service_client::DecisionLogServiceClient,
        decision_log_service_server::DecisionLogServiceServer,
    },
};
use trogon_atlas_server::{
    auth::{AuthzLayer, BearerAuth, TokenRegistry},
    metrics::ServerMetrics,
    service::AtlasServiceImpl,
};
use trogon_atlas_store::{Store, WriteContext};

const ADMIN: &str = "log-admin";
const READER: &str = "log-reader";
const LIMITED: &str = "log-limited";
const RECORD: &str = "type.googleapis.com/trogonatlas.adr.v1alpha1.RecordAnnotation";
const NS: &str = "adr";

type Events = AtlasServiceClient<Channel>;
type Logs = DecisionLogServiceClient<Channel>;

fn request<T>(body: T, token: &str, branch: Option<&str>) -> Request<T> {
    let mut req = Request::new(body);
    req.metadata_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    if let Some(branch) = branch {
        req.metadata_mut()
            .insert("x-trogon-atlas-branch", branch.parse().unwrap());
    }
    req
}

struct Fixture {
    events: Events,
    logs: Logs,
    store: Arc<dyn Store>,
    address: String,
}

async fn fixture() -> Fixture {
    let store: Arc<dyn Store> = Arc::new(trogon_atlas_testsupport::shared().await.store().await);
    let service = Arc::new(
        AtlasServiceImpl::try_new(store.clone(), ServerMetrics::default())
            .unwrap()
            .with_snapshot_cap(0),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let registry = TokenRegistry::from_file_contents(
        toml::from_str(&format!(
            r#"
[principals.admin]
role = "admin"
tokens = ["{ADMIN}"]
[principals.reader]
role = "reader"
tokens = ["{READER}"]
[principals.limited]
role = "writer"
parent = "visible"
tokens = ["{LIMITED}"]
"#
        ))
        .unwrap(),
    )
    .unwrap();
    let auth = BearerAuth::new(Arc::new(registry));
    let events = InterceptedService::new(
        tower::ServiceBuilder::new()
            .layer(AuthzLayer)
            .service(AtlasServiceServer::from_arc(service.clone())),
        auth.clone(),
    );
    let logs = InterceptedService::new(
        tower::ServiceBuilder::new()
            .layer(AuthzLayer)
            .service(DecisionLogServiceServer::from_arc(service)),
        auth,
    );
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(events)
            .add_service(logs)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    Fixture {
        events: Events::connect(address.clone()).await.unwrap(),
        logs: Logs::connect(address.clone()).await.unwrap(),
        store,
        address,
    }
}

fn id_in(namespace: &str, slug: &str, version: u64) -> pb::Id {
    pb::Id {
        namespace: namespace.into(),
        slug: slug.into(),
        version,
    }
}

fn id(slug: &str) -> pb::Id {
    id_in(NS, slug, 1)
}

fn entity(kind: pb::entity::Kind) -> pb::Entity {
    pb::Entity {
        kind: Some(kind),
        ..Default::default()
    }
}

fn date(value: &str) -> pb::CalendarDate {
    pb::CalendarDate {
        value: value.into(),
    }
}

fn log_name(value: &str) -> pb::LogName {
    pb::LogName {
        value: value.into(),
    }
}

fn person(slug: &str) -> pb::Entity {
    entity(pb::entity::Kind::Person(pb::Person {
        id: Some(id(slug)),
        title: Some(pb::DirectoryDisplayName {
            value: "Person".into(),
        }),
        ..Default::default()
    }))
}

fn team(slug: &str) -> pb::Entity {
    entity(pb::entity::Kind::Team(pb::Team {
        id: Some(id(slug)),
        title: Some(pb::DirectoryDisplayName {
            value: "Team".into(),
        }),
        ..Default::default()
    }))
}

fn person_maker(slug: &str) -> pb::DecisionMaker {
    pb::DecisionMaker {
        assignee: Some(pb::decision_maker::Assignee::Person(pb::PersonRef {
            id: Some(id(slug)),
        })),
        ..Default::default()
    }
}

fn team_maker(slug: &str) -> pb::DecisionMaker {
    pb::DecisionMaker {
        assignee: Some(pb::decision_maker::Assignee::Team(pb::TeamRef {
            id: Some(id(slug)),
        })),
        ..Default::default()
    }
}

fn person_selector(slug: &str) -> api::DecisionMakerSelector {
    api::DecisionMakerSelector {
        assignee: Some(api::decision_maker_selector::Assignee::Person(
            pb::PersonRef { id: Some(id(slug)) },
        )),
    }
}

fn team_selector(slug: &str) -> api::DecisionMakerSelector {
    api::DecisionMakerSelector {
        assignee: Some(api::decision_maker_selector::Assignee::Team(pb::TeamRef {
            id: Some(id(slug)),
        })),
    }
}

fn subject(namespace: &str) -> pb::CatalogSubject {
    pb::CatalogSubject {
        selection: Some(pb::catalog_subject::Selection::Entity(pb::EntityRef {
            kind: pb::EntityKind::ReadModel as i32,
            id: Some(id_in(namespace, "subject", 1)),
        })),
    }
}

fn read_model(namespace: &str) -> pb::Entity {
    entity(pb::entity::Kind::ReadModel(pb::ReadModel {
        id: Some(id_in(namespace, "subject", 1)),
        title: "Subject".into(),
        ..Default::default()
    }))
}

fn document_in(doc_id: pb::Id, content: &str) -> pb::Entity {
    let namespace = doc_id.namespace.clone();
    entity(pb::entity::Kind::Document(pb::Document {
        title: Some(pb::CatalogTitle {
            value: doc_id.slug.clone(),
        }),
        id: Some(doc_id),
        subjects: vec![pb::SubjectAssociation {
            subject: Some(subject(&namespace)),
            ..Default::default()
        }],
        body: Some(pb::document::Body::Retained(pb::RetainedDocumentText {
            media_type: Some(pb::MediaType {
                value: "text/markdown".into(),
            }),
            content: content.into(),
            digest: Some(trogon_atlas_core::specification::content_digest(content)),
        })),
        ..Default::default()
    }))
}

fn digest_of(content: &str) -> String {
    trogon_atlas_core::specification::content_digest(content).sha256
}

fn profile(log: &str, record: &str, source: Option<(&pb::Id, &str)>) -> prost_types::Any {
    prost_types::Any {
        type_url: RECORD.into(),
        value: pb::RecordAnnotation {
            log: Some(log_name(log)),
            record_id: Some(pb::RecordId {
                value: record.into(),
            }),
            source: source.map(|(document, digest)| pb::RecordSource {
                document: Some(pb::DocumentRef {
                    id: Some(document.clone()),
                }),
                digest: Some(pb::Sha256Digest {
                    value: digest.into(),
                }),
            }),
            ..Default::default()
        }
        .encode_to_vec(),
    }
}

/// A Decision to build. Defaults describe a proposed record in `adr`.
struct Spec {
    namespace: &'static str,
    slug: String,
    log: &'static str,
    record: String,
    status: pb::DecisionStatus,
    decided_on: Option<&'static str>,
    makers: Vec<pb::DecisionMaker>,
    source: Option<(pb::Id, String)>,
    replaced_by: Option<pb::Id>,
    amends: Vec<pb::Id>,
}

fn spec(slug: &str, log: &'static str, record: &str) -> Spec {
    Spec {
        namespace: NS,
        slug: slug.into(),
        log,
        record: record.into(),
        status: pb::DecisionStatus::Proposed,
        decided_on: None,
        makers: Vec::new(),
        source: None,
        replaced_by: None,
        amends: Vec::new(),
    }
}

fn build(spec: &Spec, version: u64) -> pb::Entity {
    let option = pb::LocalValueId {
        value: uuid::Uuid::now_v7().to_string(),
    };
    let adopted = matches!(
        spec.status,
        pb::DecisionStatus::Accepted
            | pb::DecisionStatus::Superseded
            | pb::DecisionStatus::Deprecated
    );
    let reference = |target: &pb::Id| {
        Some(pb::DecisionRef {
            id: Some(target.clone()),
        })
    };
    entity(pb::entity::Kind::Decision(pb::Decision {
        id: Some(id_in(spec.namespace, &spec.slug, version)),
        title: Some(pb::CatalogTitle {
            value: format!("Decision {}", spec.record),
        }),
        subjects: vec![pb::SubjectAssociation {
            subject: Some(subject(spec.namespace)),
            ..Default::default()
        }],
        status: spec.status as i32,
        context: Some(pb::CatalogText {
            value: "Choose".into(),
        }),
        rationale: Some(pb::CatalogText {
            value: "Because".into(),
        }),
        options: vec![pb::DecisionOption {
            option_id: Some(option.clone()),
            title: Some(pb::CatalogTitle {
                value: "Only".into(),
            }),
            description: Some(pb::CatalogText {
                value: "The option".into(),
            }),
        }],
        selected_option: adopted.then_some(option),
        consequences: if adopted {
            vec![pb::DecisionConsequence {
                kind: pb::decision_consequence::Kind::Benefit as i32,
                text: Some(pb::CatalogText {
                    value: "Simpler".into(),
                }),
            }]
        } else {
            Vec::new()
        },
        replaced_by: spec
            .replaced_by
            .as_ref()
            .map(|target| pb::DecisionReplacement {
                decision: reference(target),
                ..Default::default()
            }),
        decided_on: spec.decided_on.map(date),
        decision_makers: spec.makers.clone(),
        amends: spec
            .amends
            .iter()
            .map(|target| pb::DecisionAmendment {
                decision: reference(target),
                ..Default::default()
            })
            .collect(),
        metadata: vec![profile(
            spec.log,
            &spec.record,
            spec.source
                .as_ref()
                .map(|(document, digest)| (document, digest.as_str())),
        )],
        documents: spec
            .source
            .as_ref()
            .map(|(document, _)| {
                vec![pb::SupportingDocument {
                    document: Some(pb::DocumentSelection {
                        selection: Some(pb::document_selection::Selection::Document(
                            pb::DocumentRef {
                                id: Some(document.clone()),
                            },
                        )),
                    }),
                    ..Default::default()
                }]
            })
            .unwrap_or_default(),
        ..Default::default()
    }))
}

impl Fixture {
    async fn try_put(
        &mut self,
        value: pb::Entity,
        branch: Option<&str>,
    ) -> Result<pb::PutEntityResponse, tonic::Status> {
        self.events
            .put_entity(request(
                pb::PutEntityRequest {
                    entity: Some(value),
                    ..Default::default()
                },
                ADMIN,
                branch,
            ))
            .await
            .map(tonic::Response::into_inner)
    }

    async fn put(&mut self, value: pb::Entity) -> pb::PutEntityResponse {
        self.try_put(value, None).await.unwrap()
    }

    async fn record(&mut self, value: &Spec) -> pb::PutEntityResponse {
        self.put(build(value, 1)).await
    }

    async fn seed(&mut self, namespace: &str) {
        self.put(read_model(namespace)).await;
    }

    async fn list_logs(
        &mut self,
        namespaces: &[&str],
        token: &str,
    ) -> Result<api::ListDecisionLogsResponse, tonic::Status> {
        self.logs
            .list_decision_logs(request(
                api::ListDecisionLogsRequest {
                    namespaces: namespaces.iter().map(|value| (*value).into()).collect(),
                },
                token,
                None,
            ))
            .await
            .map(tonic::Response::into_inner)
    }

    async fn list_records(
        &mut self,
        body: api::ListDecisionRecordsRequest,
        token: &str,
        branch: Option<&str>,
    ) -> Result<api::ListDecisionRecordsResponse, tonic::Status> {
        self.logs
            .list_decision_records(request(body, token, branch))
            .await
            .map(tonic::Response::into_inner)
    }

    async fn get_record(
        &mut self,
        namespace: &str,
        log: &str,
        record: &str,
        token: &str,
    ) -> Result<api::GetDecisionRecordResponse, tonic::Status> {
        self.logs
            .get_decision_record(request(
                api::GetDecisionRecordRequest {
                    namespace: namespace.into(),
                    log: Some(log_name(log)),
                    record_id: Some(pb::RecordId {
                        value: record.into(),
                    }),
                },
                token,
                None,
            ))
            .await
            .map(tonic::Response::into_inner)
    }
}

fn history_of(record: &str, applied_on: Option<&str>) -> api::ListDecisionRevisionsRequest {
    api::ListDecisionRevisionsRequest {
        namespace: NS.into(),
        log: Some(log_name("platform")),
        record_id: Some(pb::RecordId {
            value: record.into(),
        }),
        applied_on: applied_on.map(date),
    }
}

impl Fixture {
    async fn history(
        &mut self,
        body: api::ListDecisionRevisionsRequest,
        token: &str,
        branch: Option<&str>,
    ) -> Result<api::ListDecisionRevisionsResponse, tonic::Status> {
        self.logs
            .list_decision_revisions(request(body, token, branch))
            .await
            .map(tonic::Response::into_inner)
    }

    /// The outcome for one day, with the revisions it names.
    async fn applied(&mut self, record: &str, day: &str) -> (Outcome, Vec<u64>) {
        let answer = self
            .history(history_of(record, Some(day)), READER, None)
            .await
            .unwrap()
            .applied
            .unwrap();
        let versions = answer
            .decision
            .iter()
            .chain(&answer.unclear)
            .map(|decision| decision.id.as_ref().unwrap().version)
            .collect();
        (answer.outcome(), versions)
    }

    /// Store one revision. `doc` says what it changed.
    async fn revision(&mut self, value: &Spec, version: u64, doc: Option<&str>) {
        let mut entity = build(value, version);
        let Some(pb::entity::Kind::Decision(decision)) = &mut entity.kind else {
            unreachable!()
        };
        decision.doc = doc.map(Into::into);
        self.put(entity).await;
    }
}

fn revised(record: &str, decided_on: Option<&'static str>, replaced_by: Option<pb::Id>) -> Spec {
    Spec {
        status: if replaced_by.is_some() {
            pb::DecisionStatus::Superseded
        } else {
            pb::DecisionStatus::Accepted
        },
        decided_on,
        replaced_by,
        ..spec(&format!("platform-{record}"), "platform", record)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_history_lists_every_revision_and_says_which_one_applied() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let slug = "platform-0007";
    fx.revision(
        &revised("0007", Some("2024-03-01"), None),
        3,
        Some("Raised the limit."),
    )
    .await;
    fx.revision(
        &revised("0007", Some("2022-02-01"), Some(id_in(NS, slug, 3))),
        2,
        Some("Added a limit."),
    )
    .await;
    fx.revision(
        &revised("0007", Some("2020-01-01"), Some(id_in(NS, slug, 2))),
        1,
        None,
    )
    .await;

    let history = fx
        .history(history_of("0007", None), READER, None)
        .await
        .unwrap();
    assert!(history.applied.is_none() && !history.incomplete);
    let listed: Vec<_> = history
        .revisions
        .iter()
        .map(|revision| {
            let record = revision.record.as_ref().unwrap();
            let id = record.decision.as_ref().unwrap().id.as_ref().unwrap();
            let decided = record.decided_on.as_ref().unwrap().value.as_str();
            (id.version, decided, revision.change.as_str())
        })
        .collect();
    assert_eq!(
        listed,
        [
            (3, "2024-03-01", "Raised the limit."),
            (2, "2022-02-01", "Added a limit."),
            (1, "2020-01-01", ""),
        ]
    );

    for (day, expected) in [
        ("2019-12-31", (Outcome::None, vec![])),
        ("2020-01-01", (Outcome::Applied, vec![1])),
        ("2024-02-29", (Outcome::Applied, vec![2])),
        ("2026-01-01", (Outcome::Applied, vec![3])),
    ] {
        assert_eq!(fx.applied("0007", day).await, expected, "{day}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_date_is_unknown_only_where_it_could_change_the_answer() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let slug = "platform-0007";
    fx.revision(&revised("0007", Some("2024-03-01"), None), 3, None)
        .await;
    fx.revision(&revised("0007", None, Some(id_in(NS, slug, 3))), 2, None)
        .await;
    fx.revision(
        &revised("0007", Some("2020-01-01"), Some(id_in(NS, slug, 2))),
        1,
        None,
    )
    .await;
    assert_eq!(
        fx.applied("0007", "2022-01-01").await,
        (Outcome::Unknown, vec![2])
    );
    assert_eq!(
        fx.applied("0007", "2024-03-01").await,
        (Outcome::Applied, vec![3])
    );
    assert_eq!(
        fx.applied("0007", "2019-01-01").await,
        (Outcome::None, vec![])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_record_stops_applying_when_it_is_replaced_or_retired() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    // Replaced by another record: it ends the day that one was decided.
    fx.record(&revised("0009", Some("2023-01-01"), None)).await;
    fx.record(&revised("0010", None, None)).await;
    fx.record(&revised(
        "0007",
        Some("2020-01-01"),
        Some(id("platform-0009")),
    ))
    .await;
    fx.record(&revised(
        "0008",
        Some("2020-01-01"),
        Some(id("platform-0010")),
    ))
    .await;
    assert_eq!(
        fx.applied("0007", "2022-12-31").await,
        (Outcome::Applied, vec![1])
    );
    assert_eq!(
        fx.applied("0007", "2023-01-01").await,
        (Outcome::None, vec![])
    );
    assert_eq!(
        fx.applied("0008", "2023-01-01").await,
        (Outcome::Unknown, vec![1])
    );

    // Deprecated: it ends on the stated day, and is unknown without one.
    for (record, day) in [("0011", Some("2021-01-01")), ("0012", None)] {
        let mut entity = build(
            &Spec {
                status: pb::DecisionStatus::Deprecated,
                ..revised(record, Some("2020-01-01"), None)
            },
            1,
        );
        let Some(pb::entity::Kind::Decision(decision)) = &mut entity.kind else {
            unreachable!()
        };
        decision.metadata.push(prost_types::Any {
            type_url: "type.googleapis.com/trogonatlas.annotation.v1alpha1.LifecycleAnnotation"
                .into(),
            value: pb::LifecycleAnnotation {
                status: "deprecated".into(),
                deprecated_on: day.map(date),
                ..Default::default()
            }
            .encode_to_vec(),
        });
        fx.put(entity).await;
    }
    assert_eq!(
        fx.applied("0011", "2020-12-31").await,
        (Outcome::Applied, vec![1])
    );
    assert_eq!(
        fx.applied("0011", "2021-01-01").await,
        (Outcome::None, vec![])
    );
    assert_eq!(
        fx.applied("0012", "2020-12-31").await,
        (Outcome::Unknown, vec![1])
    );

    // A proposal never applied.
    fx.record(&Spec {
        decided_on: Some("2020-01-01"),
        ..spec("platform-0013", "platform", "0013")
    })
    .await;
    assert_eq!(
        fx.applied("0013", "2024-01-01").await,
        (Outcome::None, vec![])
    );
}

/// A replacement is checked when it is written, and can be withdrawn later.
#[tokio::test(flavor = "multi_thread")]
async fn a_revision_whose_successor_was_never_adopted_does_not_read_as_open() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let next = id_in(NS, "platform-0007", 2);
    let stored = |decided, replaced, version| build(&revised("0007", decided, replaced), version);
    let mut withdrawn = stored(None, None, 2);
    if let Some(pb::entity::Kind::Decision(decision)) = &mut withdrawn.kind {
        decision.status = pb::DecisionStatus::Withdrawn as i32;
        decision.selected_option = None;
        decision.consequences.clear();
    }
    // Admission checks this order of writes, so store what it leaves behind.
    for entity in [stored(Some("2020-01-01"), Some(next), 1), withdrawn] {
        fx.store
            .create(pb::EntityKind::Decision, &entity, WriteContext::baseline())
            .await
            .unwrap();
    }
    assert_eq!(
        fx.applied("0007", "2023-01-01").await,
        (Outcome::Unknown, vec![1])
    );
    assert_eq!(
        fx.applied("0007", "2019-01-01").await,
        (Outcome::None, vec![])
    );
}

/// The newest revision says an earlier one replaced it, so the order of the
/// revisions and what they state contradict each other.
#[tokio::test(flavor = "multi_thread")]
async fn a_revision_replaced_by_an_earlier_one_does_not_read_as_open() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let first = id_in(NS, "platform-0007", 1);
    fx.record(&revised("0007", Some("2020-01-01"), None)).await;
    fx.revision(&revised("0007", Some("2022-01-01"), Some(first)), 2, None)
        .await;
    assert_eq!(
        fx.applied("0007", "2023-01-01").await,
        (Outcome::Unknown, vec![2])
    );
}

/// A newer server can store a status this one does not know. Whether that
/// revision applied is then unknown, and skipping it would claim it did not.
#[tokio::test(flavor = "multi_thread")]
async fn a_status_this_server_does_not_know_is_unknown_and_never_skipped() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&revised("0007", Some("2020-01-01"), None)).await;
    let mut newer = build(&revised("0007", Some("2022-01-01"), None), 2);
    let Some(pb::entity::Kind::Decision(decision)) = &mut newer.kind else {
        unreachable!()
    };
    decision.status = 99;
    fx.store
        .create(pb::EntityKind::Decision, &newer, WriteContext::baseline())
        .await
        .unwrap();
    assert_eq!(
        fx.applied("0007", "2023-01-01").await,
        (Outcome::Unknown, vec![2])
    );
    assert_eq!(
        fx.applied("0007", "2019-01-01").await,
        (Outcome::None, vec![])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_replacement_answers_like_one_with_no_date() {
    let mut fx = fixture().await;
    let Pair {
        visible,
        private: hidden,
    } = register_pair(&mut fx).await;
    let hidden_record = Spec {
        status: pb::DecisionStatus::Accepted,
        decided_on: Some("2023-01-01"),
        ..spec("secret", "platform", "0009")
    };
    let mut target = build(&hidden_record, 1);
    let mut source = build(
        &revised(
            "0007",
            Some("2020-01-01"),
            Some(id_in(&hidden, "secret", 1)),
        ),
        1,
    );
    for (entity, namespace) in [(&mut target, &hidden), (&mut source, &visible)] {
        fx.put(read_model(namespace)).await;
        let Some(pb::entity::Kind::Decision(decision)) = &mut entity.kind else {
            unreachable!()
        };
        decision.id.as_mut().unwrap().namespace = namespace.into();
        decision.subjects[0].subject = Some(subject(namespace));
    }
    fx.put(target).await;
    fx.put(source).await;
    let ask = |day: &str| api::ListDecisionRevisionsRequest {
        namespace: visible.clone(),
        ..history_of("0007", Some(day))
    };
    let seen = fx.history(ask("2024-01-01"), ADMIN, None).await.unwrap();
    assert_eq!(seen.applied.unwrap().outcome(), Outcome::None);
    let limited = fx.history(ask("2024-01-01"), LIMITED, None).await.unwrap();
    leak(
        &format!("{:?}", limited.applied),
        &[&hidden, "secret", "2023"],
    );
    assert_eq!(limited.applied.unwrap().outcome(), Outcome::Unknown);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_history_reads_the_branch_and_refuses_what_it_cannot_answer() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&revised("0007", Some("2020-01-01"), None)).await;
    fx.events
        .create_branch(request(
            pb::CreateBranchRequest {
                name: "draft".into(),
                ..Default::default()
            },
            ADMIN,
            None,
        ))
        .await
        .unwrap();
    fx.try_put(
        build(&revised("0007", Some("2024-01-01"), None), 2),
        Some("draft"),
    )
    .await
    .unwrap();
    for (branch, count) in [(None, 1), (Some("draft"), 2)] {
        let history = fx
            .history(history_of("0007", None), READER, branch)
            .await
            .unwrap();
        assert_eq!(history.revisions.len(), count, "{branch:?}");
    }
    for (body, code) in [
        (history_of("0404", None), Code::NotFound),
        (
            history_of("0007", Some("2024-02-30")),
            Code::InvalidArgument,
        ),
        (history_of(" ", None), Code::InvalidArgument),
        (
            api::ListDecisionRevisionsRequest {
                namespace: "elsewhere".into(),
                ..history_of("0007", None)
            },
            Code::NotFound,
        ),
    ] {
        let refused = fx.history(body.clone(), READER, None).await.unwrap_err();
        assert_eq!(refused.code(), code, "{body:?}: {refused}");
    }
}

fn query(log: &str) -> api::ListDecisionRecordsRequest {
    api::ListDecisionRecordsRequest {
        namespace: NS.into(),
        log: Some(log_name(log)),
        ..Default::default()
    }
}

fn record_ids(response: &api::ListDecisionRecordsResponse) -> Vec<String> {
    response
        .records
        .iter()
        .map(|record| {
            record
                .profile
                .as_ref()
                .and_then(|profile| profile.record_id.as_ref())
                .unwrap()
                .value
                .clone()
        })
        .collect()
}

async fn ids_for(fixture: &mut Fixture, body: api::ListDecisionRecordsRequest) -> Vec<String> {
    let response = fixture.list_records(body, READER, None).await.unwrap();
    assert!(!response.incomplete, "{:?}", response.failures);
    record_ids(&response)
}

#[tokio::test(flavor = "multi_thread")]
async fn logs_report_counts_in_byte_order_and_skip_unprofiled_decisions() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.seed("adr-b").await;
    let mut accepted = spec("a1", "alpha", "0001");
    accepted.status = pb::DecisionStatus::Accepted;
    fx.record(&accepted).await;
    fx.record(&spec("a2", "alpha", "0002")).await;
    fx.record(&spec("a3", "alpha", "0003")).await;
    fx.record(&spec("z1", "Zeta", "0001")).await;
    let mut other = spec("b1", "alpha", "0001");
    other.namespace = "adr-b";
    fx.record(&other).await;
    // A Decision without a record profile is not a record and joins no log.
    let mut plain = build(&spec("plain", "alpha", "0009"), 1);
    if let Some(pb::entity::Kind::Decision(decision)) = &mut plain.kind {
        decision.metadata.clear();
    }
    fx.put(plain).await;

    let all = fx.list_logs(&[], READER).await.unwrap();
    assert!(!all.incomplete && all.failures.is_empty());
    assert!(all.scope.is_some());
    let names: Vec<_> = all
        .logs
        .iter()
        .map(|log| {
            (
                log.namespace.as_str(),
                log.log.as_ref().unwrap().value.as_str(),
            )
        })
        .collect();
    // Byte order: uppercase sorts before lowercase and namespaces come first.
    assert_eq!(names, [(NS, "Zeta"), (NS, "alpha"), ("adr-b", "alpha")],);
    let alpha = &all.logs[1];
    assert_eq!(alpha.record_count, 3);
    assert_eq!(
        alpha
            .status_counts
            .iter()
            .map(|count| (count.status, count.count))
            .collect::<Vec<_>>(),
        [
            (pb::DecisionStatus::Proposed as i32, 2),
            (pb::DecisionStatus::Accepted as i32, 1)
        ]
    );
    assert_eq!(all.logs[0].record_count, 1);

    let one = fx.list_logs(&["adr-b"], READER).await.unwrap();
    assert_eq!(one.logs.len(), 1);
    assert_eq!(one.logs[0].namespace, "adr-b");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_namespace_is_an_empty_log_list_not_an_error_or_a_failure() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let response = fx.list_logs(&[], READER).await.unwrap();
    assert_eq!(response.logs, Vec::new());
    assert!(!response.incomplete);
    assert_eq!(response.failures, Vec::new());
    let records = fx
        .list_records(query("missing"), READER, None)
        .await
        .unwrap();
    assert_eq!(records.records, Vec::new());
    assert!(!records.incomplete);
    assert_eq!(records.next_page_token, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn records_order_by_record_id_naturally() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let largest = "9".repeat(64);
    let power = format!("1{}", "0".repeat(63));
    let padded = format!("{}123", "0".repeat(61));
    for (slug, record) in [
        ("s-adr10", "ADR-10"),
        ("s-largest", largest.as_str()),
        ("s10", "10"),
        ("s7b", "0007"),
        ("s-adr9", "ADR-9"),
        ("s-power", power.as_str()),
        ("s9", "9"),
        ("s10b", "0010"),
        ("s-padded", padded.as_str()),
        ("s7", "7"),
    ] {
        fx.record(&spec(slug, "platform", record)).await;
    }
    assert_eq!(
        ids_for(&mut fx, query("platform")).await,
        ["7", "0007", "9", "10", "0010", &padded, &power, &largest, "ADR-9", "ADR-10"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn pages_follow_natural_order_across_a_digit_boundary() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    for record in ["11", "1", "10", "9", "2", "0010"] {
        fx.record(&spec(&format!("n{record}"), "platform", record))
            .await;
    }
    let page = |token: &str| api::ListDecisionRecordsRequest {
        page_size: 3,
        page_token: token.into(),
        ..query("platform")
    };
    let first = fx.list_records(page(""), READER, None).await.unwrap();
    assert_eq!(record_ids(&first), ["1", "2", "9"]);
    let second = fx
        .list_records(page(&first.next_page_token), READER, None)
        .await
        .unwrap();
    assert_eq!(record_ids(&second), ["10", "0010", "11"]);
    assert_eq!(second.next_page_token, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_filter_alone_and_combined() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.put(person("ana")).await;
    fx.put(person("bo")).await;
    fx.put(team("core")).await;
    fx.put(document_in(id("doc"), "# Doc\n")).await;

    let mut first = spec("r1", "platform", "0001");
    first.status = pb::DecisionStatus::Accepted;
    first.decided_on = Some("2024-01-10");
    first.makers = vec![person_maker("ana")];
    first.source = Some((id("doc"), digest_of("# Doc\n")));
    fx.record(&first).await;

    let mut second = spec("r2", "platform", "0002");
    second.status = pb::DecisionStatus::Accepted;
    second.decided_on = Some("2024-02-10");
    second.makers = vec![person_maker("bo"), team_maker("core")];
    second.source = Some((id("doc"), "a".repeat(64)));
    fx.record(&second).await;

    let mut third = spec("r3", "platform", "0003");
    third.decided_on = Some("2024-03-10");
    third.makers = vec![person_maker("ana")];
    fx.record(&third).await;

    fx.record(&spec("r4", "platform", "0004")).await;
    fx.record(&spec("r5", "other", "0001")).await;

    let status = |status: pb::DecisionStatus| api::ListDecisionRecordsRequest {
        status: status as i32,
        ..query("platform")
    };
    assert_eq!(
        ids_for(&mut fx, query("platform")).await,
        ["0001", "0002", "0003", "0004"]
    );
    assert_eq!(
        ids_for(&mut fx, status(pb::DecisionStatus::Accepted)).await,
        ["0001", "0002"]
    );
    assert_eq!(
        ids_for(&mut fx, status(pb::DecisionStatus::Proposed)).await,
        ["0003", "0004"]
    );
    assert_eq!(
        ids_for(&mut fx, status(pb::DecisionStatus::Rejected)).await,
        Vec::<String>::new()
    );

    let range = |from: Option<&str>, to: Option<&str>| api::ListDecisionRecordsRequest {
        decided_from: from.map(date),
        decided_to: to.map(date),
        ..query("platform")
    };
    // Both bounds are inclusive, and a record with no decided_on never
    // satisfies a bound.
    assert_eq!(
        ids_for(&mut fx, range(Some("2024-02-10"), None)).await,
        ["0002", "0003"]
    );
    assert_eq!(
        ids_for(&mut fx, range(None, Some("2024-02-10"))).await,
        ["0001", "0002"]
    );
    assert_eq!(
        ids_for(&mut fx, range(Some("2024-01-10"), Some("2024-01-10"))).await,
        ["0001"]
    );
    assert_eq!(
        ids_for(&mut fx, range(Some("2024-01-11"), Some("2024-02-09"))).await,
        Vec::<String>::new()
    );

    let maker = |selector| api::ListDecisionRecordsRequest {
        decision_maker: Some(selector),
        ..query("platform")
    };
    assert_eq!(
        ids_for(&mut fx, maker(person_selector("ana"))).await,
        ["0001", "0003"]
    );
    assert_eq!(
        ids_for(&mut fx, maker(person_selector("bo"))).await,
        ["0002"]
    );
    assert_eq!(
        ids_for(&mut fx, maker(team_selector("core"))).await,
        ["0002"]
    );
    assert_eq!(
        ids_for(&mut fx, maker(team_selector("ana"))).await,
        Vec::<String>::new()
    );
    // A filter names the person, so a later version still matches the
    // versions the Decisions pinned.
    let later_ana = api::DecisionMakerSelector {
        assignee: Some(api::decision_maker_selector::Assignee::Person(
            pb::PersonRef {
                id: Some(pb::Id {
                    version: 2,
                    ..id("ana")
                }),
            },
        )),
    };
    assert_eq!(ids_for(&mut fx, maker(later_ana)).await, ["0001", "0003"]);

    let source = |state: api::SourceState| api::ListDecisionRecordsRequest {
        source_state: state as i32,
        ..query("platform")
    };
    assert_eq!(
        ids_for(&mut fx, source(api::SourceState::Current)).await,
        ["0001"]
    );
    assert_eq!(
        ids_for(&mut fx, source(api::SourceState::Stale)).await,
        ["0002"]
    );
    assert_eq!(
        ids_for(&mut fx, source(api::SourceState::Undeclared)).await,
        ["0003", "0004"]
    );
    assert_eq!(
        ids_for(&mut fx, source(api::SourceState::Unavailable)).await,
        Vec::<String>::new()
    );

    // Combined filters AND together.
    let combined = api::ListDecisionRecordsRequest {
        status: pb::DecisionStatus::Accepted as i32,
        decided_from: Some(date("2024-01-01")),
        decided_to: Some(date("2024-02-28")),
        decision_maker: Some(person_selector("ana")),
        source_state: api::SourceState::Current as i32,
        ..query("platform")
    };
    assert_eq!(ids_for(&mut fx, combined.clone()).await, ["0001"]);
    let none = api::ListDecisionRecordsRequest {
        source_state: api::SourceState::Stale as i32,
        ..combined
    };
    assert_eq!(ids_for(&mut fx, none).await, Vec::<String>::new());

    // Every record reports its own computed state.
    let listed = fx
        .list_records(query("platform"), READER, None)
        .await
        .unwrap();
    let states: Vec<_> = listed
        .records
        .iter()
        .map(|record| record.source_state)
        .collect();
    assert_eq!(
        states,
        [
            api::SourceState::Current as i32,
            api::SourceState::Stale as i32,
            api::SourceState::Undeclared as i32,
            api::SourceState::Undeclared as i32,
        ]
    );
}

fn assignees(makers: &[pb::DecisionMaker]) -> Vec<Option<pb::decision_maker::Assignee>> {
    makers.iter().map(|maker| maker.assignee.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn rows_carry_decision_makers_and_the_profile_carries_participants() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    for slug in ["ana", "bo"] {
        fx.put(person(slug)).await;
    }
    fx.put(team("core")).await;

    let mut value = spec("r1", "platform", "0001");
    value.makers = vec![person_maker("ana"), team_maker("core")];
    let mut entity = build(&value, 1);
    let participants = vec![
        pb::RecordParticipant {
            assignee: Some(pb::record_participant::Assignee::Person(pb::PersonRef {
                id: Some(id("bo")),
            })),
            role: pb::ParticipantRole::Reviewer as i32,
            verdict: pb::ReviewVerdict::Approved as i32,
            verdict_on: Some(date("2024-05-06")),
        },
        pb::RecordParticipant {
            assignee: Some(pb::record_participant::Assignee::Team(pb::TeamRef {
                id: Some(id("core")),
            })),
            role: pb::ParticipantRole::Informed as i32,
            ..Default::default()
        },
    ];
    let Some(pb::entity::Kind::Decision(decision)) = &mut entity.kind else {
        unreachable!()
    };
    decision.metadata = vec![prost_types::Any {
        type_url: RECORD.into(),
        value: pb::RecordAnnotation {
            log: Some(log_name("platform")),
            record_id: Some(pb::RecordId {
                value: "0001".into(),
            }),
            participants: participants.clone(),
            ..Default::default()
        }
        .encode_to_vec(),
    }];
    fx.put(entity).await;
    fx.record(&spec("r2", "platform", "0002")).await;

    let listed = fx
        .list_records(query("platform"), READER, None)
        .await
        .unwrap();
    assert_eq!(listed.records.len(), 2);
    assert_eq!(
        assignees(&listed.records[0].decision_makers),
        [person_maker("ana").assignee, team_maker("core").assignee]
    );
    assert_eq!(
        listed.records[0].profile.as_ref().unwrap().participants,
        participants
    );
    assert_eq!(
        listed.records[1].decision_makers,
        Vec::<pb::DecisionMaker>::new()
    );
    assert_eq!(
        listed.records[1].profile.as_ref().unwrap().participants,
        Vec::<pb::RecordParticipant>::new()
    );

    let detail = fx.get_record(NS, "platform", "0001", READER).await.unwrap();
    let record = detail.record.unwrap();
    assert_eq!(
        assignees(&record.decision_makers),
        [person_maker("ana").assignee, team_maker("core").assignee]
    );
    assert_eq!(record.profile.unwrap().participants, participants);

    let by_maker = api::ListDecisionRecordsRequest {
        decision_maker: Some(team_selector("core")),
        ..query("platform")
    };
    assert_eq!(ids_for(&mut fx, by_maker).await, ["0001"]);
    let by_reviewer = api::ListDecisionRecordsRequest {
        decision_maker: Some(person_selector("bo")),
        ..query("platform")
    };
    assert!(
        ids_for(&mut fx, by_reviewer).await.is_empty(),
        "a reviewer is not a decision maker"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_document_version_neither_refreshes_nor_stales_the_pin() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.put(document_in(id("doc"), "# One\n")).await;
    let mut pinned = spec("pinned", "platform", "0001");
    pinned.source = Some((id("doc"), digest_of("# One\n")));
    fx.record(&pinned).await;
    fx.put(document_in(id_in(NS, "doc", 2), "# Two\n")).await;
    let record = fx.get_record(NS, "platform", "0001", READER).await.unwrap();
    assert_eq!(
        record.record.unwrap().source_state,
        api::SourceState::Current as i32
    );
    // The Document in the response is the exact pinned version.
    let Some(pb::entity::Kind::Document(document)) = record.source_document.unwrap().kind else {
        panic!("document")
    };
    assert_eq!(document.id.unwrap().version, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn pagination_walks_every_record_once_and_tokens_are_bound() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    for index in 1..=5 {
        fx.record(&spec(
            &format!("p{index}"),
            "platform",
            &format!("{index:04}"),
        ))
        .await;
    }
    let page = |token: &str, size: u32| api::ListDecisionRecordsRequest {
        page_size: size,
        page_token: token.into(),
        ..query("platform")
    };
    let first = fx.list_records(page("", 2), READER, None).await.unwrap();
    assert_eq!(record_ids(&first), ["0001", "0002"]);
    assert_ne!(first.next_page_token, "");
    let second = fx
        .list_records(page(&first.next_page_token, 2), READER, None)
        .await
        .unwrap();
    assert_eq!(record_ids(&second), ["0003", "0004"]);
    let third = fx
        .list_records(page(&second.next_page_token, 2), READER, None)
        .await
        .unwrap();
    assert_eq!(record_ids(&third), ["0005"]);
    assert_eq!(third.next_page_token, "");

    // A token is bound to its filters.
    let foreign = api::ListDecisionRecordsRequest {
        status: pb::DecisionStatus::Proposed as i32,
        ..page(&first.next_page_token, 2)
    };
    let refused = fx.list_records(foreign, READER, None).await.unwrap_err();
    assert_eq!(refused.code(), Code::InvalidArgument, "{refused}");
    // ... to its caller.
    let refused = fx
        .list_records(page(&first.next_page_token, 2), ADMIN, None)
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Code::InvalidArgument, "{refused}");
    // ... to its log.
    let refused = fx
        .list_records(
            api::ListDecisionRecordsRequest {
                page_token: first.next_page_token.clone(),
                page_size: 2,
                ..query("other")
            },
            READER,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Code::InvalidArgument, "{refused}");
    // ... and to the checked revision, so a changed log refuses it.
    fx.record(&spec("p6", "platform", "0006")).await;
    let stale = fx
        .list_records(page(&first.next_page_token, 2), READER, None)
        .await
        .unwrap_err();
    assert_eq!(stale.code(), Code::InvalidArgument, "{stale}");
    assert!(stale.message().contains("stale"), "{stale}");
    for garbage in ["not base64 !!", "e30", &"A".repeat(5000)] {
        let refused = fx
            .list_records(page(garbage, 2), READER, None)
            .await
            .unwrap_err();
        assert_eq!(
            refused.code(),
            Code::InvalidArgument,
            "{garbage}: {refused}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_filtered_page_does_not_depend_on_which_page_is_asked_for() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.put(document_in(id("doc"), "# Doc\n")).await;
    for index in 1..=4 {
        let mut value = spec(&format!("f{index}"), "platform", &format!("{index:04}"));
        if index % 2 == 0 {
            value.source = Some((id("doc"), digest_of("# Doc\n")));
        }
        fx.record(&value).await;
    }
    let body = api::ListDecisionRecordsRequest {
        source_state: api::SourceState::Current as i32,
        page_size: 1,
        ..query("platform")
    };
    let first = fx.list_records(body.clone(), READER, None).await.unwrap();
    assert_eq!(record_ids(&first), ["0002"]);
    let second = fx
        .list_records(
            api::ListDecisionRecordsRequest {
                page_token: first.next_page_token,
                ..body
            },
            READER,
            None,
        )
        .await
        .unwrap();
    assert_eq!(record_ids(&second), ["0004"]);
    assert_eq!(second.next_page_token, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn detail_returns_the_decision_etag_source_and_every_neighbor_relation() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.put(document_in(id("doc"), "# Doc\n")).await;
    let mut amended = spec("amended", "platform", "0003");
    amended.status = pb::DecisionStatus::Accepted;
    fx.record(&amended).await;
    let mut replacement = spec("replacement", "platform", "0006");
    replacement.status = pb::DecisionStatus::Accepted;
    fx.record(&replacement).await;
    let mut subject_record = spec("subject-record", "platform", "0005");
    subject_record.status = pb::DecisionStatus::Superseded;
    subject_record.replaced_by = Some(id("replacement"));
    subject_record.amends = vec![id("amended")];
    subject_record.source = Some((id("doc"), digest_of("# Doc\n")));
    let stored = fx.record(&subject_record).await;
    let mut predecessor = spec("predecessor", "platform", "0004");
    predecessor.status = pb::DecisionStatus::Superseded;
    predecessor.replaced_by = Some(id("subject-record"));
    fx.record(&predecessor).await;
    let mut amender = spec("amender", "platform", "0007");
    amender.amends = vec![id("subject-record")];
    fx.record(&amender).await;

    let detail = fx.get_record(NS, "platform", "0005", READER).await.unwrap();
    assert!(!detail.incomplete && detail.failures.is_empty());
    assert!(detail.scope.is_some());
    assert_eq!(detail.etag, stored.etag);
    let record = detail.record.unwrap();
    assert_eq!(record.source_state, api::SourceState::Current as i32);
    assert_eq!(record.decision.unwrap().id.unwrap(), id("subject-record"));
    assert_eq!(detail.decision.unwrap(), stored.entity.unwrap());
    assert!(detail.source_document.is_some());
    let neighbors: Vec<_> = detail
        .neighbors
        .iter()
        .map(|neighbor| {
            (
                neighbor.relation,
                neighbor
                    .decision
                    .as_ref()
                    .unwrap()
                    .id
                    .as_ref()
                    .unwrap()
                    .slug
                    .clone(),
                neighbor.state,
                neighbor
                    .profile
                    .as_ref()
                    .map(|profile| profile.record_id.as_ref().unwrap().value.clone()),
            )
        })
        .collect();
    let resolved = pb::CatalogResolutionState::Resolved as i32;
    assert_eq!(
        neighbors,
        [
            (
                api::DecisionRecordRelation::ReplacedBy as i32,
                "replacement".to_owned(),
                resolved,
                Some("0006".to_owned())
            ),
            (
                api::DecisionRecordRelation::Replaces as i32,
                "predecessor".to_owned(),
                resolved,
                Some("0004".to_owned())
            ),
            (
                api::DecisionRecordRelation::Amends as i32,
                "amended".to_owned(),
                resolved,
                Some("0003".to_owned())
            ),
            (
                api::DecisionRecordRelation::AmendedBy as i32,
                "amender".to_owned(),
                resolved,
                Some("0007".to_owned())
            ),
        ]
    );
    assert!(detail
        .neighbors
        .iter()
        .all(|neighbor| !neighbor.owner_uid.is_empty() && neighbor.title.is_some()));

    // A record with no source carries no Document.
    let bare = fx.get_record(NS, "platform", "0003", READER).await.unwrap();
    assert_eq!(
        bare.record.unwrap().source_state,
        api::SourceState::Undeclared as i32
    );
    assert!(bare.source_document.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stale_source_still_returns_the_document_it_is_pinned_to() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.put(document_in(id("doc"), "# Doc\n")).await;
    let mut value = spec("stale", "platform", "0001");
    value.source = Some((id("doc"), "b".repeat(64)));
    fx.record(&value).await;
    let detail = fx.get_record(NS, "platform", "0001", READER).await.unwrap();
    assert_eq!(
        detail.record.unwrap().source_state,
        api::SourceState::Stale as i32
    );
    assert!(detail.source_document.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn detail_is_not_found_for_absent_records_and_wrong_identity_parts() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&spec("one", "platform", "0001")).await;
    for (namespace, log, record) in [
        (NS, "platform", "0002"),
        (NS, "other", "0001"),
        ("elsewhere", "platform", "0001"),
        (NS, "platform", "0001 "),
    ] {
        let error = fx
            .get_record(namespace, log, record, READER)
            .await
            .unwrap_err();
        assert_eq!(error.code(), Code::NotFound, "{namespace}/{log}/{record}");
        assert_eq!(error.message(), "decision record not found");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn arguments_are_validated() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let invalid = |body: api::ListDecisionRecordsRequest| async move {
        let mut fx = fixture().await;
        fx.list_records(body, READER, None)
            .await
            .unwrap_err()
            .code()
    };
    let _ = invalid;
    let bodies = [
        api::ListDecisionRecordsRequest {
            namespace: String::new(),
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            log: None,
            ..query("platform")
        },
        query(""),
        query("a/b"),
        api::ListDecisionRecordsRequest {
            status: 99,
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            source_state: 99,
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            decided_from: Some(date("not a date")),
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            decided_to: Some(date("2024-13-45")),
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            decided_from: Some(date("2024-05-01")),
            decided_to: Some(date("2024-04-01")),
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            decision_maker: Some(api::DecisionMakerSelector { assignee: None }),
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            page_size: 501,
            ..query("platform")
        },
        api::ListDecisionRecordsRequest {
            namespace: "Not A Namespace".into(),
            ..query("platform")
        },
    ];
    for (index, body) in bodies.into_iter().enumerate() {
        let error = fx.list_records(body, READER, None).await.unwrap_err();
        assert_eq!(error.code(), Code::InvalidArgument, "case {index}: {error}");
    }
    let error = fx
        .list_logs(&["Not A Namespace"], READER)
        .await
        .unwrap_err();
    assert_eq!(error.code(), Code::InvalidArgument, "{error}");
    for (namespace, log, record) in [("", "platform", "1"), (NS, "", "1"), (NS, "platform", "")] {
        let error = fx
            .get_record(namespace, log, record, READER)
            .await
            .unwrap_err();
        assert_eq!(error.code(), Code::InvalidArgument, "{error}");
    }
    let error = fx
        .logs
        .get_decision_record(request(
            api::GetDecisionRecordRequest {
                namespace: NS.into(),
                log: Some(log_name("platform")),
                record_id: None,
            },
            READER,
            None,
        ))
        .await
        .unwrap_err();
    assert_eq!(error.code(), Code::InvalidArgument);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreadable_profile_makes_the_answer_incomplete_never_a_verified_empty_log() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&spec("good", "platform", "0001")).await;
    // Admission refuses a profile with no identity, so write one the way a
    // damaged store would hold it.
    let mut damaged = build(&spec("damaged", "platform", "0002"), 1);
    if let Some(pb::entity::Kind::Decision(decision)) = &mut damaged.kind {
        decision.metadata = vec![prost_types::Any {
            type_url: RECORD.into(),
            value: Vec::new(),
        }];
    }
    fx.store
        .create(pb::EntityKind::Decision, &damaged, WriteContext::baseline())
        .await
        .unwrap();

    let logs = fx.list_logs(&[], READER).await.unwrap();
    assert!(logs.incomplete);
    assert_eq!(logs.failures.len(), 1);
    assert_eq!(logs.failures[0].code, Code::DataLoss as i32);
    assert_eq!(logs.logs.len(), 1);
    assert_eq!(logs.logs[0].record_count, 1);

    let records = fx
        .list_records(query("platform"), READER, None)
        .await
        .unwrap();
    assert!(records.incomplete);
    assert_eq!(record_ids(&records), ["0001"]);

    // Absence cannot be verified while the namespace holds an unreadable
    // profile that could be the record.
    let error = fx
        .get_record(NS, "platform", "0002", READER)
        .await
        .unwrap_err();
    assert_eq!(error.code(), Code::DataLoss, "{error}");
    let found = fx.get_record(NS, "platform", "0001", READER).await.unwrap();
    assert!(found.incomplete);
}

#[tokio::test(flavor = "multi_thread")]
async fn work_beyond_the_catalog_budget_is_refused_never_truncated() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&spec("small", "platform", "0001")).await;
    // Eleven Decisions of a thousand subject occurrences each exceed the
    // ten thousand occurrence work budget. The store path bypasses admission,
    // which bounds a single write far below this.
    for index in 0..11 {
        let mut heavy = build(
            &spec(&format!("heavy-{index}"), "heavy", &format!("{index:04}")),
            1,
        );
        if let Some(pb::entity::Kind::Decision(decision)) = &mut heavy.kind {
            let one = decision.subjects[0].clone();
            decision.subjects = vec![one; 1_000];
        }
        fx.store
            .create(pb::EntityKind::Decision, &heavy, WriteContext::baseline())
            .await
            .unwrap();
    }
    for error in [
        fx.list_logs(&[], READER).await.unwrap_err(),
        fx.list_records(query("platform"), READER, None)
            .await
            .unwrap_err(),
        fx.get_record(NS, "platform", "0001", READER)
            .await
            .unwrap_err(),
    ] {
        assert_eq!(error.code(), Code::ResourceExhausted, "{error}");
        assert_eq!(error.message(), "catalog work budget exceeded");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn output_beyond_the_catalog_budget_is_refused_never_truncated() {
    // A log report charges one output per log and one per visited Decision,
    // so 2,048 Decisions in 2,048 logs spend the 4,096 budget exactly.
    const LOGS: usize = 2_048;
    let mut fx = fixture().await;
    fx.seed(NS).await;
    let seed = |slug: String, log: &str, record: &str| {
        let mut one = build(&spec(&slug, "unused", record), 1);
        if let Some(pb::entity::Kind::Decision(decision)) = &mut one.kind {
            decision.metadata = vec![profile(log, record, None)];
        }
        one
    };
    for index in 0..LOGS {
        fx.store
            .create(
                pb::EntityKind::Decision,
                &seed(format!("log-{index}"), &format!("log-{index}"), "0001"),
                WriteContext::baseline(),
            )
            .await
            .unwrap();
    }
    let within = fx.list_logs(&[], READER).await.unwrap();
    assert_eq!(within.logs.len(), LOGS);
    assert!(!within.incomplete);

    fx.store
        .create(
            pb::EntityKind::Decision,
            &seed("extra".into(), "log-0", "0002"),
            WriteContext::baseline(),
        )
        .await
        .unwrap();
    let error = fx.list_logs(&[], READER).await.unwrap_err();
    assert_eq!(error.code(), Code::ResourceExhausted, "{error}");
    assert_eq!(error.message(), "catalog output budget exceeded");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_branch_header_selects_the_branch_view_and_unknown_branches_are_refused() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&spec("trunk", "platform", "0001")).await;
    fx.events
        .create_branch(request(
            pb::CreateBranchRequest {
                name: "draft".into(),
                ..Default::default()
            },
            ADMIN,
            None,
        ))
        .await
        .unwrap();
    fx.try_put(
        build(&spec("drafted", "platform", "0002"), 1),
        Some("draft"),
    )
    .await
    .unwrap();
    let on_branch = fx
        .list_records(query("platform"), READER, Some("draft"))
        .await
        .unwrap();
    assert_eq!(record_ids(&on_branch), ["0001", "0002"]);
    assert_eq!(ids_for(&mut fx, query("platform")).await, ["0001"]);
    let error = fx
        .list_records(query("platform"), READER, Some("nowhere"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), Code::NotFound, "{error}");
}

struct Pair {
    visible: String,
    private: String,
}

async fn register_pair(fx: &mut Fixture) -> Pair {
    let mut registered = Vec::new();
    for (name, parent) in [("log-visible", "visible"), ("log-private", "hidden")] {
        registered.push(
            fx.events
                .register_namespace(request(
                    pb::RegisterNamespaceRequest {
                        name: name.into(),
                        parent: parent.into(),
                    },
                    ADMIN,
                    None,
                ))
                .await
                .unwrap()
                .into_inner()
                .namespace
                .unwrap()
                .id,
        );
    }
    let private = registered.pop().unwrap();
    let visible = registered.pop().unwrap();
    fx.seed(&visible).await;
    fx.seed(&private).await;
    Pair { visible, private }
}

fn leak(text: &str, hidden: &[&str]) {
    for value in hidden {
        assert!(!text.contains(value), "{text} leaks {value}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restricted_caller_sees_only_its_own_namespaces() {
    let mut fx = fixture().await;
    let pair = register_pair(&mut fx).await;
    let mut visible = spec("seen", "platform", "0001");
    visible.namespace = Box::leak(pair.visible.clone().into_boxed_str());
    fx.record(&visible).await;
    let mut private = spec("unseen", "secret-log", "0001");
    private.namespace = Box::leak(pair.private.clone().into_boxed_str());
    fx.record(&private).await;

    let everything = fx.list_logs(&[], ADMIN).await.unwrap();
    assert_eq!(everything.logs.len(), 2);
    let restricted = fx.list_logs(&[], LIMITED).await.unwrap();
    assert!(!restricted.incomplete);
    assert_eq!(restricted.logs.len(), 1);
    assert_eq!(restricted.logs[0].namespace, pair.visible);

    // Naming a hidden namespace reads as a namespace that does not exist.
    let hidden = fx.list_logs(&[&pair.private], LIMITED).await.unwrap_err();
    assert_eq!(hidden.code(), Code::NotFound, "{hidden}");
    let records = fx
        .list_records(
            api::ListDecisionRecordsRequest {
                namespace: pair.private.clone(),
                ..query("secret-log")
            },
            LIMITED,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(records.code(), Code::NotFound, "{records}");
    // A hidden record and an absent record answer identically.
    let hidden = fx
        .get_record(&pair.private, "secret-log", "0001", LIMITED)
        .await
        .unwrap_err();
    let absent = fx
        .get_record(&pair.private, "secret-log", "9999", LIMITED)
        .await
        .unwrap_err();
    let elsewhere = fx
        .get_record("never-registered", "secret-log", "0001", LIMITED)
        .await
        .unwrap_err();
    for error in [&hidden, &absent, &elsewhere] {
        assert_eq!(error.code(), Code::NotFound);
        assert_eq!(error.message(), "decision record not found");
    }
    leak(hidden.message(), &[&pair.private, "secret-log"]);
    // The unrestricted view still has the record.
    assert!(fx
        .get_record(&pair.private, "secret-log", "0001", ADMIN)
        .await
        .is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn hidden_sources_and_neighbors_are_unavailable_without_leaking() {
    let mut fx = fixture().await;
    let pair = register_pair(&mut fx).await;
    let visible_ns: &'static str = Box::leak(pair.visible.clone().into_boxed_str());
    let private_ns: &'static str = Box::leak(pair.private.clone().into_boxed_str());
    let hidden_doc = id_in(private_ns, "hidden-doc", 1);
    fx.put(document_in(hidden_doc.clone(), "# Hidden\n")).await;
    let mut target = spec("target", "secret-log", "0001");
    target.namespace = private_ns;
    fx.record(&target).await;
    let mut referrer = spec("referrer", "secret-log", "0002");
    referrer.namespace = private_ns;
    referrer.amends = vec![id_in(visible_ns, "visible-record", 1)];
    let mut home = spec("visible-record", "platform", "0001");
    home.namespace = visible_ns;
    home.source = Some((hidden_doc.clone(), digest_of("# Hidden\n")));
    home.amends = vec![id_in(private_ns, "target", 1)];
    fx.record(&home).await;
    // The private Decision names the visible one, so it is an incoming edge
    // the restricted caller must never see.
    fx.record(&referrer).await;

    let full = fx
        .get_record(visible_ns, "platform", "0001", ADMIN)
        .await
        .unwrap();
    assert_eq!(
        full.record.unwrap().source_state,
        api::SourceState::Current as i32
    );
    assert!(full.source_document.is_some());
    assert_eq!(full.neighbors.len(), 2);

    let restricted = fx
        .get_record(visible_ns, "platform", "0001", LIMITED)
        .await
        .unwrap();
    assert_eq!(
        restricted.record.as_ref().unwrap().source_state,
        api::SourceState::Unavailable as i32
    );
    assert!(restricted.source_document.is_none());
    assert_eq!(restricted.neighbors.len(), 1);
    let neighbor = &restricted.neighbors[0];
    assert_eq!(
        neighbor.relation,
        api::DecisionRecordRelation::Amends as i32
    );
    assert_eq!(
        neighbor.state,
        pb::CatalogResolutionState::Unavailable as i32
    );
    assert!(
        neighbor.owner_uid.is_empty() && neighbor.title.is_none() && neighbor.profile.is_none()
    );
    assert_eq!(neighbor.status, pb::DecisionStatus::Unspecified as i32);
    leak(
        &format!("{restricted:?}"),
        &["Hidden", "secret-log", "Decision 0002"],
    );

    let listed = fx
        .list_records(
            api::ListDecisionRecordsRequest {
                namespace: visible_ns.into(),
                ..query("platform")
            },
            LIMITED,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        listed.records[0].source_state,
        api::SourceState::Unavailable as i32
    );
    let filtered = fx
        .list_records(
            api::ListDecisionRecordsRequest {
                namespace: visible_ns.into(),
                source_state: api::SourceState::Unavailable as i32,
                ..query("platform")
            },
            LIMITED,
            None,
        )
        .await
        .unwrap();
    assert_eq!(filtered.records.len(), 1);
    // The same record is current for a caller that can read the Document.
    let open = fx
        .list_records(
            api::ListDecisionRecordsRequest {
                namespace: visible_ns.into(),
                source_state: api::SourceState::Current as i32,
                ..query("platform")
            },
            ADMIN,
            None,
        )
        .await
        .unwrap();
    assert_eq!(open.records.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn authentication_and_roles_gate_every_decision_log_rpc() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&spec("one", "platform", "0001")).await;

    // No credential and an unknown credential never reach the handler.
    let logs = |token: Option<&str>| {
        let mut req = Request::new(api::ListDecisionLogsRequest::default());
        if let Some(token) = token {
            req.metadata_mut()
                .insert("authorization", format!("Bearer {token}").parse().unwrap());
        }
        req
    };
    for token in [None, Some("not-a-token")] {
        let mut client = Logs::connect(fx.address.clone()).await.unwrap();
        assert_eq!(
            client
                .list_decision_logs(logs(token))
                .await
                .unwrap_err()
                .code(),
            Code::Unauthenticated
        );
        let mut req = Request::new(query("platform"));
        if let Some(token) = token {
            req.metadata_mut()
                .insert("authorization", format!("Bearer {token}").parse().unwrap());
        }
        assert_eq!(
            client.list_decision_records(req).await.unwrap_err().code(),
            Code::Unauthenticated
        );
        let mut req = Request::new(api::GetDecisionRecordRequest {
            namespace: NS.into(),
            log: Some(log_name("platform")),
            record_id: Some(pb::RecordId {
                value: "0001".into(),
            }),
        });
        if let Some(token) = token {
            req.metadata_mut()
                .insert("authorization", format!("Bearer {token}").parse().unwrap());
        }
        assert_eq!(
            client.get_decision_record(req).await.unwrap_err().code(),
            Code::Unauthenticated
        );
        let mut req = Request::new(history_of("0001", None));
        if let Some(token) = token {
            req.metadata_mut()
                .insert("authorization", format!("Bearer {token}").parse().unwrap());
        }
        assert_eq!(
            client
                .list_decision_revisions(req)
                .await
                .unwrap_err()
                .code(),
            Code::Unauthenticated
        );
    }
    // Read permission is the same Reader role the Decision queries need, so
    // every role that can read can call these.
    for token in [READER, LIMITED, ADMIN] {
        assert!(fx.list_logs(&[], token).await.is_ok(), "{token}");
    }
    // The same token is refused by the existing Decision queries exactly when
    // it is refused here: both are Reader RPCs.
    let mut client = Events::connect(fx.address.clone()).await.unwrap();
    assert_eq!(
        client
            .list_subject_decisions(Request::new(pb::ListSubjectDecisionsRequest::default()))
            .await
            .unwrap_err()
            .code(),
        Code::Unauthenticated
    );
}

/// `Role` has no variant below `Reader`, so the lowest caller the layer can
/// meet is one that carries no role at all: a connection that never passed
/// the credential check and so holds no principal. The real `AuthzLayer` must
/// refuse it on every decision log RPC rather than trusting the layer in
/// front of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_caller_without_any_role_is_refused_on_every_decision_log_rpc() {
    let mut fx = fixture().await;
    fx.seed(NS).await;
    fx.record(&spec("one", "platform", "0001")).await;

    let service = Arc::new(
        AtlasServiceImpl::try_new(fx.store.clone(), ServerMetrics::default())
            .unwrap()
            .with_snapshot_cap(0),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let guarded = tower::ServiceBuilder::new()
        .layer(AuthzLayer)
        .service(DecisionLogServiceServer::from_arc(service));
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(guarded)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    let mut client = Logs::connect(address).await.unwrap();
    let refused = [
        client
            .list_decision_logs(Request::new(api::ListDecisionLogsRequest::default()))
            .await
            .unwrap_err(),
        client
            .list_decision_records(Request::new(query("platform")))
            .await
            .unwrap_err(),
        client
            .get_decision_record(Request::new(api::GetDecisionRecordRequest {
                namespace: NS.into(),
                log: Some(log_name("platform")),
                record_id: Some(pb::RecordId {
                    value: "0001".into(),
                }),
            }))
            .await
            .unwrap_err(),
        client
            .list_decision_revisions(Request::new(history_of("0001", None)))
            .await
            .unwrap_err(),
    ];
    for error in refused {
        assert_eq!(error.code(), Code::PermissionDenied, "{error}");
        assert_eq!(error.message(), "caller role insufficient for this RPC");
    }
    assert!(fx.list_logs(&[], READER).await.is_ok());
}
