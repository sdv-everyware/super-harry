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

use har_platform_api::vehicle_data::VehicleDataType;
use harry_control_api::vehicle_data::{
    CurrentGearTopic, Gear, PublishVehicleDataRequest, Telltale, VehicleSpeedTopic,
};
use std::fmt::{Debug, Display};

const DEFAULT_TAG: &str = "CI_TEST_INFO";

/// Logs events using a stable format that can be used during testing.
#[derive(Copy, Clone, Debug)]
pub struct TestLog;

/// A basic implementation to log events we expect in tests.
impl TestLog {
    /// Call when the application state was changed due to an action.
    pub fn info(state_name: &String, value: &impl Debug, message: &(impl Display + ?Sized)) {
        log::info!("{}: {state_name:?}={value:?}; {}", DEFAULT_TAG, message);
    }

    /// Prints a log after processing a vehicle data fragment.
    pub fn on_vehicle_data_processed(data: &VehicleDataType) {
        Self::info(data.get_name(), &data.get_value(), "processed");
    }

    /// Prints a log after receiving an error from processing a vehicle data fragment.
    pub fn on_vehicle_data_processing_error(data: &VehicleDataType, message: &impl Display) {
        Self::info(data.get_name(), &data.get_value(), message);
    }

    /// Logs the result of processing a vehicle data event.
    pub fn on_vehicle_data_process_result<U: Display + Sized>(
        data: &VehicleDataType,
        result: Result<(), U>,
    ) {
        match result {
            Ok(_) => TestLog::on_vehicle_data_processed(data),
            Err(err) => TestLog::on_vehicle_data_processing_error(data, &err),
        }
    }

    /// Logs the processing of a `PublishVehicleDataRequest`.
    ///
    /// This function matches on the type of vehicle data request and logs the
    /// relevant information for testing purposes.
    pub fn vehicle_data_processed(data: &PublishVehicleDataRequest) {
        match data {
            PublishVehicleDataRequest::VehicleSpeed(vehicle_speed) => match vehicle_speed.topic {
                VehicleSpeedTopic::VehicleSpeed => {
                    TestLog::info(
                        &"vehicle_speed".to_string(),
                        &vehicle_speed.speed.precise_speed,
                        &"processed",
                    );
                }
                VehicleSpeedTopic::MaxSpeed => {
                    TestLog::info(
                        &"max_speed".to_string(),
                        &(vehicle_speed.speed.speed as i32),
                        &"processed",
                    );
                }
                VehicleSpeedTopic::Speedlimit => {
                    TestLog::info(
                        &"speed_limit".to_string(),
                        &(vehicle_speed.speed.speed as i32),
                        &"processed",
                    );
                }
            },
            PublishVehicleDataRequest::TelltaleStatus(telltale_status) => {
                let value = telltale_status.status.alert;
                match telltale_status.topic {
                    Telltale::OilPressure => {
                        TestLog::info(&"oil_pressure".to_string(), &value, &"processed")
                    }
                    Telltale::EngineTemp => {}  // Not used
                    Telltale::CheckEngine => {} // Not used
                    Telltale::ChargingFailure => {
                        TestLog::info(&"charging_failure".to_string(), &value, &"processed")
                    }
                    Telltale::SeatbeltDriver => {
                        TestLog::info(&"seatbelt_driver".to_string(), &value, &"processed")
                    }
                    Telltale::SeatbeltPassenger => {
                        TestLog::info(&"seatbelt_passenger".to_string(), &value, &"processed")
                    }
                    Telltale::LowTirePressure => {
                        TestLog::info(&"low_tire_pressure".to_string(), &value, &"processed")
                    }
                    Telltale::Airbag => TestLog::info(&"airbag".to_string(), &value, &"processed"),
                    Telltale::Abs => TestLog::info(&"abs".to_string(), &value, &"processed"),
                    Telltale::Brake => TestLog::info(&"brake".to_string(), &value, &"processed"),
                    Telltale::Traction => {
                        TestLog::info(&"traction".to_string(), &value, &"processed")
                    }
                    Telltale::FogLights => {
                        TestLog::info(&"fog_lights".to_string(), &value, &"processed")
                    }
                    Telltale::ParkLights => {
                        TestLog::info(&"park_lights".to_string(), &value, &"processed")
                    }
                    Telltale::Hibeam => TestLog::info(&"hibeam".to_string(), &value, &"processed"),
                    Telltale::Lowbeam => {
                        TestLog::info(&"lowbeam".to_string(), &value, &"processed")
                    }
                    Telltale::TurnSignalLeft => {
                        TestLog::info(&"turn_signal_left".to_string(), &value, &"processed")
                    }
                    Telltale::TurnSignalRight => {
                        TestLog::info(&"turn_signal_right".to_string(), &value, &"processed")
                    }
                    Telltale::Adas => TestLog::info(&"adas".to_string(), &value, &"processed"),
                    Telltale::MaxSpeedDisplayed => {
                        TestLog::info(&"max_speed_displayed".to_string(), &value, &"processed")
                    }
                    Telltale::SpeedLimitDisplayed => {
                        TestLog::info(&"speed_limit_displayed".to_string(), &value, &"processed")
                    }
                    Telltale::EmergencyLight => {
                        TestLog::info(&"turn_signal_left".to_string(), &value, &"processed");
                        TestLog::info(&"turn_signal_right".to_string(), &value, &"processed");
                    }
                }
            }
            PublishVehicleDataRequest::CurrentGear(current_gear) => match current_gear.topic {
                CurrentGearTopic::Gear => {
                    let gear_str = match current_gear.gear.gear {
                        Gear::P => "P",
                        Gear::R => "R",
                        Gear::N => "N",
                        Gear::D => "D",
                    }
                    .to_string();
                    TestLog::info(&"vehicle_gear".to_string(), &gear_str, &"processed");
                }
            },
            PublishVehicleDataRequest::TirePressure(tire_pressure) => {
                log::warn!("TirePressure update not handled: {tire_pressure:?}")
            }
            PublishVehicleDataRequest::EngineRpm(engine_rpm) => {
                TestLog::info(&"engine_rpm".to_string(), &engine_rpm.rpm.rpm, &"processed");
            }
        }
    }
}
