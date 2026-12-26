//! Decision log queries over the decision log service. Requests are the
//! proto3 JSON of the request message, so every surface builds them the same
//! way, and responses come back as the proto3 JSON of the response message.

use anyhow::{Context, Result};
use serde_json::Value;
use trogon_atlas_core::transcode::TranscodePool;
use trogon_atlas_proto::decision_log as pb;

use crate::{client::DecisionLogClient, failure::invalid_input};

const PACKAGE: &str = "trogonatlas.api.adr.v1alpha1";

pub fn parse_request<T: prost::Message + Default>(name: &str, json: &Value) -> Result<T> {
    TranscodePool::builtin()?
        .message_from_json_value(&format!("{PACKAGE}.{name}"), json)
        .map_err(|error| invalid_input(format!("invalid {name}: {error:#}")))
}

fn encode<M: prost::Message>(name: &str, response: &M) -> Result<Value> {
    TranscodePool::builtin()?
        .message_json_value(&format!("{PACKAGE}.{name}"), response)
        .with_context(|| format!("encode {name}"))
}

pub async fn list_decision_logs(
    client: &mut DecisionLogClient,
    request: pb::ListDecisionLogsRequest,
) -> Result<Value> {
    let response = client
        .list_decision_logs(request)
        .await
        .context("ListDecisionLogs failed")?
        .into_inner();
    encode("ListDecisionLogsResponse", &response)
}

pub async fn list_decision_records(
    client: &mut DecisionLogClient,
    request: pb::ListDecisionRecordsRequest,
) -> Result<Value> {
    let response = client
        .list_decision_records(request)
        .await
        .context("ListDecisionRecords failed")?
        .into_inner();
    encode("ListDecisionRecordsResponse", &response)
}

pub async fn get_decision_record(
    client: &mut DecisionLogClient,
    request: pb::GetDecisionRecordRequest,
) -> Result<Value> {
    let response = client
        .get_decision_record(request)
        .await
        .context("GetDecisionRecord failed")?
        .into_inner();
    encode("GetDecisionRecordResponse", &response)
}

pub async fn list_decision_revisions(
    client: &mut DecisionLogClient,
    request: pb::ListDecisionRevisionsRequest,
) -> Result<Value> {
    let response = client
        .list_decision_revisions(request)
        .await
        .context("ListDecisionRevisions failed")?
        .into_inner();
    encode("ListDecisionRevisionsResponse", &response)
}
