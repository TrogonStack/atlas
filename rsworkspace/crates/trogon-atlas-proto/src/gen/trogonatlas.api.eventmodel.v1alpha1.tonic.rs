// @generated
/// Generated client implementations.
pub mod event_model_service_client {
    #![allow(
        unused_variables,
        dead_code,
        missing_docs,
        clippy::wildcard_imports,
        clippy::let_unit_value,
    )]
    use tonic::codegen::*;
    use tonic::codegen::http::Uri;
    ///
    #[derive(Debug, Clone)]
    pub struct EventModelServiceClient<T> {
        inner: tonic::client::Grpc<T>,
    }
    impl EventModelServiceClient<tonic::transport::Channel> {
        /// Attempt to create a new client by connecting to a given endpoint.
        pub async fn connect<D>(dst: D) -> Result<Self, tonic::transport::Error>
        where
            D: TryInto<tonic::transport::Endpoint>,
            D::Error: Into<StdError>,
        {
            let conn = tonic::transport::Endpoint::new(dst)?.connect().await?;
            Ok(Self::new(conn))
        }
    }
    impl<T> EventModelServiceClient<T>
    where
        T: tonic::client::GrpcService<tonic::body::Body>,
        T::Error: Into<StdError>,
        T::ResponseBody: Body<Data = Bytes> + std::marker::Send + 'static,
        <T::ResponseBody as Body>::Error: Into<StdError> + std::marker::Send,
    {
        pub fn new(inner: T) -> Self {
            let inner = tonic::client::Grpc::new(inner);
            Self { inner }
        }
        pub fn with_origin(inner: T, origin: Uri) -> Self {
            let inner = tonic::client::Grpc::with_origin(inner, origin);
            Self { inner }
        }
        pub fn with_interceptor<F>(
            inner: T,
            interceptor: F,
        ) -> EventModelServiceClient<InterceptedService<T, F>>
        where
            F: tonic::service::Interceptor,
            T::ResponseBody: Default,
            T: tonic::codegen::Service<
                http::Request<tonic::body::Body>,
                Response = http::Response<
                    <T as tonic::client::GrpcService<tonic::body::Body>>::ResponseBody,
                >,
            >,
            <T as tonic::codegen::Service<
                http::Request<tonic::body::Body>,
            >>::Error: Into<StdError> + std::marker::Send + std::marker::Sync,
        {
            EventModelServiceClient::new(InterceptedService::new(inner, interceptor))
        }
        /// Compress requests with the given encoding.
        ///
        /// This requires the server to support it otherwise it might respond with an
        /// error.
        #[must_use]
        pub fn send_compressed(mut self, encoding: CompressionEncoding) -> Self {
            self.inner = self.inner.send_compressed(encoding);
            self
        }
        /// Enable decompressing responses.
        #[must_use]
        pub fn accept_compressed(mut self, encoding: CompressionEncoding) -> Self {
            self.inner = self.inner.accept_compressed(encoding);
            self
        }
        /// Limits the maximum size of a decoded message.
        ///
        /// Default: `4MB`
        #[must_use]
        pub fn max_decoding_message_size(mut self, limit: usize) -> Self {
            self.inner = self.inner.max_decoding_message_size(limit);
            self
        }
        /// Limits the maximum size of an encoded message.
        ///
        /// Default: `usize::MAX`
        #[must_use]
        pub fn max_encoding_message_size(mut self, limit: usize) -> Self {
            self.inner = self.inner.max_encoding_message_size(limit);
            self
        }
        ///
        pub async fn inspect_human_interaction(
            &mut self,
            request: impl tonic::IntoRequest<super::InspectHumanInteractionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectHumanInteractionResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectHumanInteraction",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "InspectHumanInteraction",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_artifact_storage_info(
            &mut self,
            request: impl tonic::IntoRequest<super::GetArtifactStorageInfoRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactStorageInfoResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifactStorageInfo",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetArtifactStorageInfo",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn begin_artifact_upload(
            &mut self,
            request: impl tonic::IntoRequest<super::BeginArtifactUploadRequest>,
        ) -> std::result::Result<
            tonic::Response<super::BeginArtifactUploadResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/BeginArtifactUpload",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "BeginArtifactUpload",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn upload_artifact_content(
            &mut self,
            request: impl tonic::IntoRequest<super::UploadArtifactContentRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UploadArtifactContentResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UploadArtifactContent",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "UploadArtifactContent",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn complete_artifact_upload(
            &mut self,
            request: impl tonic::IntoRequest<super::CompleteArtifactUploadRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CompleteArtifactUploadResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CompleteArtifactUpload",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CompleteArtifactUpload",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_artifact(
            &mut self,
            request: impl tonic::IntoRequest<super::GetArtifactRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifact",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetArtifact",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_artifact_download(
            &mut self,
            request: impl tonic::IntoRequest<super::GetArtifactDownloadRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactDownloadResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifactDownload",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetArtifactDownload",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_artifact_content(
            &mut self,
            request: impl tonic::IntoRequest<super::GetArtifactContentRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactContentResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifactContent",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetArtifactContent",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn create_source_registration(
            &mut self,
            request: impl tonic::IntoRequest<super::CreateSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CreateSourceRegistrationResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CreateSourceRegistration",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CreateSourceRegistration",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn update_source_registration(
            &mut self,
            request: impl tonic::IntoRequest<super::UpdateSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UpdateSourceRegistrationResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UpdateSourceRegistration",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "UpdateSourceRegistration",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_source_registration(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceRegistrationResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceRegistration",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSourceRegistration",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_source_registrations(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSourceRegistrationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRegistrationsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRegistrations",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSourceRegistrations",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn delete_source_registration(
            &mut self,
            request: impl tonic::IntoRequest<super::DeleteSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteSourceRegistrationResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteSourceRegistration",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DeleteSourceRegistration",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn accept_source_snapshot(
            &mut self,
            request: impl tonic::IntoRequest<super::AcceptSourceSnapshotRequest>,
        ) -> std::result::Result<
            tonic::Response<super::AcceptSourceSnapshotResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/AcceptSourceSnapshot",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "AcceptSourceSnapshot",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_source_snapshot(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSourceSnapshotRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceSnapshotResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceSnapshot",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSourceSnapshot",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_source_snapshots(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSourceSnapshotsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceSnapshotsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceSnapshots",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSourceSnapshots",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn create_source_mapping(
            &mut self,
            request: impl tonic::IntoRequest<super::CreateSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CreateSourceMappingResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CreateSourceMapping",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CreateSourceMapping",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn update_source_mapping(
            &mut self,
            request: impl tonic::IntoRequest<super::UpdateSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UpdateSourceMappingResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UpdateSourceMapping",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "UpdateSourceMapping",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_source_mapping(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceMappingResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceMapping",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSourceMapping",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_source_mappings(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSourceMappingsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceMappingsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceMappings",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSourceMappings",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn delete_source_mapping(
            &mut self,
            request: impl tonic::IntoRequest<super::DeleteSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteSourceMappingResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteSourceMapping",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DeleteSourceMapping",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_source_overlay(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSourceOverlayRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceOverlayResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceOverlay",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSourceOverlay",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn preview_source_run(
            &mut self,
            request: impl tonic::IntoRequest<super::PreviewSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::PreviewSourceRunResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/PreviewSourceRun",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "PreviewSourceRun",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn apply_source_run(
            &mut self,
            request: impl tonic::IntoRequest<super::ApplySourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ApplySourceRunResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ApplySourceRun",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ApplySourceRun",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn cancel_source_run(
            &mut self,
            request: impl tonic::IntoRequest<super::CancelSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CancelSourceRunResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CancelSourceRun",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CancelSourceRun",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_source_run(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceRunResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceRun",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSourceRun",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_source_runs(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSourceRunsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRunsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRuns",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSourceRuns",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn recover_source_run(
            &mut self,
            request: impl tonic::IntoRequest<super::RecoverSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RecoverSourceRunResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RecoverSourceRun",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "RecoverSourceRun",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_source_run_results(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSourceRunResultsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRunResultsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRunResults",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSourceRunResults",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_source_run_operations(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSourceRunOperationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRunOperationsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRunOperations",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSourceRunOperations",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_subject_decisions(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSubjectDecisionsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectDecisionsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectDecisions",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSubjectDecisions",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_subject_documents(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSubjectDocumentsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectDocumentsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectDocuments",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSubjectDocuments",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_decision_amendments(
            &mut self,
            request: impl tonic::IntoRequest<super::ListDecisionAmendmentsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListDecisionAmendmentsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListDecisionAmendments",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListDecisionAmendments",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_decision_detail(
            &mut self,
            request: impl tonic::IntoRequest<super::GetDecisionDetailRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetDecisionDetailResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetDecisionDetail",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetDecisionDetail",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_document_detail(
            &mut self,
            request: impl tonic::IntoRequest<super::GetDocumentDetailRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetDocumentDetailResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetDocumentDetail",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetDocumentDetail",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_term_domain_declarations(
            &mut self,
            request: impl tonic::IntoRequest<super::ListTermDomainDeclarationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListTermDomainDeclarationsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListTermDomainDeclarations",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListTermDomainDeclarations",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_glossary_pointers(
            &mut self,
            request: impl tonic::IntoRequest<super::ListGlossaryEntriesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListGlossaryPointersResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListGlossaryPointers",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListGlossaryPointers",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_glossary_definition(
            &mut self,
            request: impl tonic::IntoRequest<super::GetGlossaryTermRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetGlossaryDefinitionResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetGlossaryDefinition",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetGlossaryDefinition",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn check_glossary_code_usage(
            &mut self,
            request: impl tonic::IntoRequest<super::CheckGlossaryUsageRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CheckGlossaryUsageResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CheckGlossaryCodeUsage",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CheckGlossaryCodeUsage",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_glossary_entries(
            &mut self,
            request: impl tonic::IntoRequest<super::ListGlossaryEntriesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListGlossaryEntriesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListGlossaryEntries",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListGlossaryEntries",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_glossary_term(
            &mut self,
            request: impl tonic::IntoRequest<super::GetGlossaryTermRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetGlossaryTermResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetGlossaryTerm",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetGlossaryTerm",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn inspect_glossary_sources(
            &mut self,
            request: impl tonic::IntoRequest<super::InspectGlossarySourcesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectGlossarySourcesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectGlossarySources",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "InspectGlossarySources",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn review_glossary_term(
            &mut self,
            request: impl tonic::IntoRequest<super::ReviewGlossaryTermRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetGlossaryTermResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ReviewGlossaryTerm",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ReviewGlossaryTerm",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn compare_glossaries(
            &mut self,
            request: impl tonic::IntoRequest<super::CompareGlossariesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CompareGlossariesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CompareGlossaries",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CompareGlossaries",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn check_glossary_usage(
            &mut self,
            request: impl tonic::IntoRequest<super::CheckGlossaryUsageRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CheckGlossaryUsageResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CheckGlossaryUsage",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CheckGlossaryUsage",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn inspect_glossary_refresh(
            &mut self,
            request: impl tonic::IntoRequest<super::InspectGlossaryRefreshRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectGlossaryRefreshResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectGlossaryRefresh",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "InspectGlossaryRefresh",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_incoming_decision_declarations(
            &mut self,
            request: impl tonic::IntoRequest<
                super::ListIncomingDecisionDeclarationsRequest,
            >,
        ) -> std::result::Result<
            tonic::Response<super::ListIncomingDecisionDeclarationsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListIncomingDecisionDeclarations",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListIncomingDecisionDeclarations",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_incoming_document_declarations(
            &mut self,
            request: impl tonic::IntoRequest<
                super::ListIncomingDocumentDeclarationsRequest,
            >,
        ) -> std::result::Result<
            tonic::Response<super::ListIncomingDocumentDeclarationsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListIncomingDocumentDeclarations",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListIncomingDocumentDeclarations",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Evidence presence across the visible model, bound to its snapshot id.
*/
        pub async fn get_backing_report(
            &mut self,
            request: impl tonic::IntoRequest<super::GetBackingReportRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetBackingReportResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetBackingReport",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetBackingReport",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_design_graph_detail(
            &mut self,
            request: impl tonic::IntoRequest<super::GetDesignGraphDetailRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetDesignGraphDetailResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetDesignGraphDetail",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetDesignGraphDetail",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_subject_design_graphs(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSubjectDesignGraphsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectDesignGraphsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectDesignGraphs",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSubjectDesignGraphs",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn traverse_design_graph_topology(
            &mut self,
            request: impl tonic::IntoRequest<super::TraverseDesignGraphTopologyRequest>,
        ) -> std::result::Result<
            tonic::Response<super::TraverseDesignGraphTopologyResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/TraverseDesignGraphTopology",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "TraverseDesignGraphTopology",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_incoming_design_graph_subflows(
            &mut self,
            request: impl tonic::IntoRequest<
                super::ListIncomingDesignGraphSubflowsRequest,
            >,
        ) -> std::result::Result<
            tonic::Response<super::ListIncomingDesignGraphSubflowsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListIncomingDesignGraphSubflows",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListIncomingDesignGraphSubflows",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_subject_assignments(
            &mut self,
            request: impl tonic::IntoRequest<super::ListSubjectAssignmentsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectAssignmentsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectAssignments",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListSubjectAssignments",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_assignee_responsibilities(
            &mut self,
            request: impl tonic::IntoRequest<super::ListAssigneeResponsibilitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListAssigneeResponsibilitiesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListAssigneeResponsibilities",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListAssigneeResponsibilities",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_team_members(
            &mut self,
            request: impl tonic::IntoRequest<super::ListTeamMembersRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListTeamMembersResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListTeamMembers",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListTeamMembers",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_person_teams(
            &mut self,
            request: impl tonic::IntoRequest<super::ListPersonTeamsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListPersonTeamsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListPersonTeams",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListPersonTeams",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_team_contacts(
            &mut self,
            request: impl tonic::IntoRequest<super::GetTeamContactsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetTeamContactsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetTeamContacts",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetTeamContacts",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn inspect_data_product(
            &mut self,
            request: impl tonic::IntoRequest<super::InspectDataProductRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectDataProductResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectDataProduct",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "InspectDataProduct",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Bootstrap. Clients SHOULD call GetServerInfo on connect to learn
 which optional features and limits apply (Decision #22).
*/
        pub async fn get_server_info(
            &mut self,
            request: impl tonic::IntoRequest<super::GetServerInfoRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetServerInfoResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetServerInfo",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetServerInfo",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_namespaces(
            &mut self,
            request: impl tonic::IntoRequest<super::ListNamespacesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListNamespacesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListNamespaces",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListNamespaces",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Caller identity. Reader-level: any authenticated principal may learn
 its own role, namespaces, and owner boundary.
*/
        pub async fn who_am_i(
            &mut self,
            request: impl tonic::IntoRequest<super::WhoAmIRequest>,
        ) -> std::result::Result<tonic::Response<super::WhoAmIResponse>, tonic::Status> {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/WhoAmI",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "WhoAmI",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Namespace registry. Registering claims a human name under an ownership
 node and mints the immutable id that storage keys use; moving re-parents
 an existing namespace without touching a single entity.
*/
        pub async fn register_namespace(
            &mut self,
            request: impl tonic::IntoRequest<super::RegisterNamespaceRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RegisterNamespaceResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RegisterNamespace",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "RegisterNamespace",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn move_namespace(
            &mut self,
            request: impl tonic::IntoRequest<super::MoveNamespaceRequest>,
        ) -> std::result::Result<
            tonic::Response<super::MoveNamespaceResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/MoveNamespace",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "MoveNamespace",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn delete_namespace(
            &mut self,
            request: impl tonic::IntoRequest<super::DeleteNamespaceRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteNamespaceResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteNamespace",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DeleteNamespace",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Entity protection. Setting and lifting are admin-only and baseline-only;
 reading is open to any reader.
*/
        pub async fn protect_entity(
            &mut self,
            request: impl tonic::IntoRequest<super::ProtectEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ProtectEntityResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ProtectEntity",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ProtectEntity",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn unprotect_entity(
            &mut self,
            request: impl tonic::IntoRequest<super::UnprotectEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UnprotectEntityResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UnprotectEntity",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "UnprotectEntity",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_entity_protection(
            &mut self,
            request: impl tonic::IntoRequest<super::GetEntityProtectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEntityProtectionResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEntityProtection",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetEntityProtection",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_entity_protections(
            &mut self,
            request: impl tonic::IntoRequest<super::ListEntityProtectionsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntityProtectionsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntityProtections",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListEntityProtections",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Content-addressable identity of the current state. Branch-scoped via
 the `x-trogon-atlas-branch` header like every other read.
*/
        pub async fn get_snapshot_id(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSnapshotIdRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSnapshotIdResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSnapshotId",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSnapshotId",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Direct lookup.
*/
        pub async fn get_entity(
            &mut self,
            request: impl tonic::IntoRequest<super::GetEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEntityResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEntity",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetEntity",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn batch_get_entities(
            &mut self,
            request: impl tonic::IntoRequest<super::BatchGetEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::BatchGetEntitiesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/BatchGetEntities",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "BatchGetEntities",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Discovery.
*/
        pub async fn list_entities(
            &mut self,
            request: impl tonic::IntoRequest<super::ListEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntitiesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntities",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListEntities",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn search_entities(
            &mut self,
            request: impl tonic::IntoRequest<super::SearchEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::SearchEntitiesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/SearchEntities",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "SearchEntities",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Versioning.
*/
        pub async fn list_versions(
            &mut self,
            request: impl tonic::IntoRequest<super::ListVersionsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListVersionsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListVersions",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListVersions",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_latest_version(
            &mut self,
            request: impl tonic::IntoRequest<super::GetLatestVersionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetLatestVersionResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetLatestVersion",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetLatestVersion",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_supersession_chain(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSupersessionChainRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSupersessionChainResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSupersessionChain",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSupersessionChain",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Graph traversal across typed Refs/Edges.
*/
        pub async fn get_incoming_references(
            &mut self,
            request: impl tonic::IntoRequest<super::GetReferencesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetReferencesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetIncomingReferences",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetIncomingReferences",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_outgoing_references(
            &mut self,
            request: impl tonic::IntoRequest<super::GetReferencesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetReferencesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetOutgoingReferences",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetOutgoingReferences",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Transitive reverse-reference closure: "what depends on this?"
*/
        pub async fn get_impact(
            &mut self,
            request: impl tonic::IntoRequest<super::GetImpactRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetImpactResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetImpact",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetImpact",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Classify each referrer of an exact version as BREAKING, BUMP_ONLY or
 UNKNOWN against an exact candidate version.
*/
        pub async fn classify_impact(
            &mut self,
            request: impl tonic::IntoRequest<super::ClassifyImpactRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ClassifyImpactResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ClassifyImpact",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ClassifyImpact",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Rewrite every stored reference to `from` so it points at `to`. Used as
 the rewire step in the promotion workflow: create v+1 with supersedes,
 call retarget_references (dry_run first to preview), then drain any
 residual SLICE_STALE_REF findings. For partial migrations or when only
 a subset of referrers should move, fall back to get_incoming_references
 + batch_mutate.
*/
        pub async fn retarget_references(
            &mut self,
            request: impl tonic::IntoRequest<super::RetargetReferencesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RetargetReferencesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RetargetReferences",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "RetargetReferences",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Denormalized projections. These are the primary RPCs for MCP tools.
*/
        pub async fn get_slice_projection(
            &mut self,
            request: impl tonic::IntoRequest<super::GetSliceProjectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSliceProjectionResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSliceProjection",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetSliceProjection",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_storyboard_projection(
            &mut self,
            request: impl tonic::IntoRequest<super::GetStoryboardProjectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetStoryboardProjectionResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetStoryboardProjection",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetStoryboardProjection",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_event_model_projection(
            &mut self,
            request: impl tonic::IntoRequest<super::GetEventModelProjectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEventModelProjectionResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEventModelProjection",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetEventModelProjection",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Closure-as-new-model: extract a slice/storyboard's reachable graph
 into a fresh, self-contained EventModel.
*/
        pub async fn extract_subgraph(
            &mut self,
            request: impl tonic::IntoRequest<super::ExtractSubgraphRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExtractSubgraphResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExtractSubgraph",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ExtractSubgraph",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** An event model as apply-ready manifests, for sharing a board.
*/
        pub async fn export_event_model_manifests(
            &mut self,
            request: impl tonic::IntoRequest<super::ExportEventModelManifestsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExportEventModelManifestsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExportEventModelManifests",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ExportEventModelManifests",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Manifests, validation and state identity from one state, bound by one
 digest a client can verify offline.
*/
        pub async fn export_attested_model(
            &mut self,
            request: impl tonic::IntoRequest<super::ExportAttestedModelRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExportAttestedModelResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExportAttestedModel",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ExportAttestedModel",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Structural comparison of two entities (typically two versions).
*/
        pub async fn diff_entities(
            &mut self,
            request: impl tonic::IntoRequest<super::DiffEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DiffEntitiesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DiffEntities",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DiffEntities",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Mutation. PutEntity / DeleteEntity are single-entity. BatchMutate is
 atomic across an ordered list of ops (Decision #23).
*/
        pub async fn put_entity(
            &mut self,
            request: impl tonic::IntoRequest<super::PutEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::PutEntityResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/PutEntity",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "PutEntity",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn delete_entity(
            &mut self,
            request: impl tonic::IntoRequest<super::DeleteEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteEntityResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteEntity",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DeleteEntity",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn batch_mutate(
            &mut self,
            request: impl tonic::IntoRequest<super::BatchMutateRequest>,
        ) -> std::result::Result<
            tonic::Response<super::BatchMutateResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/BatchMutate",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "BatchMutate",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Poll-based change feed (Decision #19: unary, not streaming).
*/
        pub async fn list_changes(
            &mut self,
            request: impl tonic::IntoRequest<super::ListChangesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListChangesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListChanges",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListChanges",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Server-streaming change feed for non-MCP consumers. Same data as
 ListChanges, push semantics. MCP adapters should prefer ListChanges.
*/
        pub async fn stream_changes(
            &mut self,
            request: impl tonic::IntoRequest<super::StreamChangesRequest>,
        ) -> std::result::Result<
            tonic::Response<
                tonic::codec::Streaming<
                    super::super::super::super::catalog::v1alpha1::ChangeEvent,
                >,
            >,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/StreamChanges",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "StreamChanges",
                    ),
                );
            self.inner.server_streaming(req, path, codec).await
        }
        /** Durable changeset log: what landed together, who did it, when. Unlike
 the change feed these records do not expire and are not dropped when a
 publish fails.
*/
        pub async fn list_changesets(
            &mut self,
            request: impl tonic::IntoRequest<super::ListChangesetsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListChangesetsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListChangesets",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListChangesets",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_changeset(
            &mut self,
            request: impl tonic::IntoRequest<super::GetChangesetRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetChangesetResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetChangeset",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetChangeset",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Per-entity edit log and undo. See docs/explanation/changesets.md.
*/
        pub async fn get_entity_history(
            &mut self,
            request: impl tonic::IntoRequest<super::GetEntityHistoryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEntityHistoryResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEntityHistory",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetEntityHistory",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Usage timeline over the ref graph: when anything in scope started or
 stopped referencing `target`. See docs/explanation/changesets.md.
*/
        pub async fn get_reference_history(
            &mut self,
            request: impl tonic::IntoRequest<super::GetReferenceHistoryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetReferenceHistoryResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetReferenceHistory",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetReferenceHistory",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn revert_changeset(
            &mut self,
            request: impl tonic::IntoRequest<super::RevertChangesetRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RevertChangesetResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RevertChangeset",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "RevertChangeset",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Look up the receipt for an operation_id this caller claimed on a prior
 mutation call. Scoped to the calling principal.
*/
        pub async fn get_operation(
            &mut self,
            request: impl tonic::IntoRequest<super::GetOperationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetOperationResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetOperation",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetOperation",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Validation.
*/
        pub async fn validate_event_model(
            &mut self,
            request: impl tonic::IntoRequest<super::ValidateEventModelRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ValidateEventModelResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ValidateEventModel",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ValidateEventModel",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Returns the static catalog of every rule the validator can emit.
 Stable across runs; the only thing that changes is the codebase
 version. Use this to drive UI legends, doc links, and CI severity
 gates.
*/
        pub async fn list_validation_rules(
            &mut self,
            request: impl tonic::IntoRequest<super::ListValidationRulesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListValidationRulesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListValidationRules",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListValidationRules",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Validate every EventModel in a project (or domain) in one call.
*/
        pub async fn validate_project(
            &mut self,
            request: impl tonic::IntoRequest<super::ValidateProjectRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ValidateProjectResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ValidateProject",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ValidateProject",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Bulk delete by structural query (project/namespace/kind/slug). One
 call replaces the "list-then-batch" client-side pattern.
*/
        pub async fn delete_by_query(
            &mut self,
            request: impl tonic::IntoRequest<super::DeleteByQueryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteByQueryResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteByQuery",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DeleteByQuery",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Static catalog of every EntityKind the system stores.
*/
        pub async fn list_entity_kinds(
            &mut self,
            request: impl tonic::IntoRequest<super::ListEntityKindsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntityKindsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntityKinds",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListEntityKinds",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Explore standard RDF vocabularies against a caller-supplied description.
*/
        pub async fn explore_vocabularies(
            &mut self,
            request: impl tonic::IntoRequest<super::ExploreVocabulariesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExploreVocabulariesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExploreVocabularies",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ExploreVocabularies",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** List every entity scoped to a Domain (walks the EM->BC->Subdomain->Domain
 realizes chain server-side so clients don't have to).
*/
        pub async fn list_entities_by_domain(
            &mut self,
            request: impl tonic::IntoRequest<super::ListEntitiesByDomainRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntitiesByDomainResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntitiesByDomain",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListEntitiesByDomain",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Analysis. The AI does the heavy lifting; humans review the gaps it
 surfaces. These RPCs do not mutate the model.
*/
        pub async fn infer_data_flow(
            &mut self,
            request: impl tonic::IntoRequest<super::InferDataFlowRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InferDataFlowResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InferDataFlow",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "InferDataFlow",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn check_information_completeness(
            &mut self,
            request: impl tonic::IntoRequest<super::CheckInformationCompletenessRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CheckInformationCompletenessResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CheckInformationCompleteness",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CheckInformationCompleteness",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Report undeclared shared enum value sets and DomainTagAnnotation
 links in a project, domain or namespace. Deterministic, non-blocking,
 and never folded into ValidateProject error counts.
*/
        pub async fn detect_latent_type_couplings(
            &mut self,
            request: impl tonic::IntoRequest<super::DetectLatentTypeCouplingsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DetectLatentTypeCouplingsResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DetectLatentTypeCouplings",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DetectLatentTypeCouplings",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Branch lifecycle (Phase 1: Isolation). See the "Branch context" note
 near the top of this file for how every other RPC picks up branch scope.
*/
        pub async fn create_branch(
            &mut self,
            request: impl tonic::IntoRequest<super::CreateBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CreateBranchResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CreateBranch",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CreateBranch",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn list_branches(
            &mut self,
            request: impl tonic::IntoRequest<super::ListBranchesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListBranchesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListBranches",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListBranches",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn delete_branch(
            &mut self,
            request: impl tonic::IntoRequest<super::DeleteBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteBranchResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteBranch",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DeleteBranch",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Branch review and merge (Phase 2). `name` is an explicit request field,
 like the three lifecycle RPCs above, since these operate ON a named
 branch rather than being scoped BY a branch context.
*/
        pub async fn diff_branch(
            &mut self,
            request: impl tonic::IntoRequest<super::DiffBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DiffBranchResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DiffBranch",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "DiffBranch",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn merge_branch(
            &mut self,
            request: impl tonic::IntoRequest<super::MergeBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::MergeBranchResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/MergeBranch",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "MergeBranch",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn update_branch(
            &mut self,
            request: impl tonic::IntoRequest<super::UpdateBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UpdateBranchResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UpdateBranch",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "UpdateBranch",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn resolve_branch_entry(
            &mut self,
            request: impl tonic::IntoRequest<super::ResolveBranchEntryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ResolveBranchEntryResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ResolveBranchEntry",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ResolveBranchEntry",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Tenant type libraries, compiled from their stored source on demand.
*/
        pub async fn compile_type_library(
            &mut self,
            request: impl tonic::IntoRequest<super::CompileTypeLibraryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CompileTypeLibraryResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CompileTypeLibrary",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "CompileTypeLibrary",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn resolve_type(
            &mut self,
            request: impl tonic::IntoRequest<super::ResolveTypeRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ResolveTypeResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ResolveType",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ResolveType",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        ///
        pub async fn get_type_library_descriptor_set(
            &mut self,
            request: impl tonic::IntoRequest<super::GetTypeLibraryDescriptorSetRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetTypeLibraryDescriptorSetResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetTypeLibraryDescriptorSet",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "GetTypeLibraryDescriptorSet",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
        /** Inverse discovery preserves independent specification declarations,
 claim routes and operation-message occurrences for one exact channel.
 Branch context uses x-trogon-atlas-branch.
*/
        pub async fn list_channel_messages(
            &mut self,
            request: impl tonic::IntoRequest<super::ListChannelMessagesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListChannelMessagesResponse>,
            tonic::Status,
        > {
            self.inner
                .ready()
                .await
                .map_err(|e| {
                    tonic::Status::unknown(
                        format!("Service was not ready: {}", e.into()),
                    )
                })?;
            let codec = tonic_prost::ProstCodec::default();
            let path = http::uri::PathAndQuery::from_static(
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListChannelMessages",
            );
            let mut req = request.into_request();
            req.extensions_mut()
                .insert(
                    GrpcMethod::new(
                        "trogonatlas.api.eventmodel.v1alpha1.EventModelService",
                        "ListChannelMessages",
                    ),
                );
            self.inner.unary(req, path, codec).await
        }
    }
}
/// Generated server implementations.
pub mod event_model_service_server {
    #![allow(
        unused_variables,
        dead_code,
        missing_docs,
        clippy::wildcard_imports,
        clippy::let_unit_value,
    )]
    use tonic::codegen::*;
    /// Generated trait containing gRPC methods that should be implemented for use with EventModelServiceServer.
    #[async_trait]
    pub trait EventModelService: std::marker::Send + std::marker::Sync + 'static {
        ///
        async fn inspect_human_interaction(
            &self,
            request: tonic::Request<super::InspectHumanInteractionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectHumanInteractionResponse>,
            tonic::Status,
        >;
        ///
        async fn get_artifact_storage_info(
            &self,
            request: tonic::Request<super::GetArtifactStorageInfoRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactStorageInfoResponse>,
            tonic::Status,
        >;
        ///
        async fn begin_artifact_upload(
            &self,
            request: tonic::Request<super::BeginArtifactUploadRequest>,
        ) -> std::result::Result<
            tonic::Response<super::BeginArtifactUploadResponse>,
            tonic::Status,
        >;
        ///
        async fn upload_artifact_content(
            &self,
            request: tonic::Request<super::UploadArtifactContentRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UploadArtifactContentResponse>,
            tonic::Status,
        >;
        ///
        async fn complete_artifact_upload(
            &self,
            request: tonic::Request<super::CompleteArtifactUploadRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CompleteArtifactUploadResponse>,
            tonic::Status,
        >;
        ///
        async fn get_artifact(
            &self,
            request: tonic::Request<super::GetArtifactRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactResponse>,
            tonic::Status,
        >;
        ///
        async fn get_artifact_download(
            &self,
            request: tonic::Request<super::GetArtifactDownloadRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactDownloadResponse>,
            tonic::Status,
        >;
        ///
        async fn get_artifact_content(
            &self,
            request: tonic::Request<super::GetArtifactContentRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetArtifactContentResponse>,
            tonic::Status,
        >;
        ///
        async fn create_source_registration(
            &self,
            request: tonic::Request<super::CreateSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CreateSourceRegistrationResponse>,
            tonic::Status,
        >;
        ///
        async fn update_source_registration(
            &self,
            request: tonic::Request<super::UpdateSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UpdateSourceRegistrationResponse>,
            tonic::Status,
        >;
        ///
        async fn get_source_registration(
            &self,
            request: tonic::Request<super::GetSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceRegistrationResponse>,
            tonic::Status,
        >;
        ///
        async fn list_source_registrations(
            &self,
            request: tonic::Request<super::ListSourceRegistrationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRegistrationsResponse>,
            tonic::Status,
        >;
        ///
        async fn delete_source_registration(
            &self,
            request: tonic::Request<super::DeleteSourceRegistrationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteSourceRegistrationResponse>,
            tonic::Status,
        >;
        ///
        async fn accept_source_snapshot(
            &self,
            request: tonic::Request<super::AcceptSourceSnapshotRequest>,
        ) -> std::result::Result<
            tonic::Response<super::AcceptSourceSnapshotResponse>,
            tonic::Status,
        >;
        ///
        async fn get_source_snapshot(
            &self,
            request: tonic::Request<super::GetSourceSnapshotRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceSnapshotResponse>,
            tonic::Status,
        >;
        ///
        async fn list_source_snapshots(
            &self,
            request: tonic::Request<super::ListSourceSnapshotsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceSnapshotsResponse>,
            tonic::Status,
        >;
        ///
        async fn create_source_mapping(
            &self,
            request: tonic::Request<super::CreateSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CreateSourceMappingResponse>,
            tonic::Status,
        >;
        ///
        async fn update_source_mapping(
            &self,
            request: tonic::Request<super::UpdateSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UpdateSourceMappingResponse>,
            tonic::Status,
        >;
        ///
        async fn get_source_mapping(
            &self,
            request: tonic::Request<super::GetSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceMappingResponse>,
            tonic::Status,
        >;
        ///
        async fn list_source_mappings(
            &self,
            request: tonic::Request<super::ListSourceMappingsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceMappingsResponse>,
            tonic::Status,
        >;
        ///
        async fn delete_source_mapping(
            &self,
            request: tonic::Request<super::DeleteSourceMappingRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteSourceMappingResponse>,
            tonic::Status,
        >;
        ///
        async fn get_source_overlay(
            &self,
            request: tonic::Request<super::GetSourceOverlayRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceOverlayResponse>,
            tonic::Status,
        >;
        ///
        async fn preview_source_run(
            &self,
            request: tonic::Request<super::PreviewSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::PreviewSourceRunResponse>,
            tonic::Status,
        >;
        ///
        async fn apply_source_run(
            &self,
            request: tonic::Request<super::ApplySourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ApplySourceRunResponse>,
            tonic::Status,
        >;
        ///
        async fn cancel_source_run(
            &self,
            request: tonic::Request<super::CancelSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CancelSourceRunResponse>,
            tonic::Status,
        >;
        ///
        async fn get_source_run(
            &self,
            request: tonic::Request<super::GetSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSourceRunResponse>,
            tonic::Status,
        >;
        ///
        async fn list_source_runs(
            &self,
            request: tonic::Request<super::ListSourceRunsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRunsResponse>,
            tonic::Status,
        >;
        ///
        async fn recover_source_run(
            &self,
            request: tonic::Request<super::RecoverSourceRunRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RecoverSourceRunResponse>,
            tonic::Status,
        >;
        ///
        async fn list_source_run_results(
            &self,
            request: tonic::Request<super::ListSourceRunResultsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRunResultsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_source_run_operations(
            &self,
            request: tonic::Request<super::ListSourceRunOperationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSourceRunOperationsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_subject_decisions(
            &self,
            request: tonic::Request<super::ListSubjectDecisionsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectDecisionsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_subject_documents(
            &self,
            request: tonic::Request<super::ListSubjectDocumentsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectDocumentsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_decision_amendments(
            &self,
            request: tonic::Request<super::ListDecisionAmendmentsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListDecisionAmendmentsResponse>,
            tonic::Status,
        >;
        ///
        async fn get_decision_detail(
            &self,
            request: tonic::Request<super::GetDecisionDetailRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetDecisionDetailResponse>,
            tonic::Status,
        >;
        ///
        async fn get_document_detail(
            &self,
            request: tonic::Request<super::GetDocumentDetailRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetDocumentDetailResponse>,
            tonic::Status,
        >;
        ///
        async fn list_term_domain_declarations(
            &self,
            request: tonic::Request<super::ListTermDomainDeclarationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListTermDomainDeclarationsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_glossary_pointers(
            &self,
            request: tonic::Request<super::ListGlossaryEntriesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListGlossaryPointersResponse>,
            tonic::Status,
        >;
        ///
        async fn get_glossary_definition(
            &self,
            request: tonic::Request<super::GetGlossaryTermRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetGlossaryDefinitionResponse>,
            tonic::Status,
        >;
        ///
        async fn check_glossary_code_usage(
            &self,
            request: tonic::Request<super::CheckGlossaryUsageRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CheckGlossaryUsageResponse>,
            tonic::Status,
        >;
        ///
        async fn list_glossary_entries(
            &self,
            request: tonic::Request<super::ListGlossaryEntriesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListGlossaryEntriesResponse>,
            tonic::Status,
        >;
        ///
        async fn get_glossary_term(
            &self,
            request: tonic::Request<super::GetGlossaryTermRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetGlossaryTermResponse>,
            tonic::Status,
        >;
        ///
        async fn inspect_glossary_sources(
            &self,
            request: tonic::Request<super::InspectGlossarySourcesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectGlossarySourcesResponse>,
            tonic::Status,
        >;
        ///
        async fn review_glossary_term(
            &self,
            request: tonic::Request<super::ReviewGlossaryTermRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetGlossaryTermResponse>,
            tonic::Status,
        >;
        ///
        async fn compare_glossaries(
            &self,
            request: tonic::Request<super::CompareGlossariesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CompareGlossariesResponse>,
            tonic::Status,
        >;
        ///
        async fn check_glossary_usage(
            &self,
            request: tonic::Request<super::CheckGlossaryUsageRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CheckGlossaryUsageResponse>,
            tonic::Status,
        >;
        ///
        async fn inspect_glossary_refresh(
            &self,
            request: tonic::Request<super::InspectGlossaryRefreshRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectGlossaryRefreshResponse>,
            tonic::Status,
        >;
        ///
        async fn list_incoming_decision_declarations(
            &self,
            request: tonic::Request<super::ListIncomingDecisionDeclarationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListIncomingDecisionDeclarationsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_incoming_document_declarations(
            &self,
            request: tonic::Request<super::ListIncomingDocumentDeclarationsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListIncomingDocumentDeclarationsResponse>,
            tonic::Status,
        >;
        /** Evidence presence across the visible model, bound to its snapshot id.
*/
        async fn get_backing_report(
            &self,
            request: tonic::Request<super::GetBackingReportRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetBackingReportResponse>,
            tonic::Status,
        >;
        ///
        async fn get_design_graph_detail(
            &self,
            request: tonic::Request<super::GetDesignGraphDetailRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetDesignGraphDetailResponse>,
            tonic::Status,
        >;
        ///
        async fn list_subject_design_graphs(
            &self,
            request: tonic::Request<super::ListSubjectDesignGraphsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectDesignGraphsResponse>,
            tonic::Status,
        >;
        ///
        async fn traverse_design_graph_topology(
            &self,
            request: tonic::Request<super::TraverseDesignGraphTopologyRequest>,
        ) -> std::result::Result<
            tonic::Response<super::TraverseDesignGraphTopologyResponse>,
            tonic::Status,
        >;
        ///
        async fn list_incoming_design_graph_subflows(
            &self,
            request: tonic::Request<super::ListIncomingDesignGraphSubflowsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListIncomingDesignGraphSubflowsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_subject_assignments(
            &self,
            request: tonic::Request<super::ListSubjectAssignmentsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListSubjectAssignmentsResponse>,
            tonic::Status,
        >;
        ///
        async fn list_assignee_responsibilities(
            &self,
            request: tonic::Request<super::ListAssigneeResponsibilitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListAssigneeResponsibilitiesResponse>,
            tonic::Status,
        >;
        ///
        async fn list_team_members(
            &self,
            request: tonic::Request<super::ListTeamMembersRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListTeamMembersResponse>,
            tonic::Status,
        >;
        ///
        async fn list_person_teams(
            &self,
            request: tonic::Request<super::ListPersonTeamsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListPersonTeamsResponse>,
            tonic::Status,
        >;
        ///
        async fn get_team_contacts(
            &self,
            request: tonic::Request<super::GetTeamContactsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetTeamContactsResponse>,
            tonic::Status,
        >;
        ///
        async fn inspect_data_product(
            &self,
            request: tonic::Request<super::InspectDataProductRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InspectDataProductResponse>,
            tonic::Status,
        >;
        /** Bootstrap. Clients SHOULD call GetServerInfo on connect to learn
 which optional features and limits apply (Decision #22).
*/
        async fn get_server_info(
            &self,
            request: tonic::Request<super::GetServerInfoRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetServerInfoResponse>,
            tonic::Status,
        >;
        ///
        async fn list_namespaces(
            &self,
            request: tonic::Request<super::ListNamespacesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListNamespacesResponse>,
            tonic::Status,
        >;
        /** Caller identity. Reader-level: any authenticated principal may learn
 its own role, namespaces, and owner boundary.
*/
        async fn who_am_i(
            &self,
            request: tonic::Request<super::WhoAmIRequest>,
        ) -> std::result::Result<tonic::Response<super::WhoAmIResponse>, tonic::Status>;
        /** Namespace registry. Registering claims a human name under an ownership
 node and mints the immutable id that storage keys use; moving re-parents
 an existing namespace without touching a single entity.
*/
        async fn register_namespace(
            &self,
            request: tonic::Request<super::RegisterNamespaceRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RegisterNamespaceResponse>,
            tonic::Status,
        >;
        ///
        async fn move_namespace(
            &self,
            request: tonic::Request<super::MoveNamespaceRequest>,
        ) -> std::result::Result<
            tonic::Response<super::MoveNamespaceResponse>,
            tonic::Status,
        >;
        ///
        async fn delete_namespace(
            &self,
            request: tonic::Request<super::DeleteNamespaceRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteNamespaceResponse>,
            tonic::Status,
        >;
        /** Entity protection. Setting and lifting are admin-only and baseline-only;
 reading is open to any reader.
*/
        async fn protect_entity(
            &self,
            request: tonic::Request<super::ProtectEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ProtectEntityResponse>,
            tonic::Status,
        >;
        ///
        async fn unprotect_entity(
            &self,
            request: tonic::Request<super::UnprotectEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UnprotectEntityResponse>,
            tonic::Status,
        >;
        ///
        async fn get_entity_protection(
            &self,
            request: tonic::Request<super::GetEntityProtectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEntityProtectionResponse>,
            tonic::Status,
        >;
        ///
        async fn list_entity_protections(
            &self,
            request: tonic::Request<super::ListEntityProtectionsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntityProtectionsResponse>,
            tonic::Status,
        >;
        /** Content-addressable identity of the current state. Branch-scoped via
 the `x-trogon-atlas-branch` header like every other read.
*/
        async fn get_snapshot_id(
            &self,
            request: tonic::Request<super::GetSnapshotIdRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSnapshotIdResponse>,
            tonic::Status,
        >;
        /** Direct lookup.
*/
        async fn get_entity(
            &self,
            request: tonic::Request<super::GetEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEntityResponse>,
            tonic::Status,
        >;
        ///
        async fn batch_get_entities(
            &self,
            request: tonic::Request<super::BatchGetEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::BatchGetEntitiesResponse>,
            tonic::Status,
        >;
        /** Discovery.
*/
        async fn list_entities(
            &self,
            request: tonic::Request<super::ListEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntitiesResponse>,
            tonic::Status,
        >;
        ///
        async fn search_entities(
            &self,
            request: tonic::Request<super::SearchEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::SearchEntitiesResponse>,
            tonic::Status,
        >;
        /** Versioning.
*/
        async fn list_versions(
            &self,
            request: tonic::Request<super::ListVersionsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListVersionsResponse>,
            tonic::Status,
        >;
        ///
        async fn get_latest_version(
            &self,
            request: tonic::Request<super::GetLatestVersionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetLatestVersionResponse>,
            tonic::Status,
        >;
        ///
        async fn get_supersession_chain(
            &self,
            request: tonic::Request<super::GetSupersessionChainRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSupersessionChainResponse>,
            tonic::Status,
        >;
        /** Graph traversal across typed Refs/Edges.
*/
        async fn get_incoming_references(
            &self,
            request: tonic::Request<super::GetReferencesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetReferencesResponse>,
            tonic::Status,
        >;
        ///
        async fn get_outgoing_references(
            &self,
            request: tonic::Request<super::GetReferencesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetReferencesResponse>,
            tonic::Status,
        >;
        /** Transitive reverse-reference closure: "what depends on this?"
*/
        async fn get_impact(
            &self,
            request: tonic::Request<super::GetImpactRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetImpactResponse>,
            tonic::Status,
        >;
        /** Classify each referrer of an exact version as BREAKING, BUMP_ONLY or
 UNKNOWN against an exact candidate version.
*/
        async fn classify_impact(
            &self,
            request: tonic::Request<super::ClassifyImpactRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ClassifyImpactResponse>,
            tonic::Status,
        >;
        /** Rewrite every stored reference to `from` so it points at `to`. Used as
 the rewire step in the promotion workflow: create v+1 with supersedes,
 call retarget_references (dry_run first to preview), then drain any
 residual SLICE_STALE_REF findings. For partial migrations or when only
 a subset of referrers should move, fall back to get_incoming_references
 + batch_mutate.
*/
        async fn retarget_references(
            &self,
            request: tonic::Request<super::RetargetReferencesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RetargetReferencesResponse>,
            tonic::Status,
        >;
        /** Denormalized projections. These are the primary RPCs for MCP tools.
*/
        async fn get_slice_projection(
            &self,
            request: tonic::Request<super::GetSliceProjectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetSliceProjectionResponse>,
            tonic::Status,
        >;
        ///
        async fn get_storyboard_projection(
            &self,
            request: tonic::Request<super::GetStoryboardProjectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetStoryboardProjectionResponse>,
            tonic::Status,
        >;
        ///
        async fn get_event_model_projection(
            &self,
            request: tonic::Request<super::GetEventModelProjectionRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEventModelProjectionResponse>,
            tonic::Status,
        >;
        /** Closure-as-new-model: extract a slice/storyboard's reachable graph
 into a fresh, self-contained EventModel.
*/
        async fn extract_subgraph(
            &self,
            request: tonic::Request<super::ExtractSubgraphRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExtractSubgraphResponse>,
            tonic::Status,
        >;
        /** An event model as apply-ready manifests, for sharing a board.
*/
        async fn export_event_model_manifests(
            &self,
            request: tonic::Request<super::ExportEventModelManifestsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExportEventModelManifestsResponse>,
            tonic::Status,
        >;
        /** Manifests, validation and state identity from one state, bound by one
 digest a client can verify offline.
*/
        async fn export_attested_model(
            &self,
            request: tonic::Request<super::ExportAttestedModelRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExportAttestedModelResponse>,
            tonic::Status,
        >;
        /** Structural comparison of two entities (typically two versions).
*/
        async fn diff_entities(
            &self,
            request: tonic::Request<super::DiffEntitiesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DiffEntitiesResponse>,
            tonic::Status,
        >;
        /** Mutation. PutEntity / DeleteEntity are single-entity. BatchMutate is
 atomic across an ordered list of ops (Decision #23).
*/
        async fn put_entity(
            &self,
            request: tonic::Request<super::PutEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::PutEntityResponse>,
            tonic::Status,
        >;
        ///
        async fn delete_entity(
            &self,
            request: tonic::Request<super::DeleteEntityRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteEntityResponse>,
            tonic::Status,
        >;
        ///
        async fn batch_mutate(
            &self,
            request: tonic::Request<super::BatchMutateRequest>,
        ) -> std::result::Result<
            tonic::Response<super::BatchMutateResponse>,
            tonic::Status,
        >;
        /** Poll-based change feed (Decision #19: unary, not streaming).
*/
        async fn list_changes(
            &self,
            request: tonic::Request<super::ListChangesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListChangesResponse>,
            tonic::Status,
        >;
        /// Server streaming response type for the StreamChanges method.
        type StreamChangesStream: tonic::codegen::tokio_stream::Stream<
                Item = std::result::Result<
                    super::super::super::super::catalog::v1alpha1::ChangeEvent,
                    tonic::Status,
                >,
            >
            + std::marker::Send
            + 'static;
        /** Server-streaming change feed for non-MCP consumers. Same data as
 ListChanges, push semantics. MCP adapters should prefer ListChanges.
*/
        async fn stream_changes(
            &self,
            request: tonic::Request<super::StreamChangesRequest>,
        ) -> std::result::Result<
            tonic::Response<Self::StreamChangesStream>,
            tonic::Status,
        >;
        /** Durable changeset log: what landed together, who did it, when. Unlike
 the change feed these records do not expire and are not dropped when a
 publish fails.
*/
        async fn list_changesets(
            &self,
            request: tonic::Request<super::ListChangesetsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListChangesetsResponse>,
            tonic::Status,
        >;
        ///
        async fn get_changeset(
            &self,
            request: tonic::Request<super::GetChangesetRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetChangesetResponse>,
            tonic::Status,
        >;
        /** Per-entity edit log and undo. See docs/explanation/changesets.md.
*/
        async fn get_entity_history(
            &self,
            request: tonic::Request<super::GetEntityHistoryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetEntityHistoryResponse>,
            tonic::Status,
        >;
        /** Usage timeline over the ref graph: when anything in scope started or
 stopped referencing `target`. See docs/explanation/changesets.md.
*/
        async fn get_reference_history(
            &self,
            request: tonic::Request<super::GetReferenceHistoryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetReferenceHistoryResponse>,
            tonic::Status,
        >;
        ///
        async fn revert_changeset(
            &self,
            request: tonic::Request<super::RevertChangesetRequest>,
        ) -> std::result::Result<
            tonic::Response<super::RevertChangesetResponse>,
            tonic::Status,
        >;
        /** Look up the receipt for an operation_id this caller claimed on a prior
 mutation call. Scoped to the calling principal.
*/
        async fn get_operation(
            &self,
            request: tonic::Request<super::GetOperationRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetOperationResponse>,
            tonic::Status,
        >;
        /** Validation.
*/
        async fn validate_event_model(
            &self,
            request: tonic::Request<super::ValidateEventModelRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ValidateEventModelResponse>,
            tonic::Status,
        >;
        /** Returns the static catalog of every rule the validator can emit.
 Stable across runs; the only thing that changes is the codebase
 version. Use this to drive UI legends, doc links, and CI severity
 gates.
*/
        async fn list_validation_rules(
            &self,
            request: tonic::Request<super::ListValidationRulesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListValidationRulesResponse>,
            tonic::Status,
        >;
        /** Validate every EventModel in a project (or domain) in one call.
*/
        async fn validate_project(
            &self,
            request: tonic::Request<super::ValidateProjectRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ValidateProjectResponse>,
            tonic::Status,
        >;
        /** Bulk delete by structural query (project/namespace/kind/slug). One
 call replaces the "list-then-batch" client-side pattern.
*/
        async fn delete_by_query(
            &self,
            request: tonic::Request<super::DeleteByQueryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteByQueryResponse>,
            tonic::Status,
        >;
        /** Static catalog of every EntityKind the system stores.
*/
        async fn list_entity_kinds(
            &self,
            request: tonic::Request<super::ListEntityKindsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntityKindsResponse>,
            tonic::Status,
        >;
        /** Explore standard RDF vocabularies against a caller-supplied description.
*/
        async fn explore_vocabularies(
            &self,
            request: tonic::Request<super::ExploreVocabulariesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ExploreVocabulariesResponse>,
            tonic::Status,
        >;
        /** List every entity scoped to a Domain (walks the EM->BC->Subdomain->Domain
 realizes chain server-side so clients don't have to).
*/
        async fn list_entities_by_domain(
            &self,
            request: tonic::Request<super::ListEntitiesByDomainRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListEntitiesByDomainResponse>,
            tonic::Status,
        >;
        /** Analysis. The AI does the heavy lifting; humans review the gaps it
 surfaces. These RPCs do not mutate the model.
*/
        async fn infer_data_flow(
            &self,
            request: tonic::Request<super::InferDataFlowRequest>,
        ) -> std::result::Result<
            tonic::Response<super::InferDataFlowResponse>,
            tonic::Status,
        >;
        ///
        async fn check_information_completeness(
            &self,
            request: tonic::Request<super::CheckInformationCompletenessRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CheckInformationCompletenessResponse>,
            tonic::Status,
        >;
        /** Report undeclared shared enum value sets and DomainTagAnnotation
 links in a project, domain or namespace. Deterministic, non-blocking,
 and never folded into ValidateProject error counts.
*/
        async fn detect_latent_type_couplings(
            &self,
            request: tonic::Request<super::DetectLatentTypeCouplingsRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DetectLatentTypeCouplingsResponse>,
            tonic::Status,
        >;
        /** Branch lifecycle (Phase 1: Isolation). See the "Branch context" note
 near the top of this file for how every other RPC picks up branch scope.
*/
        async fn create_branch(
            &self,
            request: tonic::Request<super::CreateBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CreateBranchResponse>,
            tonic::Status,
        >;
        ///
        async fn list_branches(
            &self,
            request: tonic::Request<super::ListBranchesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListBranchesResponse>,
            tonic::Status,
        >;
        ///
        async fn delete_branch(
            &self,
            request: tonic::Request<super::DeleteBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DeleteBranchResponse>,
            tonic::Status,
        >;
        /** Branch review and merge (Phase 2). `name` is an explicit request field,
 like the three lifecycle RPCs above, since these operate ON a named
 branch rather than being scoped BY a branch context.
*/
        async fn diff_branch(
            &self,
            request: tonic::Request<super::DiffBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::DiffBranchResponse>,
            tonic::Status,
        >;
        ///
        async fn merge_branch(
            &self,
            request: tonic::Request<super::MergeBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::MergeBranchResponse>,
            tonic::Status,
        >;
        ///
        async fn update_branch(
            &self,
            request: tonic::Request<super::UpdateBranchRequest>,
        ) -> std::result::Result<
            tonic::Response<super::UpdateBranchResponse>,
            tonic::Status,
        >;
        ///
        async fn resolve_branch_entry(
            &self,
            request: tonic::Request<super::ResolveBranchEntryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ResolveBranchEntryResponse>,
            tonic::Status,
        >;
        /** Tenant type libraries, compiled from their stored source on demand.
*/
        async fn compile_type_library(
            &self,
            request: tonic::Request<super::CompileTypeLibraryRequest>,
        ) -> std::result::Result<
            tonic::Response<super::CompileTypeLibraryResponse>,
            tonic::Status,
        >;
        ///
        async fn resolve_type(
            &self,
            request: tonic::Request<super::ResolveTypeRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ResolveTypeResponse>,
            tonic::Status,
        >;
        ///
        async fn get_type_library_descriptor_set(
            &self,
            request: tonic::Request<super::GetTypeLibraryDescriptorSetRequest>,
        ) -> std::result::Result<
            tonic::Response<super::GetTypeLibraryDescriptorSetResponse>,
            tonic::Status,
        >;
        /** Inverse discovery preserves independent specification declarations,
 claim routes and operation-message occurrences for one exact channel.
 Branch context uses x-trogon-atlas-branch.
*/
        async fn list_channel_messages(
            &self,
            request: tonic::Request<super::ListChannelMessagesRequest>,
        ) -> std::result::Result<
            tonic::Response<super::ListChannelMessagesResponse>,
            tonic::Status,
        >;
    }
    ///
    #[derive(Debug)]
    pub struct EventModelServiceServer<T> {
        inner: Arc<T>,
        accept_compression_encodings: EnabledCompressionEncodings,
        send_compression_encodings: EnabledCompressionEncodings,
        max_decoding_message_size: Option<usize>,
        max_encoding_message_size: Option<usize>,
    }
    impl<T> EventModelServiceServer<T> {
        pub fn new(inner: T) -> Self {
            Self::from_arc(Arc::new(inner))
        }
        pub fn from_arc(inner: Arc<T>) -> Self {
            Self {
                inner,
                accept_compression_encodings: Default::default(),
                send_compression_encodings: Default::default(),
                max_decoding_message_size: None,
                max_encoding_message_size: None,
            }
        }
        pub fn with_interceptor<F>(
            inner: T,
            interceptor: F,
        ) -> InterceptedService<Self, F>
        where
            F: tonic::service::Interceptor,
        {
            InterceptedService::new(Self::new(inner), interceptor)
        }
        /// Enable decompressing requests with the given encoding.
        #[must_use]
        pub fn accept_compressed(mut self, encoding: CompressionEncoding) -> Self {
            self.accept_compression_encodings.enable(encoding);
            self
        }
        /// Compress responses with the given encoding, if the client supports it.
        #[must_use]
        pub fn send_compressed(mut self, encoding: CompressionEncoding) -> Self {
            self.send_compression_encodings.enable(encoding);
            self
        }
        /// Limits the maximum size of a decoded message.
        ///
        /// Default: `4MB`
        #[must_use]
        pub fn max_decoding_message_size(mut self, limit: usize) -> Self {
            self.max_decoding_message_size = Some(limit);
            self
        }
        /// Limits the maximum size of an encoded message.
        ///
        /// Default: `usize::MAX`
        #[must_use]
        pub fn max_encoding_message_size(mut self, limit: usize) -> Self {
            self.max_encoding_message_size = Some(limit);
            self
        }
    }
    impl<T, B> tonic::codegen::Service<http::Request<B>> for EventModelServiceServer<T>
    where
        T: EventModelService,
        B: Body + std::marker::Send + 'static,
        B::Error: Into<StdError> + std::marker::Send + 'static,
    {
        type Response = http::Response<tonic::body::Body>;
        type Error = std::convert::Infallible;
        type Future = BoxFuture<Self::Response, Self::Error>;
        fn poll_ready(
            &mut self,
            _cx: &mut Context<'_>,
        ) -> Poll<std::result::Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }
        fn call(&mut self, req: http::Request<B>) -> Self::Future {
            match req.uri().path() {
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectHumanInteraction" => {
                    #[allow(non_camel_case_types)]
                    struct InspectHumanInteractionSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::InspectHumanInteractionRequest>
                    for InspectHumanInteractionSvc<T> {
                        type Response = super::InspectHumanInteractionResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::InspectHumanInteractionRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::inspect_human_interaction(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = InspectHumanInteractionSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifactStorageInfo" => {
                    #[allow(non_camel_case_types)]
                    struct GetArtifactStorageInfoSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetArtifactStorageInfoRequest>
                    for GetArtifactStorageInfoSvc<T> {
                        type Response = super::GetArtifactStorageInfoResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetArtifactStorageInfoRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_artifact_storage_info(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetArtifactStorageInfoSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/BeginArtifactUpload" => {
                    #[allow(non_camel_case_types)]
                    struct BeginArtifactUploadSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::BeginArtifactUploadRequest>
                    for BeginArtifactUploadSvc<T> {
                        type Response = super::BeginArtifactUploadResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::BeginArtifactUploadRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::begin_artifact_upload(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = BeginArtifactUploadSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UploadArtifactContent" => {
                    #[allow(non_camel_case_types)]
                    struct UploadArtifactContentSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::UploadArtifactContentRequest>
                    for UploadArtifactContentSvc<T> {
                        type Response = super::UploadArtifactContentResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::UploadArtifactContentRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::upload_artifact_content(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = UploadArtifactContentSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CompleteArtifactUpload" => {
                    #[allow(non_camel_case_types)]
                    struct CompleteArtifactUploadSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CompleteArtifactUploadRequest>
                    for CompleteArtifactUploadSvc<T> {
                        type Response = super::CompleteArtifactUploadResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CompleteArtifactUploadRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::complete_artifact_upload(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CompleteArtifactUploadSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifact" => {
                    #[allow(non_camel_case_types)]
                    struct GetArtifactSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetArtifactRequest>
                    for GetArtifactSvc<T> {
                        type Response = super::GetArtifactResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetArtifactRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_artifact(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetArtifactSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifactDownload" => {
                    #[allow(non_camel_case_types)]
                    struct GetArtifactDownloadSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetArtifactDownloadRequest>
                    for GetArtifactDownloadSvc<T> {
                        type Response = super::GetArtifactDownloadResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetArtifactDownloadRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_artifact_download(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetArtifactDownloadSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetArtifactContent" => {
                    #[allow(non_camel_case_types)]
                    struct GetArtifactContentSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetArtifactContentRequest>
                    for GetArtifactContentSvc<T> {
                        type Response = super::GetArtifactContentResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetArtifactContentRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_artifact_content(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetArtifactContentSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CreateSourceRegistration" => {
                    #[allow(non_camel_case_types)]
                    struct CreateSourceRegistrationSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CreateSourceRegistrationRequest>
                    for CreateSourceRegistrationSvc<T> {
                        type Response = super::CreateSourceRegistrationResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::CreateSourceRegistrationRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::create_source_registration(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CreateSourceRegistrationSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UpdateSourceRegistration" => {
                    #[allow(non_camel_case_types)]
                    struct UpdateSourceRegistrationSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::UpdateSourceRegistrationRequest>
                    for UpdateSourceRegistrationSvc<T> {
                        type Response = super::UpdateSourceRegistrationResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::UpdateSourceRegistrationRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::update_source_registration(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = UpdateSourceRegistrationSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceRegistration" => {
                    #[allow(non_camel_case_types)]
                    struct GetSourceRegistrationSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSourceRegistrationRequest>
                    for GetSourceRegistrationSvc<T> {
                        type Response = super::GetSourceRegistrationResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSourceRegistrationRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_source_registration(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSourceRegistrationSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRegistrations" => {
                    #[allow(non_camel_case_types)]
                    struct ListSourceRegistrationsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSourceRegistrationsRequest>
                    for ListSourceRegistrationsSvc<T> {
                        type Response = super::ListSourceRegistrationsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListSourceRegistrationsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_source_registrations(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSourceRegistrationsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteSourceRegistration" => {
                    #[allow(non_camel_case_types)]
                    struct DeleteSourceRegistrationSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DeleteSourceRegistrationRequest>
                    for DeleteSourceRegistrationSvc<T> {
                        type Response = super::DeleteSourceRegistrationResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::DeleteSourceRegistrationRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::delete_source_registration(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DeleteSourceRegistrationSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/AcceptSourceSnapshot" => {
                    #[allow(non_camel_case_types)]
                    struct AcceptSourceSnapshotSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::AcceptSourceSnapshotRequest>
                    for AcceptSourceSnapshotSvc<T> {
                        type Response = super::AcceptSourceSnapshotResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::AcceptSourceSnapshotRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::accept_source_snapshot(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = AcceptSourceSnapshotSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceSnapshot" => {
                    #[allow(non_camel_case_types)]
                    struct GetSourceSnapshotSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSourceSnapshotRequest>
                    for GetSourceSnapshotSvc<T> {
                        type Response = super::GetSourceSnapshotResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSourceSnapshotRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_source_snapshot(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSourceSnapshotSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceSnapshots" => {
                    #[allow(non_camel_case_types)]
                    struct ListSourceSnapshotsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSourceSnapshotsRequest>
                    for ListSourceSnapshotsSvc<T> {
                        type Response = super::ListSourceSnapshotsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListSourceSnapshotsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_source_snapshots(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSourceSnapshotsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CreateSourceMapping" => {
                    #[allow(non_camel_case_types)]
                    struct CreateSourceMappingSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CreateSourceMappingRequest>
                    for CreateSourceMappingSvc<T> {
                        type Response = super::CreateSourceMappingResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CreateSourceMappingRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::create_source_mapping(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CreateSourceMappingSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UpdateSourceMapping" => {
                    #[allow(non_camel_case_types)]
                    struct UpdateSourceMappingSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::UpdateSourceMappingRequest>
                    for UpdateSourceMappingSvc<T> {
                        type Response = super::UpdateSourceMappingResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::UpdateSourceMappingRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::update_source_mapping(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = UpdateSourceMappingSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceMapping" => {
                    #[allow(non_camel_case_types)]
                    struct GetSourceMappingSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSourceMappingRequest>
                    for GetSourceMappingSvc<T> {
                        type Response = super::GetSourceMappingResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSourceMappingRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_source_mapping(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSourceMappingSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceMappings" => {
                    #[allow(non_camel_case_types)]
                    struct ListSourceMappingsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSourceMappingsRequest>
                    for ListSourceMappingsSvc<T> {
                        type Response = super::ListSourceMappingsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListSourceMappingsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_source_mappings(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSourceMappingsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteSourceMapping" => {
                    #[allow(non_camel_case_types)]
                    struct DeleteSourceMappingSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DeleteSourceMappingRequest>
                    for DeleteSourceMappingSvc<T> {
                        type Response = super::DeleteSourceMappingResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::DeleteSourceMappingRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::delete_source_mapping(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DeleteSourceMappingSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceOverlay" => {
                    #[allow(non_camel_case_types)]
                    struct GetSourceOverlaySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSourceOverlayRequest>
                    for GetSourceOverlaySvc<T> {
                        type Response = super::GetSourceOverlayResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSourceOverlayRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_source_overlay(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSourceOverlaySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/PreviewSourceRun" => {
                    #[allow(non_camel_case_types)]
                    struct PreviewSourceRunSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::PreviewSourceRunRequest>
                    for PreviewSourceRunSvc<T> {
                        type Response = super::PreviewSourceRunResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::PreviewSourceRunRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::preview_source_run(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = PreviewSourceRunSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ApplySourceRun" => {
                    #[allow(non_camel_case_types)]
                    struct ApplySourceRunSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ApplySourceRunRequest>
                    for ApplySourceRunSvc<T> {
                        type Response = super::ApplySourceRunResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ApplySourceRunRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::apply_source_run(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ApplySourceRunSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CancelSourceRun" => {
                    #[allow(non_camel_case_types)]
                    struct CancelSourceRunSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CancelSourceRunRequest>
                    for CancelSourceRunSvc<T> {
                        type Response = super::CancelSourceRunResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CancelSourceRunRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::cancel_source_run(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CancelSourceRunSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSourceRun" => {
                    #[allow(non_camel_case_types)]
                    struct GetSourceRunSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSourceRunRequest>
                    for GetSourceRunSvc<T> {
                        type Response = super::GetSourceRunResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSourceRunRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_source_run(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSourceRunSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRuns" => {
                    #[allow(non_camel_case_types)]
                    struct ListSourceRunsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSourceRunsRequest>
                    for ListSourceRunsSvc<T> {
                        type Response = super::ListSourceRunsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListSourceRunsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_source_runs(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSourceRunsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RecoverSourceRun" => {
                    #[allow(non_camel_case_types)]
                    struct RecoverSourceRunSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::RecoverSourceRunRequest>
                    for RecoverSourceRunSvc<T> {
                        type Response = super::RecoverSourceRunResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::RecoverSourceRunRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::recover_source_run(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = RecoverSourceRunSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRunResults" => {
                    #[allow(non_camel_case_types)]
                    struct ListSourceRunResultsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSourceRunResultsRequest>
                    for ListSourceRunResultsSvc<T> {
                        type Response = super::ListSourceRunResultsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListSourceRunResultsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_source_run_results(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSourceRunResultsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSourceRunOperations" => {
                    #[allow(non_camel_case_types)]
                    struct ListSourceRunOperationsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSourceRunOperationsRequest>
                    for ListSourceRunOperationsSvc<T> {
                        type Response = super::ListSourceRunOperationsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListSourceRunOperationsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_source_run_operations(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSourceRunOperationsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectDecisions" => {
                    #[allow(non_camel_case_types)]
                    struct ListSubjectDecisionsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSubjectDecisionsRequest>
                    for ListSubjectDecisionsSvc<T> {
                        type Response = super::ListSubjectDecisionsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListSubjectDecisionsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_subject_decisions(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSubjectDecisionsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectDocuments" => {
                    #[allow(non_camel_case_types)]
                    struct ListSubjectDocumentsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSubjectDocumentsRequest>
                    for ListSubjectDocumentsSvc<T> {
                        type Response = super::ListSubjectDocumentsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListSubjectDocumentsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_subject_documents(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSubjectDocumentsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListDecisionAmendments" => {
                    #[allow(non_camel_case_types)]
                    struct ListDecisionAmendmentsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListDecisionAmendmentsRequest>
                    for ListDecisionAmendmentsSvc<T> {
                        type Response = super::ListDecisionAmendmentsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListDecisionAmendmentsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_decision_amendments(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListDecisionAmendmentsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetDecisionDetail" => {
                    #[allow(non_camel_case_types)]
                    struct GetDecisionDetailSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetDecisionDetailRequest>
                    for GetDecisionDetailSvc<T> {
                        type Response = super::GetDecisionDetailResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetDecisionDetailRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_decision_detail(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetDecisionDetailSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetDocumentDetail" => {
                    #[allow(non_camel_case_types)]
                    struct GetDocumentDetailSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetDocumentDetailRequest>
                    for GetDocumentDetailSvc<T> {
                        type Response = super::GetDocumentDetailResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetDocumentDetailRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_document_detail(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetDocumentDetailSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListTermDomainDeclarations" => {
                    #[allow(non_camel_case_types)]
                    struct ListTermDomainDeclarationsSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::ListTermDomainDeclarationsRequest,
                    > for ListTermDomainDeclarationsSvc<T> {
                        type Response = super::ListTermDomainDeclarationsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListTermDomainDeclarationsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_term_domain_declarations(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListTermDomainDeclarationsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListGlossaryPointers" => {
                    #[allow(non_camel_case_types)]
                    struct ListGlossaryPointersSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListGlossaryEntriesRequest>
                    for ListGlossaryPointersSvc<T> {
                        type Response = super::ListGlossaryPointersResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListGlossaryEntriesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_glossary_pointers(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListGlossaryPointersSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetGlossaryDefinition" => {
                    #[allow(non_camel_case_types)]
                    struct GetGlossaryDefinitionSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetGlossaryTermRequest>
                    for GetGlossaryDefinitionSvc<T> {
                        type Response = super::GetGlossaryDefinitionResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetGlossaryTermRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_glossary_definition(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetGlossaryDefinitionSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CheckGlossaryCodeUsage" => {
                    #[allow(non_camel_case_types)]
                    struct CheckGlossaryCodeUsageSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CheckGlossaryUsageRequest>
                    for CheckGlossaryCodeUsageSvc<T> {
                        type Response = super::CheckGlossaryUsageResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CheckGlossaryUsageRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::check_glossary_code_usage(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CheckGlossaryCodeUsageSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListGlossaryEntries" => {
                    #[allow(non_camel_case_types)]
                    struct ListGlossaryEntriesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListGlossaryEntriesRequest>
                    for ListGlossaryEntriesSvc<T> {
                        type Response = super::ListGlossaryEntriesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListGlossaryEntriesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_glossary_entries(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListGlossaryEntriesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetGlossaryTerm" => {
                    #[allow(non_camel_case_types)]
                    struct GetGlossaryTermSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetGlossaryTermRequest>
                    for GetGlossaryTermSvc<T> {
                        type Response = super::GetGlossaryTermResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetGlossaryTermRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_glossary_term(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetGlossaryTermSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectGlossarySources" => {
                    #[allow(non_camel_case_types)]
                    struct InspectGlossarySourcesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::InspectGlossarySourcesRequest>
                    for InspectGlossarySourcesSvc<T> {
                        type Response = super::InspectGlossarySourcesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::InspectGlossarySourcesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::inspect_glossary_sources(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = InspectGlossarySourcesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ReviewGlossaryTerm" => {
                    #[allow(non_camel_case_types)]
                    struct ReviewGlossaryTermSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ReviewGlossaryTermRequest>
                    for ReviewGlossaryTermSvc<T> {
                        type Response = super::GetGlossaryTermResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ReviewGlossaryTermRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::review_glossary_term(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ReviewGlossaryTermSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CompareGlossaries" => {
                    #[allow(non_camel_case_types)]
                    struct CompareGlossariesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CompareGlossariesRequest>
                    for CompareGlossariesSvc<T> {
                        type Response = super::CompareGlossariesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CompareGlossariesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::compare_glossaries(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CompareGlossariesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CheckGlossaryUsage" => {
                    #[allow(non_camel_case_types)]
                    struct CheckGlossaryUsageSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CheckGlossaryUsageRequest>
                    for CheckGlossaryUsageSvc<T> {
                        type Response = super::CheckGlossaryUsageResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CheckGlossaryUsageRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::check_glossary_usage(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CheckGlossaryUsageSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectGlossaryRefresh" => {
                    #[allow(non_camel_case_types)]
                    struct InspectGlossaryRefreshSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::InspectGlossaryRefreshRequest>
                    for InspectGlossaryRefreshSvc<T> {
                        type Response = super::InspectGlossaryRefreshResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::InspectGlossaryRefreshRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::inspect_glossary_refresh(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = InspectGlossaryRefreshSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListIncomingDecisionDeclarations" => {
                    #[allow(non_camel_case_types)]
                    struct ListIncomingDecisionDeclarationsSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::ListIncomingDecisionDeclarationsRequest,
                    > for ListIncomingDecisionDeclarationsSvc<T> {
                        type Response = super::ListIncomingDecisionDeclarationsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListIncomingDecisionDeclarationsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_incoming_decision_declarations(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListIncomingDecisionDeclarationsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListIncomingDocumentDeclarations" => {
                    #[allow(non_camel_case_types)]
                    struct ListIncomingDocumentDeclarationsSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::ListIncomingDocumentDeclarationsRequest,
                    > for ListIncomingDocumentDeclarationsSvc<T> {
                        type Response = super::ListIncomingDocumentDeclarationsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListIncomingDocumentDeclarationsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_incoming_document_declarations(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListIncomingDocumentDeclarationsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetBackingReport" => {
                    #[allow(non_camel_case_types)]
                    struct GetBackingReportSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetBackingReportRequest>
                    for GetBackingReportSvc<T> {
                        type Response = super::GetBackingReportResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetBackingReportRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_backing_report(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetBackingReportSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetDesignGraphDetail" => {
                    #[allow(non_camel_case_types)]
                    struct GetDesignGraphDetailSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetDesignGraphDetailRequest>
                    for GetDesignGraphDetailSvc<T> {
                        type Response = super::GetDesignGraphDetailResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetDesignGraphDetailRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_design_graph_detail(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetDesignGraphDetailSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectDesignGraphs" => {
                    #[allow(non_camel_case_types)]
                    struct ListSubjectDesignGraphsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSubjectDesignGraphsRequest>
                    for ListSubjectDesignGraphsSvc<T> {
                        type Response = super::ListSubjectDesignGraphsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListSubjectDesignGraphsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_subject_design_graphs(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSubjectDesignGraphsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/TraverseDesignGraphTopology" => {
                    #[allow(non_camel_case_types)]
                    struct TraverseDesignGraphTopologySvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::TraverseDesignGraphTopologyRequest,
                    > for TraverseDesignGraphTopologySvc<T> {
                        type Response = super::TraverseDesignGraphTopologyResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::TraverseDesignGraphTopologyRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::traverse_design_graph_topology(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = TraverseDesignGraphTopologySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListIncomingDesignGraphSubflows" => {
                    #[allow(non_camel_case_types)]
                    struct ListIncomingDesignGraphSubflowsSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::ListIncomingDesignGraphSubflowsRequest,
                    > for ListIncomingDesignGraphSubflowsSvc<T> {
                        type Response = super::ListIncomingDesignGraphSubflowsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListIncomingDesignGraphSubflowsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_incoming_design_graph_subflows(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListIncomingDesignGraphSubflowsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListSubjectAssignments" => {
                    #[allow(non_camel_case_types)]
                    struct ListSubjectAssignmentsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListSubjectAssignmentsRequest>
                    for ListSubjectAssignmentsSvc<T> {
                        type Response = super::ListSubjectAssignmentsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListSubjectAssignmentsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_subject_assignments(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListSubjectAssignmentsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListAssigneeResponsibilities" => {
                    #[allow(non_camel_case_types)]
                    struct ListAssigneeResponsibilitiesSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::ListAssigneeResponsibilitiesRequest,
                    > for ListAssigneeResponsibilitiesSvc<T> {
                        type Response = super::ListAssigneeResponsibilitiesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ListAssigneeResponsibilitiesRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_assignee_responsibilities(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListAssigneeResponsibilitiesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListTeamMembers" => {
                    #[allow(non_camel_case_types)]
                    struct ListTeamMembersSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListTeamMembersRequest>
                    for ListTeamMembersSvc<T> {
                        type Response = super::ListTeamMembersResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListTeamMembersRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_team_members(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListTeamMembersSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListPersonTeams" => {
                    #[allow(non_camel_case_types)]
                    struct ListPersonTeamsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListPersonTeamsRequest>
                    for ListPersonTeamsSvc<T> {
                        type Response = super::ListPersonTeamsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListPersonTeamsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_person_teams(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListPersonTeamsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetTeamContacts" => {
                    #[allow(non_camel_case_types)]
                    struct GetTeamContactsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetTeamContactsRequest>
                    for GetTeamContactsSvc<T> {
                        type Response = super::GetTeamContactsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetTeamContactsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_team_contacts(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetTeamContactsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InspectDataProduct" => {
                    #[allow(non_camel_case_types)]
                    struct InspectDataProductSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::InspectDataProductRequest>
                    for InspectDataProductSvc<T> {
                        type Response = super::InspectDataProductResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::InspectDataProductRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::inspect_data_product(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = InspectDataProductSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetServerInfo" => {
                    #[allow(non_camel_case_types)]
                    struct GetServerInfoSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetServerInfoRequest>
                    for GetServerInfoSvc<T> {
                        type Response = super::GetServerInfoResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetServerInfoRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_server_info(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetServerInfoSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListNamespaces" => {
                    #[allow(non_camel_case_types)]
                    struct ListNamespacesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListNamespacesRequest>
                    for ListNamespacesSvc<T> {
                        type Response = super::ListNamespacesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListNamespacesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_namespaces(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListNamespacesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/WhoAmI" => {
                    #[allow(non_camel_case_types)]
                    struct WhoAmISvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::WhoAmIRequest>
                    for WhoAmISvc<T> {
                        type Response = super::WhoAmIResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::WhoAmIRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::who_am_i(&inner, request).await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = WhoAmISvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RegisterNamespace" => {
                    #[allow(non_camel_case_types)]
                    struct RegisterNamespaceSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::RegisterNamespaceRequest>
                    for RegisterNamespaceSvc<T> {
                        type Response = super::RegisterNamespaceResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::RegisterNamespaceRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::register_namespace(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = RegisterNamespaceSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/MoveNamespace" => {
                    #[allow(non_camel_case_types)]
                    struct MoveNamespaceSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::MoveNamespaceRequest>
                    for MoveNamespaceSvc<T> {
                        type Response = super::MoveNamespaceResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::MoveNamespaceRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::move_namespace(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = MoveNamespaceSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteNamespace" => {
                    #[allow(non_camel_case_types)]
                    struct DeleteNamespaceSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DeleteNamespaceRequest>
                    for DeleteNamespaceSvc<T> {
                        type Response = super::DeleteNamespaceResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::DeleteNamespaceRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::delete_namespace(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DeleteNamespaceSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ProtectEntity" => {
                    #[allow(non_camel_case_types)]
                    struct ProtectEntitySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ProtectEntityRequest>
                    for ProtectEntitySvc<T> {
                        type Response = super::ProtectEntityResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ProtectEntityRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::protect_entity(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ProtectEntitySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UnprotectEntity" => {
                    #[allow(non_camel_case_types)]
                    struct UnprotectEntitySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::UnprotectEntityRequest>
                    for UnprotectEntitySvc<T> {
                        type Response = super::UnprotectEntityResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::UnprotectEntityRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::unprotect_entity(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = UnprotectEntitySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEntityProtection" => {
                    #[allow(non_camel_case_types)]
                    struct GetEntityProtectionSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetEntityProtectionRequest>
                    for GetEntityProtectionSvc<T> {
                        type Response = super::GetEntityProtectionResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetEntityProtectionRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_entity_protection(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetEntityProtectionSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntityProtections" => {
                    #[allow(non_camel_case_types)]
                    struct ListEntityProtectionsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListEntityProtectionsRequest>
                    for ListEntityProtectionsSvc<T> {
                        type Response = super::ListEntityProtectionsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListEntityProtectionsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_entity_protections(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListEntityProtectionsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSnapshotId" => {
                    #[allow(non_camel_case_types)]
                    struct GetSnapshotIdSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSnapshotIdRequest>
                    for GetSnapshotIdSvc<T> {
                        type Response = super::GetSnapshotIdResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSnapshotIdRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_snapshot_id(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSnapshotIdSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEntity" => {
                    #[allow(non_camel_case_types)]
                    struct GetEntitySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetEntityRequest>
                    for GetEntitySvc<T> {
                        type Response = super::GetEntityResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetEntityRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_entity(&inner, request).await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetEntitySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/BatchGetEntities" => {
                    #[allow(non_camel_case_types)]
                    struct BatchGetEntitiesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::BatchGetEntitiesRequest>
                    for BatchGetEntitiesSvc<T> {
                        type Response = super::BatchGetEntitiesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::BatchGetEntitiesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::batch_get_entities(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = BatchGetEntitiesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntities" => {
                    #[allow(non_camel_case_types)]
                    struct ListEntitiesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListEntitiesRequest>
                    for ListEntitiesSvc<T> {
                        type Response = super::ListEntitiesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListEntitiesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_entities(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListEntitiesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/SearchEntities" => {
                    #[allow(non_camel_case_types)]
                    struct SearchEntitiesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::SearchEntitiesRequest>
                    for SearchEntitiesSvc<T> {
                        type Response = super::SearchEntitiesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::SearchEntitiesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::search_entities(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = SearchEntitiesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListVersions" => {
                    #[allow(non_camel_case_types)]
                    struct ListVersionsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListVersionsRequest>
                    for ListVersionsSvc<T> {
                        type Response = super::ListVersionsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListVersionsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_versions(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListVersionsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetLatestVersion" => {
                    #[allow(non_camel_case_types)]
                    struct GetLatestVersionSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetLatestVersionRequest>
                    for GetLatestVersionSvc<T> {
                        type Response = super::GetLatestVersionResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetLatestVersionRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_latest_version(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetLatestVersionSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSupersessionChain" => {
                    #[allow(non_camel_case_types)]
                    struct GetSupersessionChainSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSupersessionChainRequest>
                    for GetSupersessionChainSvc<T> {
                        type Response = super::GetSupersessionChainResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSupersessionChainRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_supersession_chain(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSupersessionChainSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetIncomingReferences" => {
                    #[allow(non_camel_case_types)]
                    struct GetIncomingReferencesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetReferencesRequest>
                    for GetIncomingReferencesSvc<T> {
                        type Response = super::GetReferencesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetReferencesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_incoming_references(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetIncomingReferencesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetOutgoingReferences" => {
                    #[allow(non_camel_case_types)]
                    struct GetOutgoingReferencesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetReferencesRequest>
                    for GetOutgoingReferencesSvc<T> {
                        type Response = super::GetReferencesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetReferencesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_outgoing_references(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetOutgoingReferencesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetImpact" => {
                    #[allow(non_camel_case_types)]
                    struct GetImpactSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetImpactRequest>
                    for GetImpactSvc<T> {
                        type Response = super::GetImpactResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetImpactRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_impact(&inner, request).await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetImpactSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ClassifyImpact" => {
                    #[allow(non_camel_case_types)]
                    struct ClassifyImpactSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ClassifyImpactRequest>
                    for ClassifyImpactSvc<T> {
                        type Response = super::ClassifyImpactResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ClassifyImpactRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::classify_impact(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ClassifyImpactSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RetargetReferences" => {
                    #[allow(non_camel_case_types)]
                    struct RetargetReferencesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::RetargetReferencesRequest>
                    for RetargetReferencesSvc<T> {
                        type Response = super::RetargetReferencesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::RetargetReferencesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::retarget_references(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = RetargetReferencesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetSliceProjection" => {
                    #[allow(non_camel_case_types)]
                    struct GetSliceProjectionSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetSliceProjectionRequest>
                    for GetSliceProjectionSvc<T> {
                        type Response = super::GetSliceProjectionResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetSliceProjectionRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_slice_projection(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetSliceProjectionSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetStoryboardProjection" => {
                    #[allow(non_camel_case_types)]
                    struct GetStoryboardProjectionSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetStoryboardProjectionRequest>
                    for GetStoryboardProjectionSvc<T> {
                        type Response = super::GetStoryboardProjectionResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::GetStoryboardProjectionRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_storyboard_projection(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetStoryboardProjectionSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEventModelProjection" => {
                    #[allow(non_camel_case_types)]
                    struct GetEventModelProjectionSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetEventModelProjectionRequest>
                    for GetEventModelProjectionSvc<T> {
                        type Response = super::GetEventModelProjectionResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::GetEventModelProjectionRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_event_model_projection(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetEventModelProjectionSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExtractSubgraph" => {
                    #[allow(non_camel_case_types)]
                    struct ExtractSubgraphSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ExtractSubgraphRequest>
                    for ExtractSubgraphSvc<T> {
                        type Response = super::ExtractSubgraphResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ExtractSubgraphRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::extract_subgraph(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ExtractSubgraphSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExportEventModelManifests" => {
                    #[allow(non_camel_case_types)]
                    struct ExportEventModelManifestsSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::ExportEventModelManifestsRequest,
                    > for ExportEventModelManifestsSvc<T> {
                        type Response = super::ExportEventModelManifestsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::ExportEventModelManifestsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::export_event_model_manifests(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ExportEventModelManifestsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExportAttestedModel" => {
                    #[allow(non_camel_case_types)]
                    struct ExportAttestedModelSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ExportAttestedModelRequest>
                    for ExportAttestedModelSvc<T> {
                        type Response = super::ExportAttestedModelResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ExportAttestedModelRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::export_attested_model(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ExportAttestedModelSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DiffEntities" => {
                    #[allow(non_camel_case_types)]
                    struct DiffEntitiesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DiffEntitiesRequest>
                    for DiffEntitiesSvc<T> {
                        type Response = super::DiffEntitiesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::DiffEntitiesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::diff_entities(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DiffEntitiesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/PutEntity" => {
                    #[allow(non_camel_case_types)]
                    struct PutEntitySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::PutEntityRequest>
                    for PutEntitySvc<T> {
                        type Response = super::PutEntityResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::PutEntityRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::put_entity(&inner, request).await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = PutEntitySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteEntity" => {
                    #[allow(non_camel_case_types)]
                    struct DeleteEntitySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DeleteEntityRequest>
                    for DeleteEntitySvc<T> {
                        type Response = super::DeleteEntityResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::DeleteEntityRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::delete_entity(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DeleteEntitySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/BatchMutate" => {
                    #[allow(non_camel_case_types)]
                    struct BatchMutateSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::BatchMutateRequest>
                    for BatchMutateSvc<T> {
                        type Response = super::BatchMutateResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::BatchMutateRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::batch_mutate(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = BatchMutateSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListChanges" => {
                    #[allow(non_camel_case_types)]
                    struct ListChangesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListChangesRequest>
                    for ListChangesSvc<T> {
                        type Response = super::ListChangesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListChangesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_changes(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListChangesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/StreamChanges" => {
                    #[allow(non_camel_case_types)]
                    struct StreamChangesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::ServerStreamingService<super::StreamChangesRequest>
                    for StreamChangesSvc<T> {
                        type Response = super::super::super::super::catalog::v1alpha1::ChangeEvent;
                        type ResponseStream = T::StreamChangesStream;
                        type Future = BoxFuture<
                            tonic::Response<Self::ResponseStream>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::StreamChangesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::stream_changes(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = StreamChangesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.server_streaming(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListChangesets" => {
                    #[allow(non_camel_case_types)]
                    struct ListChangesetsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListChangesetsRequest>
                    for ListChangesetsSvc<T> {
                        type Response = super::ListChangesetsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListChangesetsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_changesets(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListChangesetsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetChangeset" => {
                    #[allow(non_camel_case_types)]
                    struct GetChangesetSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetChangesetRequest>
                    for GetChangesetSvc<T> {
                        type Response = super::GetChangesetResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetChangesetRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_changeset(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetChangesetSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetEntityHistory" => {
                    #[allow(non_camel_case_types)]
                    struct GetEntityHistorySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetEntityHistoryRequest>
                    for GetEntityHistorySvc<T> {
                        type Response = super::GetEntityHistoryResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetEntityHistoryRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_entity_history(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetEntityHistorySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetReferenceHistory" => {
                    #[allow(non_camel_case_types)]
                    struct GetReferenceHistorySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetReferenceHistoryRequest>
                    for GetReferenceHistorySvc<T> {
                        type Response = super::GetReferenceHistoryResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetReferenceHistoryRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_reference_history(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetReferenceHistorySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/RevertChangeset" => {
                    #[allow(non_camel_case_types)]
                    struct RevertChangesetSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::RevertChangesetRequest>
                    for RevertChangesetSvc<T> {
                        type Response = super::RevertChangesetResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::RevertChangesetRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::revert_changeset(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = RevertChangesetSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetOperation" => {
                    #[allow(non_camel_case_types)]
                    struct GetOperationSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::GetOperationRequest>
                    for GetOperationSvc<T> {
                        type Response = super::GetOperationResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::GetOperationRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_operation(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetOperationSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ValidateEventModel" => {
                    #[allow(non_camel_case_types)]
                    struct ValidateEventModelSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ValidateEventModelRequest>
                    for ValidateEventModelSvc<T> {
                        type Response = super::ValidateEventModelResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ValidateEventModelRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::validate_event_model(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ValidateEventModelSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListValidationRules" => {
                    #[allow(non_camel_case_types)]
                    struct ListValidationRulesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListValidationRulesRequest>
                    for ListValidationRulesSvc<T> {
                        type Response = super::ListValidationRulesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListValidationRulesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_validation_rules(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListValidationRulesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ValidateProject" => {
                    #[allow(non_camel_case_types)]
                    struct ValidateProjectSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ValidateProjectRequest>
                    for ValidateProjectSvc<T> {
                        type Response = super::ValidateProjectResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ValidateProjectRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::validate_project(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ValidateProjectSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteByQuery" => {
                    #[allow(non_camel_case_types)]
                    struct DeleteByQuerySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DeleteByQueryRequest>
                    for DeleteByQuerySvc<T> {
                        type Response = super::DeleteByQueryResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::DeleteByQueryRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::delete_by_query(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DeleteByQuerySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntityKinds" => {
                    #[allow(non_camel_case_types)]
                    struct ListEntityKindsSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListEntityKindsRequest>
                    for ListEntityKindsSvc<T> {
                        type Response = super::ListEntityKindsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListEntityKindsRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_entity_kinds(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListEntityKindsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ExploreVocabularies" => {
                    #[allow(non_camel_case_types)]
                    struct ExploreVocabulariesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ExploreVocabulariesRequest>
                    for ExploreVocabulariesSvc<T> {
                        type Response = super::ExploreVocabulariesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ExploreVocabulariesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::explore_vocabularies(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ExploreVocabulariesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListEntitiesByDomain" => {
                    #[allow(non_camel_case_types)]
                    struct ListEntitiesByDomainSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListEntitiesByDomainRequest>
                    for ListEntitiesByDomainSvc<T> {
                        type Response = super::ListEntitiesByDomainResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListEntitiesByDomainRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_entities_by_domain(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListEntitiesByDomainSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/InferDataFlow" => {
                    #[allow(non_camel_case_types)]
                    struct InferDataFlowSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::InferDataFlowRequest>
                    for InferDataFlowSvc<T> {
                        type Response = super::InferDataFlowResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::InferDataFlowRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::infer_data_flow(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = InferDataFlowSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CheckInformationCompleteness" => {
                    #[allow(non_camel_case_types)]
                    struct CheckInformationCompletenessSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::CheckInformationCompletenessRequest,
                    > for CheckInformationCompletenessSvc<T> {
                        type Response = super::CheckInformationCompletenessResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::CheckInformationCompletenessRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::check_information_completeness(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CheckInformationCompletenessSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DetectLatentTypeCouplings" => {
                    #[allow(non_camel_case_types)]
                    struct DetectLatentTypeCouplingsSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::DetectLatentTypeCouplingsRequest,
                    > for DetectLatentTypeCouplingsSvc<T> {
                        type Response = super::DetectLatentTypeCouplingsResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::DetectLatentTypeCouplingsRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::detect_latent_type_couplings(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DetectLatentTypeCouplingsSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CreateBranch" => {
                    #[allow(non_camel_case_types)]
                    struct CreateBranchSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CreateBranchRequest>
                    for CreateBranchSvc<T> {
                        type Response = super::CreateBranchResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CreateBranchRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::create_branch(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CreateBranchSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListBranches" => {
                    #[allow(non_camel_case_types)]
                    struct ListBranchesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListBranchesRequest>
                    for ListBranchesSvc<T> {
                        type Response = super::ListBranchesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListBranchesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_branches(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListBranchesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DeleteBranch" => {
                    #[allow(non_camel_case_types)]
                    struct DeleteBranchSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DeleteBranchRequest>
                    for DeleteBranchSvc<T> {
                        type Response = super::DeleteBranchResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::DeleteBranchRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::delete_branch(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DeleteBranchSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/DiffBranch" => {
                    #[allow(non_camel_case_types)]
                    struct DiffBranchSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::DiffBranchRequest>
                    for DiffBranchSvc<T> {
                        type Response = super::DiffBranchResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::DiffBranchRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::diff_branch(&inner, request).await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = DiffBranchSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/MergeBranch" => {
                    #[allow(non_camel_case_types)]
                    struct MergeBranchSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::MergeBranchRequest>
                    for MergeBranchSvc<T> {
                        type Response = super::MergeBranchResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::MergeBranchRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::merge_branch(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = MergeBranchSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/UpdateBranch" => {
                    #[allow(non_camel_case_types)]
                    struct UpdateBranchSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::UpdateBranchRequest>
                    for UpdateBranchSvc<T> {
                        type Response = super::UpdateBranchResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::UpdateBranchRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::update_branch(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = UpdateBranchSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ResolveBranchEntry" => {
                    #[allow(non_camel_case_types)]
                    struct ResolveBranchEntrySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ResolveBranchEntryRequest>
                    for ResolveBranchEntrySvc<T> {
                        type Response = super::ResolveBranchEntryResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ResolveBranchEntryRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::resolve_branch_entry(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ResolveBranchEntrySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/CompileTypeLibrary" => {
                    #[allow(non_camel_case_types)]
                    struct CompileTypeLibrarySvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::CompileTypeLibraryRequest>
                    for CompileTypeLibrarySvc<T> {
                        type Response = super::CompileTypeLibraryResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::CompileTypeLibraryRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::compile_type_library(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = CompileTypeLibrarySvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ResolveType" => {
                    #[allow(non_camel_case_types)]
                    struct ResolveTypeSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ResolveTypeRequest>
                    for ResolveTypeSvc<T> {
                        type Response = super::ResolveTypeResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ResolveTypeRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::resolve_type(&inner, request)
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ResolveTypeSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/GetTypeLibraryDescriptorSet" => {
                    #[allow(non_camel_case_types)]
                    struct GetTypeLibraryDescriptorSetSvc<T: EventModelService>(
                        pub Arc<T>,
                    );
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<
                        super::GetTypeLibraryDescriptorSetRequest,
                    > for GetTypeLibraryDescriptorSetSvc<T> {
                        type Response = super::GetTypeLibraryDescriptorSetResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<
                                super::GetTypeLibraryDescriptorSetRequest,
                            >,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::get_type_library_descriptor_set(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = GetTypeLibraryDescriptorSetSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                "/trogonatlas.api.eventmodel.v1alpha1.EventModelService/ListChannelMessages" => {
                    #[allow(non_camel_case_types)]
                    struct ListChannelMessagesSvc<T: EventModelService>(pub Arc<T>);
                    impl<
                        T: EventModelService,
                    > tonic::server::UnaryService<super::ListChannelMessagesRequest>
                    for ListChannelMessagesSvc<T> {
                        type Response = super::ListChannelMessagesResponse;
                        type Future = BoxFuture<
                            tonic::Response<Self::Response>,
                            tonic::Status,
                        >;
                        fn call(
                            &mut self,
                            request: tonic::Request<super::ListChannelMessagesRequest>,
                        ) -> Self::Future {
                            let inner = Arc::clone(&self.0);
                            let fut = async move {
                                <T as EventModelService>::list_channel_messages(
                                        &inner,
                                        request,
                                    )
                                    .await
                            };
                            Box::pin(fut)
                        }
                    }
                    let accept_compression_encodings = self.accept_compression_encodings;
                    let send_compression_encodings = self.send_compression_encodings;
                    let max_decoding_message_size = self.max_decoding_message_size;
                    let max_encoding_message_size = self.max_encoding_message_size;
                    let inner = self.inner.clone();
                    let fut = async move {
                        let method = ListChannelMessagesSvc(inner);
                        let codec = tonic_prost::ProstCodec::default();
                        let mut grpc = tonic::server::Grpc::new(codec)
                            .apply_compression_config(
                                accept_compression_encodings,
                                send_compression_encodings,
                            )
                            .apply_max_message_size_config(
                                max_decoding_message_size,
                                max_encoding_message_size,
                            );
                        let res = grpc.unary(method, req).await;
                        Ok(res)
                    };
                    Box::pin(fut)
                }
                _ => {
                    Box::pin(async move {
                        let mut response = http::Response::new(
                            tonic::body::Body::default(),
                        );
                        let headers = response.headers_mut();
                        headers
                            .insert(
                                tonic::Status::GRPC_STATUS,
                                (tonic::Code::Unimplemented as i32).into(),
                            );
                        headers
                            .insert(
                                http::header::CONTENT_TYPE,
                                tonic::metadata::GRPC_CONTENT_TYPE,
                            );
                        Ok(response)
                    })
                }
            }
        }
    }
    impl<T> Clone for EventModelServiceServer<T> {
        fn clone(&self) -> Self {
            let inner = self.inner.clone();
            Self {
                inner,
                accept_compression_encodings: self.accept_compression_encodings,
                send_compression_encodings: self.send_compression_encodings,
                max_decoding_message_size: self.max_decoding_message_size,
                max_encoding_message_size: self.max_encoding_message_size,
            }
        }
    }
    /// Generated gRPC service name
    pub const SERVICE_NAME: &str = "trogonatlas.api.eventmodel.v1alpha1.EventModelService";
    impl<T> tonic::server::NamedService for EventModelServiceServer<T> {
        const NAME: &'static str = SERVICE_NAME;
    }
}
