mod response;

use std::time::Duration;

use serde_json::Value;
use tonic::{
    metadata::MetadataValue,
    transport::{Channel, Endpoint},
    Request, Status,
};
use trogon_atlas_proto::{
    atlas_service_client::AtlasServiceClient, GetEntityRequest, GetEventModelProjectionRequest,
    GetServerInfoRequest, GetTypeLibraryDescriptorSetRequest, ListChangesRequest,
    ListEntitiesRequest,
};

use crate::api::Reads;

const MESSAGE_LIMIT: usize = 36 * 1024 * 1024;

#[derive(Clone)]
pub(crate) struct Upstream {
    pub(crate) channel: Channel,
    pub(crate) deadline: Duration,
    request_id: Option<String>,
}

impl Upstream {
    pub(crate) fn new(endpoint: &str, deadline: Duration) -> anyhow::Result<Self> {
        let endpoint = if endpoint.contains("://") {
            endpoint.to_owned()
        } else {
            format!("http://{endpoint}")
        };
        let endpoint = Endpoint::new(endpoint)?;
        anyhow::ensure!(
            matches!(endpoint.uri().scheme_str(), Some("http" | "https"))
                && endpoint.uri().host().is_some(),
            "invalid Atlas endpoint"
        );
        Ok(Self {
            channel: endpoint.timeout(deadline).connect_lazy(),
            deadline,
            request_id: None,
        })
    }

    pub(crate) fn with_request_id(&self, id: &str) -> Self {
        Self {
            request_id: Some(id.to_owned()),
            ..self.clone()
        }
    }

    // Endpoint timeouts stop at the response headers. The generated unary
    // future also waits for the message and the final gRPC status.
    async fn unary<I, O>(
        &self,
        method: impl AsyncFnOnce(
            &mut AtlasServiceClient<Channel>,
            Request<I>,
        ) -> Result<tonic::Response<O>, Status>,
        request: Request<I>,
    ) -> Result<O, Status> {
        let mut client =
            AtlasServiceClient::new(self.channel.clone()).max_decoding_message_size(MESSAGE_LIMIT);
        tokio::time::timeout(self.deadline, method(&mut client, request))
            .await
            .map_err(|_| Status::deadline_exceeded("Atlas request timed out"))?
            .map(tonic::Response::into_inner)
    }

    pub(crate) fn request<T>(
        &self,
        message: T,
        token: Option<&str>,
        branch: Option<&str>,
    ) -> Result<Request<T>, Status> {
        let mut request = Request::new(message);
        request.set_timeout(self.deadline);
        if let Some(token) = token {
            let mut authorization = MetadataValue::try_from(format!("Bearer {token}"))
                .map_err(|_| Status::unauthenticated("invalid credential"))?;
            authorization.set_sensitive(true);
            request
                .metadata_mut()
                .insert("authorization", authorization);
        }
        for (key, value) in [
            ("x-request-id", self.request_id.as_deref()),
            ("x-trogon-atlas-branch", branch),
        ] {
            if let Some(value) = value {
                request.metadata_mut().insert(
                    key,
                    MetadataValue::try_from(value)
                        .map_err(|_| Status::invalid_argument("invalid request metadata"))?,
                );
            }
        }

        Ok(request)
    }

    pub(crate) async fn info(&self, token: Option<&str>) -> Result<(), Status> {
        self.unary(
            AtlasServiceClient::get_server_info,
            self.request(GetServerInfoRequest {}, token, None)?,
        )
        .await?;
        Ok(())
    }
}

impl Reads {
    fn request<T>(&self, message: T) -> Result<Request<T>, Status> {
        self.upstream
            .request(message, self.token.as_deref(), self.branch.as_deref())
    }

    pub(crate) async fn server_info(&self) -> Result<Value, Status> {
        let reply = self
            .upstream
            .unary(
                AtlasServiceClient::get_server_info,
                self.request(GetServerInfoRequest {})?,
            )
            .await?;
        response::view("GetServerInfoResponse", &reply)
    }

    pub(crate) async fn changes(&self, cursor: &str) -> Result<Value, Status> {
        let reply = self
            .upstream
            .unary(
                AtlasServiceClient::list_changes,
                self.request(ListChangesRequest {
                    since_token: cursor.to_owned(),
                    page_size: 100,
                    ..Default::default()
                })?,
            )
            .await?;
        response::view("ListChangesResponse", &reply)
    }

    pub(crate) async fn messages(&self, namespace: &str) -> Result<Value, Status> {
        let mut reply = self
            .upstream
            .unary(
                AtlasServiceClient::get_type_library_descriptor_set,
                self.request(GetTypeLibraryDescriptorSetRequest {
                    namespace: namespace.to_owned(),
                })?,
            )
            .await?;
        reply.file_descriptor_set.clear();
        let mut data = response::view("GetTypeLibraryDescriptorSetResponse", &reply)?;
        Ok(
            serde_json::json!({"messages":data["messages"].as_array_mut().map(std::mem::take).unwrap_or_default()}),
        )
    }

    pub(crate) async fn entities(&self, request: ListEntitiesRequest) -> Result<Value, Status> {
        let reply = self
            .upstream
            .unary(AtlasServiceClient::list_entities, self.request(request)?)
            .await?;
        response::view("ListEntitiesResponse", &reply)
    }

    pub(crate) async fn entity(&self, request: GetEntityRequest) -> Result<Value, Status> {
        let reply = self
            .upstream
            .unary(AtlasServiceClient::get_entity, self.request(request)?)
            .await?;
        response::view("GetEntityResponse", &reply)
    }

    pub(crate) async fn projection(
        &self,
        request: GetEventModelProjectionRequest,
    ) -> Result<Value, Status> {
        let reply = self
            .upstream
            .unary(
                AtlasServiceClient::get_event_model_projection,
                self.request(request)?,
            )
            .await?;
        response::view("GetEventModelProjectionResponse", &reply)
    }
}

#[cfg(test)]
mod tests;
