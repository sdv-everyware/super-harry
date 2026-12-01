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

//! Test log utility for Harry.

use har_platform_api::vehicle_data::VehicleDataType;
use harry_control_api::vehicle_data::{
    CurrentGearTopic, Gear, PublishVehicleDataRequest, Telltale, VehicleSpeedTopic,
};
use harry_test_log::TestHarnessLogger;
use std::fmt::{Debug, Display};

/// Logs events using a stable format that can be used during testing.
#[derive(Copy, Clone, Debug, Default)]
pub struct TestLog {
    logger: TestHarnessLogger,
}

impl TestLog {
    /// Creates a new TestLog instance and configures whether test event logging is active.
    pub fn new(enabled: bool) -> Self {
        Self { logger: TestHarnessLogger::new(enabled) }
    }

    /// Returns whether test event logging is currently active.
    pub fn is_enabled(&self) -> bool {
        self.logger.is_enabled()
    }

    /// Call when the application state was changed due to an action.
    pub fn info(&self, state_name: &str, value: &impl Debug, message: &(impl Display + ?Sized)) {
        self.logger.info(state_name, value, message);
    }

    /// Prints a log after processing a vehicle data fragment.
    pub fn on_vehicle_data_processed(&self, data: &VehicleDataType) {
        self.info(data.get_name(), &data.get_value(), "processed");
    }

    /// Prints a log after receiving an error from processing a vehicle data fragment.
    pub fn on_vehicle_data_processing_error(&self, data: &VehicleDataType, message: &impl Display) {
        self.info(data.get_name(), &data.get_value(), message);
    }

    /// Logs the result of processing a vehicle data event.
    pub fn on_vehicle_data_process_result<U: Display + Sized>(
        &self,
        data: &VehicleDataType,
        result: Result<(), U>,
    ) {
        match result {
            Ok(_) => self.on_vehicle_data_processed(data),
            Err(err) => self.on_vehicle_data_processing_error(data, &err),
        }
    }

    /// Logs the processing of a `PublishVehicleDataRequest`.
    pub fn vehicle_data_processed(&self, data: &PublishVehicleDataRequest) {
        match data {
            PublishVehicleDataRequest::VehicleSpeed(vehicle_speed) => match vehicle_speed.topic {
                VehicleSpeedTopic::VehicleSpeed => {
                    self.info("vehicle_speed", &vehicle_speed.speed.precise_speed, "processed");
                }
                VehicleSpeedTopic::MaxSpeed => {
                    self.info("max_speed", &(vehicle_speed.speed.speed as i32), "processed");
                }
                VehicleSpeedTopic::Speedlimit => {
                    self.info("speed_limit", &(vehicle_speed.speed.speed as i32), "processed");
                }
            },
            PublishVehicleDataRequest::TelltaleStatus(telltale_status) => {
                let value = telltale_status.status.alert;
                match telltale_status.topic {
                    Telltale::OilPressure => self.info("oil_pressure", &value, "processed"),
                    Telltale::EngineTemp => {}  // Not used
                    Telltale::CheckEngine => {} // Not used
                    Telltale::ChargingFailure => self.info("charging_failure", &value, "processed"),
                    Telltale::SeatbeltDriver => self.info("seatbelt_driver", &value, "processed"),
                    Telltale::SeatbeltPassenger => {
                        self.info("seatbelt_passenger", &value, "processed")
                    }
                    Telltale::LowTirePressure => {
                        self.info("low_tire_pressure", &value, "processed")
                    }
                    Telltale::Airbag => self.info("airbag", &value, "processed"),
                    Telltale::Abs => self.info("abs", &value, "processed"),
                    Telltale::Brake => self.info("brake", &value, "processed"),
                    Telltale::Traction => self.info("traction", &value, "processed"),
                    Telltale::FogLights => self.info("fog_lights", &value, "processed"),
                    Telltale::ParkLights => self.info("park_lights", &value, "processed"),
                    Telltale::Hibeam => self.info("hibeam", &value, "processed"),
                    Telltale::Lowbeam => self.info("lowbeam", &value, "processed"),
                    Telltale::TurnSignalLeft => self.info("turn_signal_left", &value, "processed"),
                    Telltale::TurnSignalRight => {
                        self.info("turn_signal_right", &value, "processed")
                    }
                    Telltale::Adas => self.info("adas", &value, "processed"),
                    Telltale::MaxSpeedDisplayed => {
                        self.info("max_speed_displayed", &value, "processed")
                    }
                    Telltale::SpeedLimitDisplayed => {
                        self.info("speed_limit_displayed", &value, "processed")
                    }
                    Telltale::EmergencyLight => {
                        self.info("turn_signal_left", &value, "processed");
                        self.info("turn_signal_right", &value, "processed");
                    }
                    Telltale::OpenDoors => self.info("open_doors", &value, "processed"),
                    Telltale::OpenTrunk => self.info("open_trunk", &value, "processed"),
                }
            }
            PublishVehicleDataRequest::CurrentGear(current_gear) => match current_gear.topic {
                CurrentGearTopic::Gear => {
                    let gear_str = match current_gear.gear.gear {
                        Gear::P => "P",
                        Gear::R => "R",
                        Gear::N => "N",
                        Gear::D => "D",
                    };
                    self.info("vehicle_gear", &gear_str, "processed");
                }
            },
            PublishVehicleDataRequest::TirePressure(tire_pressure) => {
                log::warn!("TirePressure update not handled: {tire_pressure:?}")
            }
            PublishVehicleDataRequest::EngineRpm(engine_rpm) => {
                self.info("engine_rpm", &engine_rpm.rpm.rpm, "processed");
            }
            PublishVehicleDataRequest::RangeRemaining(range_remaining) => {
                self.info("range-remaining", &range_remaining.status.remaining_range, "processed");
            }
            PublishVehicleDataRequest::AdasObjects(_)
            | PublishVehicleDataRequest::AdasSplines(_)
            | PublishVehicleDataRequest::AdasLaneSurfaces(_)
            | PublishVehicleDataRequest::AdasSystemState(_)
            | PublishVehicleDataRequest::AdasParkingSensors(_) => {
                // Silently ignored to prevent logcat spam at 60fps.
            }
        }
    }

    /// Emits a debug log if test event logging is active.
    pub fn debug(&self, msg: &str) {
        self.logger.debug(msg);
    }
}
