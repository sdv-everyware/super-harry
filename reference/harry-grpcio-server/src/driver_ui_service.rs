/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! This module provides a gRPC service for the Driver UI.

use harry_control_api::driver_ui as har;
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::driverui as grpc;
use harry_vehicle_data_grpc::driverui_grpc::DriverUiService;

/// A gRPC service that wraps the HAR Driver UI service.
#[derive(Clone)]
pub struct DriverUiGrpcioService<S: DataCallback> {
    service: S,
}

impl<S: DataCallback> DriverUiGrpcioService<S> {
    /// Creates a new `DriverUiGrpcioService`.
    pub fn new(service: S) -> Self {
        Self { service }
    }
}

impl<S: DataCallback + Send + Sync + Clone + 'static> DriverUiService for DriverUiGrpcioService<S> {
    /// Receives heartbeat messages from clients.
    fn heartbeat(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::HeartbeatRequest,
        sink: ::grpcio::UnarySink<grpc::HeartbeatResponse>,
    ) {
        let source = match req.source.enum_value() {
            Ok(grpc::heartbeat_request::Source::SOURCE_UNKNOWN) => {
                har::HeartbeatSource::SourceUnknown
            }
            Ok(grpc::heartbeat_request::Source::SOURCE_ANDROID) => {
                har::HeartbeatSource::SourceAndroid
            }
            Ok(grpc::heartbeat_request::Source::SOURCE_INSTRUMENT_CLUSTER) => {
                har::HeartbeatSource::SourceInstrumentCluster
            }
            Ok(grpc::heartbeat_request::Source::SOURCE_CAMERA_SERVICE) => {
                har::HeartbeatSource::SourceCameraService
            }
            _ => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    "Unexpected source value".to_string(),
                ));
                return;
            }
        };
        let har_request = har::HeartbeatRequest { uptime: req.uptime, source };
        match self.service.heartbeat(har_request) {
            Ok(response) => {
                let mut grpc_response = grpc::HeartbeatResponse::new();
                grpc_response.status = match response.status {
                    har::HeartbeatResponseStatus::StatusUnknown => {
                        grpc::heartbeat_response::Status::STATUS_UNKNOWN
                    }
                    har::HeartbeatResponseStatus::StatusOk => {
                        grpc::heartbeat_response::Status::STATUS_OK
                    }
                    har::HeartbeatResponseStatus::StatusProcessingError => {
                        grpc::heartbeat_response::Status::STATUS_PROCESSING_ERROR
                    }
                }
                .into();
                sink.success(grpc_response);
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }

    /// Called when the document is switched.
    fn document_switched(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::DocumentSwitchedRequest,
        sink: ::grpcio::UnarySink<grpc::DocumentSwitchedResponse>,
    ) {
        let har_request = har::DocumentSwitchedRequest { document_id: req.document_id };
        match self.service.document_switched(har_request) {
            Ok(response) => {
                let mut grpc_response = grpc::DocumentSwitchedResponse::new();
                grpc_response.status = match response.status {
                    har::DocumentSwitchedResponseStatus::StatusUnknown => {
                        grpc::document_switched_response::Status::STATUS_UNKNOWN
                    }
                    har::DocumentSwitchedResponseStatus::StatusOk => {
                        grpc::document_switched_response::Status::STATUS_OK
                    }
                    har::DocumentSwitchedResponseStatus::StatusProcessingError => {
                        grpc::document_switched_response::Status::STATUS_PROCESSING_ERROR
                    }
                }
                .into();
                sink.success(grpc_response);
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }

    /// Called when the document is updated.
    fn document_updated(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::DocumentUpdatedRequest,
        sink: ::grpcio::UnarySink<grpc::DocumentUpdatedResponse>,
    ) {
        let har_request = har::DocumentUpdatedRequest {
            document_id: req.document_id,
            serialized_document: req.serialized_document,
        };
        match self.service.document_updated(har_request) {
            Ok(response) => {
                let mut grpc_response = grpc::DocumentUpdatedResponse::new();
                grpc_response.status = match response.status {
                    har::DocumentUpdatedResponseStatus::StatusUnknown => {
                        grpc::document_updated_response::Status::STATUS_UNKNOWN
                    }
                    har::DocumentUpdatedResponseStatus::StatusOk => {
                        grpc::document_updated_response::Status::STATUS_OK
                    }
                    har::DocumentUpdatedResponseStatus::StatusProcessingError => {
                        grpc::document_updated_response::Status::STATUS_PROCESSING_ERROR
                    }
                }
                .into();
                sink.success(grpc_response);
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }

    /// Called when the design tokens are updated.
    fn design_token_update(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::DesignTokenUpdateRequest,
        sink: ::grpcio::UnarySink<grpc::DesignTokenUpdateResponse>,
    ) {
        let color_tokens = req
            .color_tokens
            .into_iter()
            .map(|(k, v)| (k, har::Color { r: v.r, g: v.g, b: v.b, a: v.a }))
            .collect();
        let har_request = har::DesignTokenUpdateRequest {
            theme: req.theme,
            variable_mode: req.variable_mode,
            color_tokens,
        };
        match self.service.design_token_update(har_request) {
            Ok(_) => {
                sink.success(grpc::DesignTokenUpdateResponse::new());
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }

    /// Called when the locale is updated.
    fn locale_update(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::LocaleUpdateRequest,
        sink: ::grpcio::UnarySink<grpc::LocaleUpdateResponse>,
    ) {
        let har_request = har::LocaleUpdateRequest { language_tag: req.language_tag };
        match self.service.locale_update(har_request) {
            Ok(_) => {
                sink.success(grpc::LocaleUpdateResponse::new());
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }

    /// Called when the variant is changed.
    fn change_variant(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::ChangeVariantRequest,
        sink: ::grpcio::UnarySink<grpc::ChangeVariantResponse>,
    ) {
        let har_request = har::ChangeVariantRequest {
            node_id: req.node_id,
            variant_spec: req.variant_spec,
            animation_name: if req.animation_name.is_empty() {
                None
            } else {
                Some(req.animation_name)
            },
        };
        match self.service.change_variant(har_request) {
            Ok(response) => {
                let mut grpc_response = grpc::ChangeVariantResponse::new();
                grpc_response.status = match response.status {
                    har::ChangeVariantResponseStatus::StatusUnknown => {
                        grpc::change_variant_response::Status::STATUS_UNKNOWN
                    }
                    har::ChangeVariantResponseStatus::StatusOk => {
                        grpc::change_variant_response::Status::STATUS_OK
                    }
                    har::ChangeVariantResponseStatus::StatusInvalidRequest => {
                        grpc::change_variant_response::Status::STATUS_INVALID_REQUEST
                    }
                }
                .into();
                sink.success(grpc_response);
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }

    /// Called when the container configuration is changed.
    fn change_container_configuration(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::ChangeContainerConfigurationRequest,
        sink: ::grpcio::UnarySink<grpc::ChangeContainerConfigurationResponse>,
    ) {
        let har_request = har::ChangeContainerConfigurationRequest {
            display_id: req.display_id,
            width: req.width,
            height: req.height,
            dpi: req.dpi,
        };
        match self.service.change_container_configuration(har_request) {
            Ok(response) => {
                let mut grpc_response = grpc::ChangeContainerConfigurationResponse::new();
                grpc_response.status = match response.status {
                    har::ChangeContainerConfigurationResponseStatus::StatusUnknown => {
                        grpc::change_container_configuration_response::Status::STATUS_UNKNOWN
                    }
                    har::ChangeContainerConfigurationResponseStatus::StatusOk => {
                        grpc::change_container_configuration_response::Status::STATUS_OK
                    }
                    har::ChangeContainerConfigurationResponseStatus::StatusInvalidRequest => {
                        grpc::change_container_configuration_response::Status::STATUS_INVALID_REQUEST
                    }
                }
                .into();
                sink.success(grpc_response);
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }
}
