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

//! This crate provides abstractions for vehicle data used in the harry-app reference
//! implementation. It defines the core traits and data structures for vehicle data.

use crate::driver_ui::{
    ChangeContainerConfigurationRequest, ChangeContainerConfigurationResponse,
    ChangeVariantRequest, ChangeVariantResponse, DesignTokenUpdateRequest,
    DesignTokenUpdateResponse, DocumentSwitchedRequest, DocumentSwitchedResponse,
    DocumentUpdatedRequest, DocumentUpdatedResponse, HeartbeatRequest, HeartbeatResponse,
    LocaleUpdateRequest, LocaleUpdateResponse,
};
use crate::vehicle_data::PublishVehicleDataRequest;
use std::sync::Arc;

/// Contains driver UI data structures.
pub mod driver_ui;
/// APIs for services to be started.
pub mod server;
/// Contains vehicle data structures.
pub mod vehicle_data;

/// Contains debug data structures.
pub mod debug;

/// A trait for services to publish data to harry-app.
pub trait DataCallback: VehicleDataCallback + DriverUiCallback + DebugCallback {}

// To make sure when both traits are implemented, the DataCallback is considered implemented too.
impl<T: VehicleDataCallback + DriverUiCallback + DebugCallback> DataCallback for T {}

/// A trait for services to publish vehicle data to harry-app.
pub trait VehicleDataCallback {
    /// Publishes a vehicle data update.
    ///
    /// # Arguments
    ///
    /// * `request` - The vehicle data to publish.
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String>;
}

/// A trait for services to handle Driver UI updates.
pub trait DriverUiCallback {
    /// Handles a heartbeat request.
    fn heartbeat(&self, request: HeartbeatRequest) -> Result<HeartbeatResponse, String>;
    /// Handles a document switched request.
    fn document_switched(
        &self,
        request: DocumentSwitchedRequest,
    ) -> Result<DocumentSwitchedResponse, String>;
    /// Handles a document updated request.
    fn document_updated(
        &self,
        request: DocumentUpdatedRequest,
    ) -> Result<DocumentUpdatedResponse, String>;
    /// Handles a design token update request.
    fn design_token_update(
        &self,
        request: DesignTokenUpdateRequest,
    ) -> Result<DesignTokenUpdateResponse, String>;
    /// Handles a locale update request.
    fn locale_update(&self, request: LocaleUpdateRequest) -> Result<LocaleUpdateResponse, String>;
    /// Handles a change variant request.
    fn change_variant(
        &self,
        request: ChangeVariantRequest,
    ) -> Result<ChangeVariantResponse, String>;
    /// Handles a change container configuration request.
    fn change_container_configuration(
        &self,
        request: ChangeContainerConfigurationRequest,
    ) -> Result<ChangeContainerConfigurationResponse, String>;
}

/// A trait for services to handle Debug updates.
pub trait DebugCallback {
    /// Handles a move buggy request.
    fn move_buggy(&self, request: debug::MoveBuggyRequest) -> Result<debug::DebugResponse, String>;
    /// Handles a set debug outlines request.
    fn set_debug_outlines(
        &self,
        request: debug::SetDebugOutlinesRequest,
    ) -> Result<debug::DebugResponse, String>;
}

impl VehicleDataCallback for Arc<dyn DataCallback + Send + Sync> {
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        (**self).publish_vehicle_data(request)
    }
}

impl DriverUiCallback for Arc<dyn DataCallback + Send + Sync> {
    fn heartbeat(&self, request: HeartbeatRequest) -> Result<HeartbeatResponse, String> {
        (**self).heartbeat(request)
    }

    fn document_switched(
        &self,
        request: DocumentSwitchedRequest,
    ) -> Result<DocumentSwitchedResponse, String> {
        (**self).document_switched(request)
    }

    fn document_updated(
        &self,
        request: DocumentUpdatedRequest,
    ) -> Result<DocumentUpdatedResponse, String> {
        (**self).document_updated(request)
    }

    fn design_token_update(
        &self,
        request: DesignTokenUpdateRequest,
    ) -> Result<DesignTokenUpdateResponse, String> {
        (**self).design_token_update(request)
    }

    fn locale_update(&self, request: LocaleUpdateRequest) -> Result<LocaleUpdateResponse, String> {
        (**self).locale_update(request)
    }

    fn change_variant(
        &self,
        request: ChangeVariantRequest,
    ) -> Result<ChangeVariantResponse, String> {
        (**self).change_variant(request)
    }

    fn change_container_configuration(
        &self,
        request: ChangeContainerConfigurationRequest,
    ) -> Result<ChangeContainerConfigurationResponse, String> {
        (**self).change_container_configuration(request)
    }
}

impl DebugCallback for Arc<dyn DataCallback + Send + Sync> {
    fn move_buggy(&self, request: debug::MoveBuggyRequest) -> Result<debug::DebugResponse, String> {
        (**self).move_buggy(request)
    }

    fn set_debug_outlines(
        &self,
        request: debug::SetDebugOutlinesRequest,
    ) -> Result<debug::DebugResponse, String> {
        (**self).set_debug_outlines(request)
    }
}
