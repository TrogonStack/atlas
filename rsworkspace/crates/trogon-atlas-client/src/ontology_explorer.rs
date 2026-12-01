use anyhow::{Context, Result};
use trogon_atlas_proto as pb;

use crate::{
    client::Client,
    compat::{self, Capability, CompatibilityError},
};

pub async fn explore(
    client: &mut Client,
    request: pb::ExploreVocabulariesRequest,
) -> Result<pb::ExploreVocabulariesResponse> {
    let capability = Capability::ExploreVocabularies;
    if !compat::advertises(client, capability).await? {
        return Err(CompatibilityError::UnsupportedQuery(capability).into());
    }
    Ok(client
        .explore_vocabularies(request)
        .await
        .context("ExploreVocabularies failed")?
        .into_inner())
}

pub fn response_json(response: &pb::ExploreVocabulariesResponse) -> Result<serde_json::Value> {
    trogon_atlas_core::transcode::TranscodePool::builtin()?
        .message_json_value_with_defaults(
            "trogonatlas.api.eventmodel.v1alpha1.ExploreVocabulariesResponse",
            response,
        )
        .context("encode vocabulary explorer response")
}
