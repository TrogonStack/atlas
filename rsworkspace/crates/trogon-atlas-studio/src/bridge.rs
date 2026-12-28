mod codec;
mod response;
mod routes;
mod validation;

use std::{collections::HashMap, sync::LazyLock, time::Duration};

use prost_reflect::{DescriptorPool, DynamicMessage, MethodDescriptor};
use serde_json::Value;
use tonic::{
    client::Grpc,
    metadata::MetadataValue,
    transport::{Channel, Endpoint},
    Request, Status,
};
use trogon_atlas_proto::{canonical, FILE_DESCRIPTOR_SET};
pub(crate) use validation::{query, validate_vocabulary};

const MESSAGE_LIMIT: usize = 36 * 1024 * 1024;

type Methods = HashMap<&'static str, MethodDescriptor>;

static METHODS: LazyLock<Result<Methods, &'static str>> = LazyLock::new(|| {
    let pool =
        DescriptorPool::decode(FILE_DESCRIPTOR_SET).map_err(|_| "invalid Atlas descriptors")?;
    let atlas = pool
        .get_service_by_name("trogonatlas.api.v1alpha1.AtlasService")
        .ok_or("missing Atlas service")?;
    let decisions = pool
        .get_service_by_name("trogonatlas.api.adr.v1alpha1.DecisionLogService")
        .ok_or("missing decision log service")?;
    let mut methods = HashMap::new();
    let direct = routes::READS.iter().map(|name| ("", "", *name));
    for (family, _, name) in routes::QUERIES.iter().copied().chain(direct) {
        let service = if family == "decision-log" {
            &decisions
        } else {
            &atlas
        };
        let mut rpc = name.to_owned();
        rpc[..1].make_ascii_uppercase();
        let descriptor = service
            .methods()
            .find(|m| m.name() == rpc && !m.is_client_streaming() && !m.is_server_streaming())
            .ok_or("Studio read missing from Atlas descriptors")?;
        methods.insert(name, descriptor);
    }
    Ok(methods)
});

fn read(name: &str) -> Result<&'static MethodDescriptor, Status> {
    METHODS
        .as_ref()
        .map_err(|e| Status::internal(*e))?
        .get(name)
        .ok_or_else(|| Status::permission_denied("Studio is read-only"))
}

pub(crate) fn kind(raw: &str) -> Option<i32> {
    canonical::parse_kind(raw)
        .map(|k| k as i32)
        .filter(|k| *k > 0)
}

#[derive(Clone)]
pub(crate) struct Bridge {
    channel: Channel,
    deadline: Duration,
    request_id: Option<String>,
}

impl Bridge {
    pub(crate) fn new(endpoint: &str, deadline: Duration) -> anyhow::Result<Self> {
        METHODS.as_ref().map_err(|e| anyhow::anyhow!(*e))?;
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
            channel: endpoint.connect_lazy(),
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

    pub(crate) async fn call(
        &self,
        method: &str,
        request: Value,
        token: Option<&str>,
        branch: Option<&str>,
    ) -> Result<Value, Status> {
        let rpc = read(method)?;
        let message = DynamicMessage::deserialize(rpc.input(), request)
            .map_err(|_| Status::invalid_argument("invalid Atlas request"))?;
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
        let path = format!("/{}/{}", rpc.parent_service().full_name(), rpc.name())
            .parse()
            .map_err(|_| Status::internal("invalid Atlas method"))?;
        let mut grpc = Grpc::new(self.channel.clone())
            .max_decoding_message_size(MESSAGE_LIMIT)
            .max_encoding_message_size(MESSAGE_LIMIT);
        let response = tokio::time::timeout(self.deadline, async {
            grpc.ready()
                .await
                .map_err(|_| Status::unavailable("Atlas connection unavailable"))?;
            grpc.unary(request, path, codec::DynamicCodec(rpc.output()))
                .await
        })
        .await
        .map_err(|_| Status::deadline_exceeded("Atlas request timed out"))??;
        let mut payload = response.into_inner();
        if method == "getTypeLibraryDescriptorSet" {
            payload.clear_field_by_name("file_descriptor_set");
        }
        response::json(&payload, method == "exploreVocabularies")
    }
}

#[cfg(test)]
mod tests;
