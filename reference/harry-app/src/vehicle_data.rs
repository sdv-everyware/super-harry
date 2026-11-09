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

#![allow(dead_code)]

#[cfg(all(
    not(feature = "developer-mode"),
    not(all(target_os = "android", feature = "harry-sdv"))
))]
use {
    har_platform_api::error::Error, har_platform_api::vehicle_data::PlatformVehicleData,
    har_platform_api::vehicle_data::VehicleDataType,
    harry_app_platform_specific::har_platform::vehicle_data::VehicleData, std::sync::mpsc::Sender,
};

// Bring in a basic framework Vehicle Data Listener implementation.
// Applications can define their own if they like.
#[cfg(all(
    not(feature = "developer-mode"),
    not(all(target_os = "android", feature = "harry-sdv"))
))]
use harry::vehicle_data::VehicleDataListenerImpl;

/// Provide asynchronous vehicle data updates to clients via a channel.
/// The platform implementation lifetime currently tracks with the lifetime
/// of this struct.
///
#[cfg(all(
    not(feature = "developer-mode"),
    not(all(target_os = "android", feature = "harry-sdv"))
))]
pub struct VehicleDataSource {
    platform_vehicle_data: VehicleData,
}

/// Provides a stream of vehicle data updates from the specified Sender.
/// * `tx`: receives vehicle data updates.
/// * `data_to_action_fn`: Converts data points into actions.
#[cfg(all(
    not(feature = "developer-mode"),
    not(all(target_os = "android", feature = "harry-sdv"))
))]
impl VehicleDataSource {
    pub fn new() -> Result<VehicleDataSource, Error> {
        Ok(VehicleDataSource { platform_vehicle_data: VehicleData::new()? })
    }

    pub fn start<
        ActionsType: Send + 'static,
        IntoActionsType: 'static + Into<ActionsType>,
        DataToActionFn: 'static + Fn(VehicleDataType) -> IntoActionsType + Send,
    >(
        &mut self,
        tx: Sender<ActionsType>,
        data_to_action_fn: DataToActionFn,
    ) -> Result<(), Error> {
        let listener = VehicleDataListenerImpl::new(tx, data_to_action_fn)?;
        self.platform_vehicle_data.set_vehicle_data_listener(listener)?;

        Ok(())
    }
}
