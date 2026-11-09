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

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use har_platform_api::error::Error;
use har_platform_api::vehicle_data::vehicle_data_new;
use har_platform_api::vehicle_data::PlatformVehicleData;
use har_platform_api::vehicle_data::VehicleDataListener;
use vehicle_data_scripts::models::ShiftState;
use vehicle_data_scripts::script::{get_vehicle_state, vehicle_state_to_vehicle_data, ScriptID};

const DATA_UPDATE_INTERVAL: Duration = Duration::from_millis(100);

// Constants for RPM calculation
const TIRE_WIDTH_MM: f32 = 205.0;
const TIRE_ASPECT_RATIO: f32 = 0.55; // 55%
const TIRE_RIM_DIAMETER_INCHES: f32 = 16.0;
const INCH_TO_MM: f32 = 25.4;

const FINAL_DRIVE_RATIO: f32 = 3.5;
const IDLE_RPM: f32 = 800.0;

const GEAR_RATIO_REVERSE: f32 = 3.2;
const GEAR_RATIO_DRIVE_1: f32 = 4.0; // For speeds 0+ to 10 m/s
const GEAR_RATIO_DRIVE_2: f32 = 2.5; // For speeds 10 to 20 m/s
const GEAR_RATIO_DRIVE_3: f32 = 1.5; // For speeds 20+ m/s

const SPEED_THRESHOLD_D1_TO_D2_MPS: f32 = 10.0; // approx. 36 km/h or 22 mph
const SPEED_THRESHOLD_D2_TO_D3_MPS: f32 = 20.0; // approx. 72 km/h or 45 mph
const MIN_SPEED_FOR_GEAR_ENGAGEMENT_MPS: f32 = 0.1; // Threshold to switch from idle

// Calculated tire diameter in mm: (width * aspect_ratio * 2) + (rim_diameter_inches * mm_in_inch)
const TIRE_DIAMETER_MM: f32 =
    (TIRE_WIDTH_MM * TIRE_ASPECT_RATIO * 2.0) + (TIRE_RIM_DIAMETER_INCHES * INCH_TO_MM);
// Calculated tire circumference in meters: (diameter_mm / 1000) * PI
const TIRE_CIRCUMFERENCE_M: f32 = (TIRE_DIAMETER_MM / 1000.0) * std::f32::consts::PI;

/// A vehicle data subsystem implementation for linux.
pub struct VehicleData {
    listener: Option<Arc<Mutex<dyn VehicleDataListener>>>,
}

impl VehicleData {
    /// Instantiate a new vehicle data subsystem.
    ///
    /// # Returns `an Ok(VehicleData)` instance on success and a `har_platform_api::error::Error` on Error.
    ///
    pub fn new() -> Result<VehicleData, Error> {
        Ok(VehicleData { listener: None })
    }

    fn calculate_rpm(gear: ShiftState, speed: f32) -> f32 {
        let vehicle_speed_mps = speed.abs();
        match gear {
            ShiftState::P | ShiftState::Other | ShiftState::N => IDLE_RPM,
            ShiftState::R => {
                if vehicle_speed_mps < MIN_SPEED_FOR_GEAR_ENGAGEMENT_MPS {
                    IDLE_RPM
                } else {
                    (vehicle_speed_mps * GEAR_RATIO_REVERSE * FINAL_DRIVE_RATIO * 60.0)
                        / TIRE_CIRCUMFERENCE_M
                }
            }
            ShiftState::D => {
                if vehicle_speed_mps < MIN_SPEED_FOR_GEAR_ENGAGEMENT_MPS {
                    IDLE_RPM
                } else {
                    let current_gear_ratio = if vehicle_speed_mps < SPEED_THRESHOLD_D1_TO_D2_MPS {
                        GEAR_RATIO_DRIVE_1
                    } else if vehicle_speed_mps < SPEED_THRESHOLD_D2_TO_D3_MPS {
                        GEAR_RATIO_DRIVE_2
                    } else {
                        GEAR_RATIO_DRIVE_3
                    };
                    (vehicle_speed_mps * current_gear_ratio * FINAL_DRIVE_RATIO * 60.0)
                        / TIRE_CIRCUMFERENCE_M
                }
            }
        }
    }
}

/// Vehicle Data Platform Interface Implementation.
///
impl PlatformVehicleData for VehicleData {
    /// Provide a listener implementation to the platform which will have its `on_update` method invoked with vehicle bus data as it changes.
    ///
    /// Note: This linux implementation currently only provides emulated vehicle data.
    ///
    /// Clients must implement their own `VehicleDataListener` implementation. One example implementation is provided in the `harry` framework code.
    ///
    /// # Arguments
    ///
    /// * `data` - An `VehicleDataListener` instance which this platform will take ownership of. Platform code will call the listener's `on_update` method when new vehicle data is available.
    ///
    /// # Returns `Ok(())` on success and a `har_platform_api::error::Error` on Error.
    ///
    fn set_vehicle_data_listener(
        &mut self,
        listener: impl VehicleDataListener + Send + 'static,
    ) -> Result<(), Error> {
        let listener = Arc::new(Mutex::new(listener));
        self.listener = Some(listener.clone());

        // Just start an emulation feeding updates to the client.
        let mut uptime = Duration::from_secs(0);
        let _vehicle_data_handle = thread::spawn(move || -> Result<(), Error> {
            thread::sleep(DATA_UPDATE_INTERVAL);
            uptime += DATA_UPDATE_INTERVAL;
            listener.lock().unwrap().on_update(vehicle_data_new("vehicle_speed", 0i32))?;

            loop {
                thread::sleep(DATA_UPDATE_INTERVAL);
                uptime += DATA_UPDATE_INTERVAL;

                let vehicle_state =
                    get_vehicle_state(&ScriptID::VsDemo, uptime.as_secs_f32(), true);
                let gear = vehicle_state.shift_state;
                let speed = vehicle_state.vehicle_speed.as_mph();
                let rpm = Self::calculate_rpm(gear, speed);
                let mut vehicle_data = vehicle_state_to_vehicle_data(&vehicle_state);
                vehicle_data.push(vehicle_data_new("engine_rpm", rpm as u32));
                let mut _listener = listener.lock().unwrap();
                for data in vehicle_data {
                    _listener.on_update(data)?;
                }
            }
        });

        Ok(())
    }
}
