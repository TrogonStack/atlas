#![allow(clippy::unwrap_used)]

use std::convert::Infallible;

use serde_json::json;
use tonic::{body::Body, Code, Status};
use trogon_atlas_client::{
    client::{decision_log_client_for_transport, ConnectOptions, Transport},
    decision_log,
    failure::{Failure, FailureCategory},
};
use trogon_atlas_proto::decision_log as pb;

#[tokio::test]
async fn decision_log_queries_preserve_branch_auth_and_operational_failure_codes() {
    for (rpc, code) in [
        ("ListDecisionLogs", Code::Unavailable),
        ("ListDecisionRecords", Code::NotFound),
        ("GetDecisionRecord", Code::PermissionDenied),
        ("ListDecisionLogs", Code::ResourceExhausted),
        ("ListDecisionRecords", Code::InvalidArgument),
        ("GetDecisionRecord", Code::DeadlineExceeded),
        ("ListDecisionRevisions", Code::NotFound),
    ] {
        let transport = Transport::new(tower::service_fn(
            move |request: http::Request<Body>| async move {
                // The service is its own package, not a method of the data plane.
                assert_eq!(
                    request.uri().path(),
                    format!("/trogonatlas.api.adr.v1alpha1.DecisionLogService/{rpc}")
                );
                assert_eq!(request.headers()["x-trogon-atlas-branch"], "log-review");
                assert_eq!(request.headers()["authorization"], "Bearer test-token");
                assert!(request.headers().contains_key("x-request-id"));
                Ok::<_, Infallible>(Status::new(code, "query refused").into_http::<Body>())
            },
        ));
        let mut client = decision_log_client_for_transport(
            transport,
            Some("test-token"),
            &ConnectOptions {
                branch: Some("log-review".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let result = match rpc {
            "ListDecisionLogs" => {
                decision_log::list_decision_logs(
                    &mut client,
                    pb::ListDecisionLogsRequest::default(),
                )
                .await
            }
            "ListDecisionRecords" => {
                decision_log::list_decision_records(
                    &mut client,
                    pb::ListDecisionRecordsRequest::default(),
                )
                .await
            }
            "GetDecisionRecord" => {
                decision_log::get_decision_record(
                    &mut client,
                    pb::GetDecisionRecordRequest::default(),
                )
                .await
            }
            "ListDecisionRevisions" => {
                decision_log::list_decision_revisions(
                    &mut client,
                    pb::ListDecisionRevisionsRequest::default(),
                )
                .await
            }
            _ => unreachable!(),
        };
        let error = result.unwrap_err();
        assert_eq!(error.downcast_ref::<Status>().unwrap().code(), code);
        let category = match code {
            Code::NotFound => FailureCategory::NotFound,
            Code::PermissionDenied => FailureCategory::Unauthorized,
            Code::Unavailable | Code::DeadlineExceeded => FailureCategory::Unavailable,
            _ => FailureCategory::Validation,
        };
        assert_eq!(Failure::classify(&error).category, category);
    }
}

#[test]
fn requests_are_proto3_json_and_reject_unknown_fields() {
    let request: pb::ListDecisionRecordsRequest = decision_log::parse_request(
        "ListDecisionRecordsRequest",
        &json!({
            "namespace": "adr",
            "log": {"value": "platform"},
            "status": "DECISION_STATUS_ACCEPTED",
            "decidedFrom": {"value": "2024-01-01"},
            "pageSize": 10,
        }),
    )
    .unwrap();
    assert_eq!(request.namespace, "adr");
    assert_eq!(request.log.unwrap().value, "platform");
    assert_eq!(request.page_size, 10);
    assert_eq!(request.decided_from.unwrap().value, "2024-01-01");

    let logs: pb::ListDecisionLogsRequest =
        decision_log::parse_request("ListDecisionLogsRequest", &json!({})).unwrap();
    assert_eq!(logs.namespaces, Vec::<String>::new());

    let error = decision_log::parse_request::<pb::GetDecisionRecordRequest>(
        "GetDecisionRecordRequest",
        &json!({"namespace": "adr", "bogus": true}),
    )
    .unwrap_err();
    assert_eq!(
        Failure::classify(&error).category,
        FailureCategory::Validation
    );
}
