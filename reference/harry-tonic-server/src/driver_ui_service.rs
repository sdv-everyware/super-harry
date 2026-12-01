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
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::driverui as grpc;
use std::sync::{Arc, Mutex};
use tonic::{async_trait, Request, Response, Status};

pub struct DriverUiServiceImpl<S: DataCallback> {
    service: Arc<Mutex<S>>,
}

impl<S: DataCallback> DriverUiServiceImpl<S> {
    pub fn new(service: Arc<Mutex<S>>) -> Self {
        Self { service }
    }
}

#[async_trait]
impl<S: DataCallback + Send + Sync + 'static> grpc::driver_ui_service_server::DriverUiService
    for DriverUiServiceImpl<S>
{
    async fn heartbeat(
        &self,
        request: Request<grpc::HeartbeatRequest>,
    ) -> Result<Response<grpc::HeartbeatResponse>, Status> {
        let req = request.into_inner();
        let callback = self.service.lock().expect("Cannot lock callback");
        let har_request = har::HeartbeatRequest {
            uptime: req.uptime,
            source: match req.source() {
                grpc::heartbeat_request::Source::Unknown => har::HeartbeatSource::SourceUnknown,
                grpc::heartbeat_request::Source::Android => har::HeartbeatSource::SourceAndroid,
                grpc::heartbeat_request::Source::InstrumentCluster => {
                    har::HeartbeatSource::SourceInstrumentCluster
                }
                grpc::heartbeat_request::Source::CameraService => {
                    har::HeartbeatSource::SourceCameraService
                }
            },
        };
        match callback.heartbeat(har_request) {
            Ok(response) => Ok(Response::new(grpc::HeartbeatResponse {
                status: match response.status {
                    har::HeartbeatResponseStatus::StatusUnknown => {
                        grpc::heartbeat_response::Status::Unknown as i32
                    }
                    har::HeartbeatResponseStatus::StatusOk => {
                        grpc::heartbeat_response::Status::Ok as i32
                    }
                    har::HeartbeatResponseStatus::StatusProcessingError => {
                        grpc::heartbeat_response::Status::ProcessingError as i32
                    }
                },
            })),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    async fn document_switched(
        &self,
        request: Request<grpc::DocumentSwitchedRequest>,
    ) -> Result<Response<grpc::DocumentSwitchedResponse>, Status> {
        let req = request.into_inner();
        let callback = self.service.lock().expect("Cannot lock callback");
        let har_request = har::DocumentSwitchedRequest { document_id: req.document_id };
        match callback.document_switched(har_request) {
            Ok(response) => Ok(Response::new(grpc::DocumentSwitchedResponse {
                status: match response.status {
                    har::DocumentSwitchedResponseStatus::StatusUnknown => {
                        grpc::document_switched_response::Status::Unknown as i32
                    }
                    har::DocumentSwitchedResponseStatus::StatusOk => {
                        grpc::document_switched_response::Status::Ok as i32
                    }
                    har::DocumentSwitchedResponseStatus::StatusProcessingError => {
                        grpc::document_switched_response::Status::ProcessingError as i32
                    }
                },
            })),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    async fn document_updated(
        &self,
        request: Request<grpc::DocumentUpdatedRequest>,
    ) -> Result<Response<grpc::DocumentUpdatedResponse>, Status> {
        let req = request.into_inner();
        let callback = self.service.lock().expect("Cannot lock callback");
        let har_request = har::DocumentUpdatedRequest {
            document_id: req.document_id,
            serialized_document: req.serialized_document,
        };

        match callback.document_updated(har_request) {
            Ok(response) => Ok(Response::new(grpc::DocumentUpdatedResponse {
                status: match response.status {
                    har::DocumentUpdatedResponseStatus::StatusUnknown => {
                        grpc::document_updated_response::Status::Unknown as i32
                    }
                    har::DocumentUpdatedResponseStatus::StatusOk => {
                        grpc::document_updated_response::Status::Ok as i32
                    }
                    har::DocumentUpdatedResponseStatus::StatusProcessingError => {
                        grpc::document_updated_response::Status::ProcessingError as i32
                    }
                },
            })),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    async fn design_token_update(
        &self,
        request: Request<grpc::DesignTokenUpdateRequest>,
    ) -> Result<Response<grpc::DesignTokenUpdateResponse>, Status> {
        let req = request.into_inner();
        let callback = self.service.lock().expect("Cannot lock callback");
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
        match callback.design_token_update(har_request) {
            Ok(_) => Ok(Response::new(grpc::DesignTokenUpdateResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    async fn locale_update(
        &self,
        request: Request<grpc::LocaleUpdateRequest>,
    ) -> Result<Response<grpc::LocaleUpdateResponse>, Status> {
        let req = request.into_inner();
        let callback = self.service.lock().expect("Cannot lock callback");
        let har_request = har::LocaleUpdateRequest { language_tag: req.language_tag };
        match callback.locale_update(har_request) {
            Ok(_) => Ok(Response::new(grpc::LocaleUpdateResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    async fn change_variant(
        &self,
        request: Request<grpc::ChangeVariantRequest>,
    ) -> Result<Response<grpc::ChangeVariantResponse>, Status> {
        let req = request.into_inner();
        let callback = self.service.lock().expect("Cannot lock callback");
        let har_request = har::ChangeVariantRequest {
            node_id: req.node_id,
            variant_spec: req.variant_spec,
            animation_name: if req.animation_name.is_empty() {
                None
            } else {
                Some(req.animation_name)
            },
        };
        match callback.change_variant(har_request) {
            Ok(response) => Ok(Response::new(grpc::ChangeVariantResponse {
                status: match response.status {
                    har::ChangeVariantResponseStatus::StatusUnknown => {
                        grpc::change_variant_response::Status::Unknown as i32
                    }
                    har::ChangeVariantResponseStatus::StatusOk => {
                        grpc::change_variant_response::Status::Ok as i32
                    }
                    har::ChangeVariantResponseStatus::StatusInvalidRequest => {
                        grpc::change_variant_response::Status::InvalidRequest as i32
                    }
                },
            })),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    async fn change_container_configuration(
        &self,
        request: Request<grpc::ChangeContainerConfigurationRequest>,
    ) -> Result<Response<grpc::ChangeContainerConfigurationResponse>, Status> {
        let req = request.into_inner();
        let callback = self.service.lock().expect("Cannot lock callback");
        let har_request = har::ChangeContainerConfigurationRequest {
            display_id: req.display_id,
            width: req.width,
            height: req.height,
            dpi: req.dpi,
        };
        match callback.change_container_configuration(har_request) {
            Ok(response) => Ok(Response::new(grpc::ChangeContainerConfigurationResponse {
                status: match response.status {
                    har::ChangeContainerConfigurationResponseStatus::StatusUnknown => {
                        grpc::change_container_configuration_response::Status::Unknown as i32
                    }
                    har::ChangeContainerConfigurationResponseStatus::StatusOk => {
                        grpc::change_container_configuration_response::Status::Ok as i32
                    }
                    har::ChangeContainerConfigurationResponseStatus::StatusInvalidRequest => {
                        grpc::change_container_configuration_response::Status::InvalidRequest as i32
                    }
                },
            })),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }
}
