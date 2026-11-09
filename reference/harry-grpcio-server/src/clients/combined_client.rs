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

use super::debug_client::DebugClient;
use super::driver_ui_client::DriverUiClient;
use super::vehicle_data_client::VehicleDataGrpcioClient;
use crate::channel::build_channel;
use harry_control_api::debug::{DebugResponse, MoveBuggyRequest, SetDebugOutlinesRequest};
use harry_control_api::driver_ui::{
    ChangeContainerConfigurationRequest, ChangeContainerConfigurationResponse,
    ChangeVariantRequest, ChangeVariantResponse, DesignTokenUpdateRequest,
    DesignTokenUpdateResponse, DocumentSwitchedRequest, DocumentSwitchedResponse,
    DocumentUpdatedRequest, DocumentUpdatedResponse, HeartbeatRequest, HeartbeatResponse,
    LocaleUpdateRequest, LocaleUpdateResponse,
};
use harry_control_api::vehicle_data::PublishVehicleDataRequest;
use harry_control_api::{DebugCallback, DriverUiCallback, VehicleDataCallback};

/// A gRPC client that combines the vehicle data and driver UI services.
pub struct CombinedClient {
    vehicle_data_client: VehicleDataGrpcioClient,
    driver_ui_client: DriverUiClient,
    debug_client: DebugClient,
}

impl CombinedClient {
    /// Connects to the vehicle data and driver UI services.
    pub fn connect(dst: &str) -> Self {
        Self::with_channel(build_channel().connect(dst))
    }

    /// Connects to all services via the given channel.
    pub fn with_channel(channel: grpcio::Channel) -> Self {
        let vehicle_data_client = VehicleDataGrpcioClient::with_channel(channel.clone());
        let driver_ui_client = DriverUiClient::with_channel(channel.clone());
        let debug_client = DebugClient::with_channel(channel);
        Self { vehicle_data_client, driver_ui_client, debug_client }
    }
}

impl VehicleDataCallback for CombinedClient {
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        self.vehicle_data_client.publish_vehicle_data(request)
    }
}

impl DriverUiCallback for CombinedClient {
    fn heartbeat(&self, request: HeartbeatRequest) -> Result<HeartbeatResponse, String> {
        self.driver_ui_client.heartbeat(request)
    }

    fn document_switched(
        &self,
        request: DocumentSwitchedRequest,
    ) -> Result<DocumentSwitchedResponse, String> {
        self.driver_ui_client.document_switched(request)
    }

    fn document_updated(
        &self,
        request: DocumentUpdatedRequest,
    ) -> Result<DocumentUpdatedResponse, String> {
        self.driver_ui_client.document_updated(request)
    }

    fn design_token_update(
        &self,
        request: DesignTokenUpdateRequest,
    ) -> Result<DesignTokenUpdateResponse, String> {
        self.driver_ui_client.design_token_update(request)
    }

    fn locale_update(&self, request: LocaleUpdateRequest) -> Result<LocaleUpdateResponse, String> {
        self.driver_ui_client.locale_update(request)
    }

    fn change_variant(
        &self,
        request: ChangeVariantRequest,
    ) -> Result<ChangeVariantResponse, String> {
        self.driver_ui_client.change_variant(request)
    }

    fn change_container_configuration(
        &self,
        request: ChangeContainerConfigurationRequest,
    ) -> Result<ChangeContainerConfigurationResponse, String> {
        self.driver_ui_client.change_container_configuration(request)
    }
}

impl DebugCallback for CombinedClient {
    fn move_buggy(&self, request: MoveBuggyRequest) -> Result<DebugResponse, String> {
        self.debug_client.move_buggy(request)
    }

    fn set_debug_outlines(
        &self,
        request: SetDebugOutlinesRequest,
    ) -> Result<DebugResponse, String> {
        self.debug_client.set_debug_outlines(request)
    }
}
