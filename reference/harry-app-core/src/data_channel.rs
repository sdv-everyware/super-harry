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

use crate::state::actions::CustomActions;
use har_platform_api::commlib::api::{
    AndroidData, CommunicationData, ContainerConfigurationChange, DesignTokenUpdate,
    DocumentSwitch, DocumentUpdate, GenericResponse, HeartbeatData, LocaleUpdate, VariantSwitch,
};
use har_platform_api::commlib::responder::ChannelResponder;
use har_types::animation::AnimationName;
use harry::reducer::Actions;
use harry_control_api::debug::DebugResponse;
use harry_control_api::driver_ui::{
    ChangeContainerConfigurationRequest, ChangeContainerConfigurationResponse,
    ChangeVariantRequest, ChangeVariantResponse, DesignTokenUpdateRequest,
    DesignTokenUpdateResponse, DocumentSwitchedRequest, DocumentSwitchedResponse,
    DocumentSwitchedResponseStatus, DocumentUpdatedRequest, DocumentUpdatedResponse,
    DocumentUpdatedResponseStatus, HeartbeatRequest, HeartbeatResponse, HeartbeatSource,
    LocaleUpdateRequest, LocaleUpdateResponse,
};
use harry_control_api::vehicle_data::PublishVehicleDataRequest;
pub use harry_control_api::{DataCallback, DebugCallback, DriverUiCallback, VehicleDataCallback};
use std::sync::mpsc::{SendError, Sender};

/// `ChannelAdapter` adapts a channel sender to the `VehicleDataCallback` trait.
/// This allows vehicle data updates to be sent over a channel to the appropriate handler.
#[derive(Clone)]
pub struct ChannelAdapter {
    channel: Sender<Actions<CustomActions>>,
}

impl ChannelAdapter {
    /// Creates a new `ChannelAdapter`.
    ///
    /// # Arguments
    ///
    /// * `channel` - The sender part of a channel for `Actions<CustomActions>`.
    pub fn new(channel: Sender<Actions<CustomActions>>) -> Self {
        Self { channel }
    }

    fn convert_to_action(android_data: AndroidData) -> Actions<CustomActions> {
        let comm_data = CommunicationData::with_data(android_data);
        Actions::CustomAction(CustomActions::GuestStateUpdateAction(comm_data))
    }
    /// Sends a heartbeat timeout event for the given HeartbeatSource.
    ///
    /// # Arguments
    ///
    /// * `heartbeat_source` - The source of the timed out heart beat.
    pub(crate) fn send_guest_disconnected(
        &self,
        heartbeat_source: HeartbeatSource,
    ) -> Result<(), SendError<Actions<CustomActions>>> {
        self.channel.send(Actions::CustomAction(CustomActions::GuestStateUpdateAction(
            CommunicationData {
                connected: false,
                data: Some(AndroidData::Heartbeat(HeartbeatData {
                    uptime: 0,
                    source: heartbeat_source as _,
                })),
            },
        )))
    }
}

impl VehicleDataCallback for ChannelAdapter {
    /// Sends a `PublishVehicleDataRequest` as a `CustomAction` over the channel.
    ///
    /// # Arguments
    ///
    /// * `request` - The vehicle data request to be published.
    ///
    /// # Returns
    ///
    /// * `Ok(())` if the message was sent successfully.
    /// * `Err(String)` if the message could not be sent.
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        if let Err(err) = self
            .channel
            .send(Actions::CustomAction(CustomActions::ProcessVehicleDataUpdate(request)))
        {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(())
        }
    }
}

impl DriverUiCallback for ChannelAdapter {
    fn heartbeat(&self, request: HeartbeatRequest) -> Result<HeartbeatResponse, String> {
        let data = HeartbeatData { uptime: request.uptime as u128, source: request.source as i32 };
        let action = Self::convert_to_action(AndroidData::Heartbeat(data));
        if let Err(err) = self.channel.send(action) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(HeartbeatResponse {
                status: harry_control_api::driver_ui::HeartbeatResponseStatus::StatusOk,
            })
        }
    }

    fn document_switched(
        &self,
        request: DocumentSwitchedRequest,
    ) -> Result<DocumentSwitchedResponse, String> {
        let data = DocumentSwitch { document_id: request.document_id };
        let (responder, receiver) = ChannelResponder::create_with_receiver();
        let comm_data = AndroidData::DocumentSwitch(data, responder);
        if let Err(err) = self.channel.send(Self::convert_to_action(comm_data)) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            let status = match receiver.recv() {
                Ok(response) => match response {
                    GenericResponse::Ok => DocumentSwitchedResponseStatus::StatusOk,
                    GenericResponse::ErrorProcessingRequest => {
                        DocumentSwitchedResponseStatus::StatusProcessingError
                    }
                },
                Err(_err) => DocumentSwitchedResponseStatus::StatusUnknown,
            };
            Ok(DocumentSwitchedResponse { status })
        }
    }

    fn document_updated(
        &self,
        request: DocumentUpdatedRequest,
    ) -> Result<DocumentUpdatedResponse, String> {
        let data =
            DocumentUpdate { document_id: request.document_id, bytes: request.serialized_document };
        let (responder, receiver) = ChannelResponder::create_with_receiver();
        let comm_data = AndroidData::DocumentUpdate(data, responder);
        if let Err(err) = self.channel.send(Self::convert_to_action(comm_data)) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            let status = match receiver.recv() {
                Ok(response) => match response {
                    GenericResponse::Ok => DocumentUpdatedResponseStatus::StatusOk,
                    GenericResponse::ErrorProcessingRequest => {
                        DocumentUpdatedResponseStatus::StatusProcessingError
                    }
                },
                Err(_err) => DocumentUpdatedResponseStatus::StatusUnknown,
            };
            Ok(DocumentUpdatedResponse { status })
        }
    }

    fn design_token_update(
        &self,
        request: DesignTokenUpdateRequest,
    ) -> Result<DesignTokenUpdateResponse, String> {
        let color_tokens = request
            .color_tokens
            .into_iter()
            .map(|(k, v)| {
                (
                    k,
                    dc_bundle::color::Color {
                        r: v.r,
                        g: v.g,
                        b: v.b,
                        a: v.a,
                        ..Default::default()
                    },
                )
            })
            .collect();
        let data = DesignTokenUpdate {
            theme: request.theme,
            variable_mode: request.variable_mode,
            color_tokens,
        };
        let comm_data = AndroidData::DesignTokenUpdate(data);
        if let Err(err) = self.channel.send(Self::convert_to_action(comm_data)) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(DesignTokenUpdateResponse {})
        }
    }

    fn locale_update(&self, request: LocaleUpdateRequest) -> Result<LocaleUpdateResponse, String> {
        let data = LocaleUpdate { language_tag: request.language_tag };
        let comm_data = AndroidData::LocaleUpdate(data);
        if let Err(err) = self.channel.send(Self::convert_to_action(comm_data)) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(LocaleUpdateResponse {})
        }
    }

    fn change_variant(
        &self,
        request: ChangeVariantRequest,
    ) -> Result<ChangeVariantResponse, String> {
        let data = VariantSwitch {
            node_id: request.node_id,
            variant_spec: request.variant_spec,
            animation_name: request
                .animation_name
                .filter(|s| !s.is_empty())
                .map(AnimationName::from),
        };
        let comm_data = AndroidData::VariantSwitch(data);
        if let Err(err) = self.channel.send(Self::convert_to_action(comm_data)) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(ChangeVariantResponse {
                status: harry_control_api::driver_ui::ChangeVariantResponseStatus::StatusOk,
            })
        }
    }

    fn change_container_configuration(
        &self,
        request: ChangeContainerConfigurationRequest,
    ) -> Result<ChangeContainerConfigurationResponse, String> {
        let data = ContainerConfigurationChange {
            display_id: request.display_id,
            width: request.width,
            height: request.height,
            dpi: request.dpi,
        };
        let comm_data = AndroidData::ContainerConfigurationChange(data);
        if let Err(err) = self.channel.send(Self::convert_to_action(comm_data)) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(ChangeContainerConfigurationResponse {
                status:
                    harry_control_api::driver_ui::ChangeContainerConfigurationResponseStatus::StatusOk,
            })
        }
    }
}

impl DebugCallback for ChannelAdapter {
    fn move_buggy(
        &self,
        request: harry_control_api::debug::MoveBuggyRequest,
    ) -> Result<harry_control_api::debug::DebugResponse, String> {
        let (x, y, telltale) = (request.x, request.y, request.telltale_name);

        if let Err(err) = self.channel.send(Actions::CustomAction(CustomActions::MoveBuggy {
            x: Some(x),
            y: Some(y),
            telltale,
        })) {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(DebugResponse { status: harry_control_api::debug::DebugResponseStatus::StatusOk })
        }
    }

    fn set_debug_outlines(
        &self,
        request: harry_control_api::debug::SetDebugOutlinesRequest,
    ) -> Result<harry_control_api::debug::DebugResponse, String> {
        if let Err(err) =
            self.channel.send(Actions::CustomAction(CustomActions::SetDebugOutlines(request)))
        {
            log::warn!("Error delivering message");
            Err(format!("Error delivering message. Error: {:?}", err))
        } else {
            Ok(DebugResponse { status: harry_control_api::debug::DebugResponseStatus::StatusOk })
        }
    }
}
