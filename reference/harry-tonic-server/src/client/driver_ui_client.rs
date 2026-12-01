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

use harry_control_api::driver_ui as har;
use harry_control_api::driver_ui::MAX_DOCUMENT_SIZE;
use harry_control_api::DriverUiCallback;
use harry_vehicle_data_grpc::driverui as grpc;
use tonic::transport::Channel;

/// A gRPC client for the driver UI service.
pub struct DriverUiClient {
    driver_ui_client: grpc::driver_ui_service_client::DriverUiServiceClient<Channel>,
}

impl DriverUiClient {
    /// Connects to the driver UI service.
    pub async fn connect<D>(dst: D) -> Result<Self, tonic::transport::Error>
    where
        D: TryInto<tonic::transport::Endpoint> + Clone,
        D::Error: Into<tonic::codegen::StdError>,
    {
        let driver_ui_client = grpc::driver_ui_service_client::DriverUiServiceClient::connect(dst)
            .await?
            // Set the maximum size of a message the server can receive.
            .max_decoding_message_size(MAX_DOCUMENT_SIZE)
            // Set the maximum size of a message the server can send.
            .max_encoding_message_size(MAX_DOCUMENT_SIZE);
        Ok(Self { driver_ui_client })
    }
}

impl DriverUiCallback for DriverUiClient {
    fn heartbeat(&self, request: har::HeartbeatRequest) -> Result<har::HeartbeatResponse, String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.driver_ui_client.clone();
                let grpc_req = grpc::HeartbeatRequest {
                    uptime: request.uptime,
                    source: match request.source {
                        har::HeartbeatSource::SourceUnknown => {
                            grpc::heartbeat_request::Source::Unknown as i32
                        }
                        har::HeartbeatSource::SourceAndroid => {
                            grpc::heartbeat_request::Source::Android as i32
                        }
                        har::HeartbeatSource::SourceInstrumentCluster => {
                            grpc::heartbeat_request::Source::InstrumentCluster as i32
                        }
                        har::HeartbeatSource::SourceCameraService => {
                            grpc::heartbeat_request::Source::CameraService as i32
                        }
                    },
                };
                let response =
                    client.heartbeat(grpc_req).await.map_err(|e| e.to_string())?.into_inner();
                Ok(har::HeartbeatResponse {
                    status: match grpc::heartbeat_response::Status::from_i32(response.status) {
                        Some(grpc::heartbeat_response::Status::Unknown) => {
                            har::HeartbeatResponseStatus::StatusUnknown
                        }
                        Some(grpc::heartbeat_response::Status::Ok) => {
                            har::HeartbeatResponseStatus::StatusOk
                        }
                        Some(grpc::heartbeat_response::Status::ProcessingError) => {
                            har::HeartbeatResponseStatus::StatusProcessingError
                        }
                        None => har::HeartbeatResponseStatus::StatusUnknown,
                    },
                })
            })
        })
    }

    fn document_switched(
        &self,
        request: har::DocumentSwitchedRequest,
    ) -> Result<har::DocumentSwitchedResponse, String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.driver_ui_client.clone();
                let grpc_req = grpc::DocumentSwitchedRequest { document_id: request.document_id };
                let response = client
                    .document_switched(grpc_req)
                    .await
                    .map_err(|e| e.to_string())?
                    .into_inner();
                Ok(har::DocumentSwitchedResponse {
                    status: match grpc::document_switched_response::Status::from_i32(
                        response.status,
                    ) {
                        Some(grpc::document_switched_response::Status::Unknown) => {
                            har::DocumentSwitchedResponseStatus::StatusUnknown
                        }
                        Some(grpc::document_switched_response::Status::Ok) => {
                            har::DocumentSwitchedResponseStatus::StatusOk
                        }
                        Some(grpc::document_switched_response::Status::ProcessingError) => {
                            har::DocumentSwitchedResponseStatus::StatusProcessingError
                        }
                        None => har::DocumentSwitchedResponseStatus::StatusUnknown,
                    },
                })
            })
        })
    }

    fn document_updated(
        &self,
        request: har::DocumentUpdatedRequest,
    ) -> Result<har::DocumentUpdatedResponse, String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.driver_ui_client.clone();
                let grpc_req = grpc::DocumentUpdatedRequest {
                    document_id: request.document_id,
                    serialized_document: request.serialized_document,
                };
                let response = client
                    .document_updated(grpc_req)
                    .await
                    .map_err(|e| e.to_string())?
                    .into_inner();
                Ok(har::DocumentUpdatedResponse {
                    status: match grpc::document_updated_response::Status::from_i32(response.status)
                    {
                        Some(grpc::document_updated_response::Status::Unknown) => {
                            har::DocumentUpdatedResponseStatus::StatusUnknown
                        }
                        Some(grpc::document_updated_response::Status::Ok) => {
                            har::DocumentUpdatedResponseStatus::StatusOk
                        }
                        Some(grpc::document_updated_response::Status::ProcessingError) => {
                            har::DocumentUpdatedResponseStatus::StatusProcessingError
                        }
                        None => har::DocumentUpdatedResponseStatus::StatusUnknown,
                    },
                })
            })
        })
    }

    fn design_token_update(
        &self,
        request: har::DesignTokenUpdateRequest,
    ) -> Result<har::DesignTokenUpdateResponse, String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.driver_ui_client.clone();
                let color_tokens = request
                    .color_tokens
                    .into_iter()
                    .map(|(k, v)| (k, grpc::Color { r: v.r, g: v.g, b: v.b, a: v.a }))
                    .collect();
                let grpc_req = grpc::DesignTokenUpdateRequest {
                    theme: request.theme,
                    variable_mode: request.variable_mode,
                    color_tokens,
                };
                client.design_token_update(grpc_req).await.map_err(|e| e.to_string())?;
                Ok(har::DesignTokenUpdateResponse {})
            })
        })
    }

    fn locale_update(
        &self,
        request: har::LocaleUpdateRequest,
    ) -> Result<har::LocaleUpdateResponse, String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.driver_ui_client.clone();
                let grpc_req = grpc::LocaleUpdateRequest { language_tag: request.language_tag };
                client.locale_update(grpc_req).await.map_err(|e| e.to_string())?;
                Ok(har::LocaleUpdateResponse {})
            })
        })
    }

    fn change_variant(
        &self,
        request: har::ChangeVariantRequest,
    ) -> Result<har::ChangeVariantResponse, String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.driver_ui_client.clone();
                let grpc_req = grpc::ChangeVariantRequest {
                    node_id: request.node_id,
                    variant_spec: request.variant_spec,
                    animation_name: request.animation_name.unwrap_or_default(),
                };
                let response =
                    client.change_variant(grpc_req).await.map_err(|e| e.to_string())?.into_inner();
                Ok(har::ChangeVariantResponse {
                    status: match grpc::change_variant_response::Status::from_i32(response.status) {
                        Some(grpc::change_variant_response::Status::Unknown) => {
                            har::ChangeVariantResponseStatus::StatusUnknown
                        }
                        Some(grpc::change_variant_response::Status::Ok) => {
                            har::ChangeVariantResponseStatus::StatusOk
                        }
                        Some(grpc::change_variant_response::Status::InvalidRequest) => {
                            har::ChangeVariantResponseStatus::StatusInvalidRequest
                        }
                        None => har::ChangeVariantResponseStatus::StatusUnknown,
                    },
                })
            })
        })
    }

    fn change_container_configuration(
        &self,
        request: har::ChangeContainerConfigurationRequest,
    ) -> Result<har::ChangeContainerConfigurationResponse, String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.driver_ui_client.clone();
                let grpc_req = grpc::ChangeContainerConfigurationRequest {
                    display_id: request.display_id,
                    width: request.width,
                    height: request.height,
                    dpi: request.dpi,
                };
                let response = client
                    .change_container_configuration(grpc_req)
                    .await
                    .map_err(|e| e.to_string())?
                    .into_inner();
                Ok(har::ChangeContainerConfigurationResponse {
                    status: match grpc::change_container_configuration_response::Status::from_i32(
                        response.status,
                    ) {
                        Some(grpc::change_container_configuration_response::Status::Unknown) => {
                            har::ChangeContainerConfigurationResponseStatus::StatusUnknown
                        }
                        Some(grpc::change_container_configuration_response::Status::Ok) => {
                            har::ChangeContainerConfigurationResponseStatus::StatusOk
                        }
                        Some(
                            grpc::change_container_configuration_response::Status::InvalidRequest,
                        ) => har::ChangeContainerConfigurationResponseStatus::StatusInvalidRequest,
                        None => har::ChangeContainerConfigurationResponseStatus::StatusUnknown,
                    },
                })
            })
        })
    }
}
