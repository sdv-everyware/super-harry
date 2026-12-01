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

use crate::channel::build_channel;
use harry_control_api::driver_ui as har;
use harry_control_api::DriverUiCallback;
use harry_vehicle_data_grpc::driverui as grpc;
use harry_vehicle_data_grpc::driverui_grpc::DriverUiServiceClient;

/// A gRPC client for the driver UI service.
pub struct DriverUiClient {
    client: DriverUiServiceClient,
}

impl DriverUiClient {
    /// Connects to the vehicle data service.
    pub fn connect(dst: &str) -> Self {
        Self::with_channel(build_channel().connect(dst))
    }

    /// Connects to the driver UI service via the given channel.
    pub fn with_channel(channel: grpcio::Channel) -> Self {
        let client = DriverUiServiceClient::new(channel);
        Self { client }
    }
}

impl DriverUiCallback for DriverUiClient {
    fn heartbeat(&self, request: har::HeartbeatRequest) -> Result<har::HeartbeatResponse, String> {
        let grpc_req = grpc::HeartbeatRequest {
            uptime: request.uptime,
            source: match request.source {
                har::HeartbeatSource::SourceUnknown => {
                    grpc::heartbeat_request::Source::SOURCE_UNKNOWN
                }
                har::HeartbeatSource::SourceAndroid => {
                    grpc::heartbeat_request::Source::SOURCE_ANDROID
                }
                har::HeartbeatSource::SourceInstrumentCluster => {
                    grpc::heartbeat_request::Source::SOURCE_INSTRUMENT_CLUSTER
                }
                har::HeartbeatSource::SourceCameraService => {
                    grpc::heartbeat_request::Source::SOURCE_CAMERA_SERVICE
                }
            }
            .into(),
            ..Default::default()
        };
        let response = self.client.heartbeat(&grpc_req).map_err(|e| e.to_string())?;
        Ok(har::HeartbeatResponse {
            status: match response.status.enum_value() {
                Ok(grpc::heartbeat_response::Status::STATUS_UNKNOWN) => {
                    har::HeartbeatResponseStatus::StatusUnknown
                }
                Ok(grpc::heartbeat_response::Status::STATUS_OK) => {
                    har::HeartbeatResponseStatus::StatusOk
                }
                Ok(grpc::heartbeat_response::Status::STATUS_PROCESSING_ERROR) => {
                    har::HeartbeatResponseStatus::StatusProcessingError
                }
                Err(e) => {
                    return Err(format!("Unknown status: {e:?}"));
                }
            },
        })
    }

    fn document_switched(
        &self,
        request: har::DocumentSwitchedRequest,
    ) -> Result<har::DocumentSwitchedResponse, String> {
        let grpc_req = grpc::DocumentSwitchedRequest {
            document_id: request.document_id,
            ..Default::default()
        };
        let response = self.client.document_switched(&grpc_req).map_err(|e| e.to_string())?;
        Ok(har::DocumentSwitchedResponse {
            status: match response.status.enum_value() {
                Ok(grpc::document_switched_response::Status::STATUS_UNKNOWN) => {
                    har::DocumentSwitchedResponseStatus::StatusUnknown
                }
                Ok(grpc::document_switched_response::Status::STATUS_OK) => {
                    har::DocumentSwitchedResponseStatus::StatusOk
                }
                Ok(grpc::document_switched_response::Status::STATUS_PROCESSING_ERROR) => {
                    har::DocumentSwitchedResponseStatus::StatusProcessingError
                }
                Err(e) => {
                    return Err(format!("Unknown status: {e:?}"));
                }
            },
        })
    }

    fn document_updated(
        &self,
        request: har::DocumentUpdatedRequest,
    ) -> Result<har::DocumentUpdatedResponse, String> {
        let grpc_req = grpc::DocumentUpdatedRequest {
            document_id: request.document_id,
            serialized_document: request.serialized_document,
            ..Default::default()
        };
        let response = self.client.document_updated(&grpc_req).map_err(|e| e.to_string())?;
        Ok(har::DocumentUpdatedResponse {
            status: match response.status.enum_value() {
                Ok(grpc::document_updated_response::Status::STATUS_UNKNOWN) => {
                    har::DocumentUpdatedResponseStatus::StatusUnknown
                }
                Ok(grpc::document_updated_response::Status::STATUS_OK) => {
                    har::DocumentUpdatedResponseStatus::StatusOk
                }
                Ok(grpc::document_updated_response::Status::STATUS_PROCESSING_ERROR) => {
                    har::DocumentUpdatedResponseStatus::StatusProcessingError
                }
                Err(e) => {
                    return Err(format!("Unknown status: {e:?}"));
                }
            },
        })
    }

    fn design_token_update(
        &self,
        request: har::DesignTokenUpdateRequest,
    ) -> Result<har::DesignTokenUpdateResponse, String> {
        let grpc_req = grpc::DesignTokenUpdateRequest {
            theme: request.theme,
            variable_mode: request.variable_mode,
            ..Default::default()
        };
        self.client.design_token_update(&grpc_req).map_err(|e| e.to_string())?;
        Ok(har::DesignTokenUpdateResponse {})
    }

    fn locale_update(
        &self,
        request: har::LocaleUpdateRequest,
    ) -> Result<har::LocaleUpdateResponse, String> {
        let grpc_req =
            grpc::LocaleUpdateRequest { language_tag: request.language_tag, ..Default::default() };
        self.client.locale_update(&grpc_req).map_err(|e| e.to_string())?;
        Ok(har::LocaleUpdateResponse {})
    }

    fn change_variant(
        &self,
        request: har::ChangeVariantRequest,
    ) -> Result<har::ChangeVariantResponse, String> {
        let grpc_req = grpc::ChangeVariantRequest {
            node_id: request.node_id,
            variant_spec: request.variant_spec,
            animation_name: request.animation_name.unwrap_or_default(),
            ..Default::default()
        };
        let response = self.client.change_variant(&grpc_req).map_err(|e| e.to_string())?;
        Ok(har::ChangeVariantResponse {
            status: match response.status.enum_value() {
                Ok(grpc::change_variant_response::Status::STATUS_UNKNOWN) => {
                    har::ChangeVariantResponseStatus::StatusUnknown
                }
                Ok(grpc::change_variant_response::Status::STATUS_OK) => {
                    har::ChangeVariantResponseStatus::StatusOk
                }
                Ok(grpc::change_variant_response::Status::STATUS_INVALID_REQUEST) => {
                    har::ChangeVariantResponseStatus::StatusInvalidRequest
                }
                Err(e) => {
                    return Err(format!("Unknown status: {e:?}"));
                }
            },
        })
    }

    fn change_container_configuration(
        &self,
        request: har::ChangeContainerConfigurationRequest,
    ) -> Result<har::ChangeContainerConfigurationResponse, String> {
        let grpc_req = grpc::ChangeContainerConfigurationRequest {
            display_id: request.display_id,
            width: request.width,
            height: request.height,
            dpi: request.dpi,
            ..Default::default()
        };
        let response =
            self.client.change_container_configuration(&grpc_req).map_err(|e| e.to_string())?;
        Ok(har::ChangeContainerConfigurationResponse {
            status: match response.status.enum_value() {
                Ok(grpc::change_container_configuration_response::Status::STATUS_UNKNOWN) => {
                    har::ChangeContainerConfigurationResponseStatus::StatusUnknown
                }
                Ok(grpc::change_container_configuration_response::Status::STATUS_OK) => {
                    har::ChangeContainerConfigurationResponseStatus::StatusOk
                }
                Ok(
                    grpc::change_container_configuration_response::Status::STATUS_INVALID_REQUEST,
                ) => har::ChangeContainerConfigurationResponseStatus::StatusInvalidRequest,
                Err(e) => {
                    return Err(format!("Unknown status: {e:?}"));
                }
            },
        })
    }
}
