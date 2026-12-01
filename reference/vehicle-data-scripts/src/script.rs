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

use crate::carviz_objects::{CAR, ROAD_MARKING, TRUCK};
use crate::models::{
    CruiseSystemState, EmergencyAutonomousVehicleOverrideState, LightStatus, VehicleState,
};
use crate::models::{ShiftState, SpeedLimit};
use crate::vs_demo;
use har_platform_api::vehicle_data::{vehicle_data_new, VehicleDataType};
use harry_control_api::vehicle_data::{
    CurrentGear, CurrentGearTopic, EngineRpm, EngineRpmTopic, Gear, PublishCurrentGear,
    PublishEngineRpm, PublishTelltaleStatus, PublishVehicleDataRequest, PublishVehicleSpeed,
    TellTaleStatus, Telltale, VehicleSpeed, VehicleSpeedTopic,
};

/// For additional scripts, add new enum members.
pub enum ScriptID {
    /// A simple demo script that drives around a virtual environment.
    VsDemo,
    // TODO: Alternate data sources
    // Blink,
    // Fuzz,
}

fn shift_state_to_str(shift_state: &ShiftState) -> String {
    match shift_state {
        ShiftState::P => "P".into(),
        ShiftState::R => "R".into(),
        ShiftState::N => "N".into(),
        ShiftState::D => "D".into(),
        ShiftState::Other => "P".into(),
    }
}

/// Converts a VehicleState struct into a vector of VehicleDataType structs.
pub fn vehicle_state_to_vehicle_data(vehicle_state: &VehicleState) -> Vec<VehicleDataType> {
    let mut data_points = Vec::new();

    data_points.push(vehicle_data_new("vehicle_speed", vehicle_state.vehicle_speed.as_mph()));
    data_points
        .push(vehicle_data_new("vehicle_gear", shift_state_to_str(&vehicle_state.shift_state)));
    data_points.push(vehicle_data_new("engine_rpm", vehicle_state.engine_rpm));
    data_points.push(vehicle_data_new(
        "seatbelt_driver",
        !vehicle_state.seatbelt_state.driver_seatbelt_fastened,
    ));
    data_points.push(vehicle_data_new(
        "seatbelt_passenger",
        !vehicle_state.seatbelt_state.passenger_seatbelt_fastened,
    ));
    data_points.push(vehicle_data_new(
        "low_tire_pressure",
        vehicle_state.telltales.contains(&crate::models::Telltale::LowTirePressure),
    ));
    data_points.push(vehicle_data_new(
        "airbag",
        vehicle_state.telltales.contains(&crate::models::Telltale::Airbag),
    ));
    data_points.push(vehicle_data_new(
        "abs",
        vehicle_state.telltales.contains(&crate::models::Telltale::AntiLockBrakeFailure),
    ));
    data_points.push(vehicle_data_new(
        "brake",
        vehicle_state.telltales.contains(&crate::models::Telltale::BrakeFailure),
    ));
    data_points.push(vehicle_data_new(
        "traction",
        vehicle_state.telltales.contains(&crate::models::Telltale::StabilityControl),
    ));
    data_points.push(vehicle_data_new(
        "fog_lights",
        vehicle_state.telltales.contains(&crate::models::Telltale::FrontFogLight)
            || vehicle_state.telltales.contains(&crate::models::Telltale::RearFogLight),
    ));
    data_points.push(vehicle_data_new(
        "park_lights",
        vehicle_state.telltales.contains(&crate::models::Telltale::ParkingBrake),
    ));
    data_points.push(vehicle_data_new(
        "hibeam",
        vehicle_state.telltales.contains(&crate::models::Telltale::HighBeam),
    ));
    data_points.push(vehicle_data_new(
        "lowbeam",
        vehicle_state.telltales.contains(&crate::models::Telltale::LowBeam),
    ));
    data_points.push(vehicle_data_new(
        "turn_signal_left",
        vehicle_state.light_state.turn_left == LightStatus::On,
    ));
    data_points.push(vehicle_data_new(
        "turn_signal_right",
        vehicle_state.light_state.turn_right == LightStatus::On,
    ));
    // Always show adas messages, but these aren't currently drawn by harry.
    data_points.push(vehicle_data_new("adas", true));
    data_points.push(vehicle_data_new(
        "max_speed_displayed",
        vehicle_state.cruise_state.system_state == CruiseSystemState::Engaged,
    ));

    if let Some(max_speed) = &vehicle_state.cruise_state.set_speed {
        data_points.push(vehicle_data_new("max_speed", max_speed.as_mph() as i32));
    }

    data_points.push(vehicle_data_new(
        "speed_limit_displayed",
        vehicle_state.speed_limit != SpeedLimit::Unknown,
    ));

    if let SpeedLimit::US(speed) = &vehicle_state.speed_limit {
        data_points.push(vehicle_data_new("speed_limit", speed.as_mph() as i32));
    }
    data_points.push(vehicle_data_new("range-remaining", vehicle_state.range.as_miles()));

    data_points
}

/// Converts a VehicleState struct into a vector of PublishVehicleDataRequest structs.
pub fn vehicle_state_to_publish_requests(
    vehicle_state: &VehicleState,
) -> Vec<PublishVehicleDataRequest> {
    let mut data_points = Vec::new();

    data_points.push(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
        topic: VehicleSpeedTopic::VehicleSpeed,
        speed: VehicleSpeed {
            precise_speed: vehicle_state.vehicle_speed.as_mph(),
            speed: vehicle_state.vehicle_speed.as_mph() as u32,
        },
    }));

    let gear = match vehicle_state.shift_state {
        ShiftState::P => Gear::P,
        ShiftState::R => Gear::R,
        ShiftState::N => Gear::N,
        ShiftState::D => Gear::D,
        _ => Gear::P,
    };
    data_points.push(PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
        topic: CurrentGearTopic::Gear,
        gear: CurrentGear { gear },
    }));

    let mut add_telltale =
        |dp: &mut Vec<PublishVehicleDataRequest>, topic: Telltale, alert: bool| {
            dp.push(PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                topic,
                status: TellTaleStatus { alert },
            }));
        };

    add_telltale(
        &mut data_points,
        Telltale::SeatbeltDriver,
        !vehicle_state.seatbelt_state.driver_seatbelt_fastened,
    );
    add_telltale(
        &mut data_points,
        Telltale::SeatbeltPassenger,
        !vehicle_state.seatbelt_state.passenger_seatbelt_fastened,
    );
    add_telltale(
        &mut data_points,
        Telltale::LowTirePressure,
        vehicle_state.telltales.contains(&crate::models::Telltale::LowTirePressure),
    );
    add_telltale(
        &mut data_points,
        Telltale::Airbag,
        vehicle_state.telltales.contains(&crate::models::Telltale::Airbag),
    );
    add_telltale(
        &mut data_points,
        Telltale::Abs,
        vehicle_state.telltales.contains(&crate::models::Telltale::AntiLockBrakeFailure),
    );
    add_telltale(
        &mut data_points,
        Telltale::Brake,
        vehicle_state.telltales.contains(&crate::models::Telltale::BrakeFailure),
    );
    add_telltale(
        &mut data_points,
        Telltale::Traction,
        vehicle_state.telltales.contains(&crate::models::Telltale::StabilityControl),
    );
    add_telltale(
        &mut data_points,
        Telltale::FogLights,
        vehicle_state.telltales.contains(&crate::models::Telltale::FrontFogLight)
            || vehicle_state.telltales.contains(&crate::models::Telltale::RearFogLight),
    );
    add_telltale(
        &mut data_points,
        Telltale::ParkLights,
        vehicle_state.telltales.contains(&crate::models::Telltale::ParkingBrake),
    );
    add_telltale(
        &mut data_points,
        Telltale::Hibeam,
        vehicle_state.telltales.contains(&crate::models::Telltale::HighBeam),
    );
    add_telltale(
        &mut data_points,
        Telltale::Lowbeam,
        vehicle_state.telltales.contains(&crate::models::Telltale::LowBeam),
    );
    add_telltale(
        &mut data_points,
        Telltale::TurnSignalLeft,
        vehicle_state.light_state.turn_left == LightStatus::On,
    );
    add_telltale(
        &mut data_points,
        Telltale::TurnSignalRight,
        vehicle_state.light_state.turn_right == LightStatus::On,
    );
    add_telltale(&mut data_points, Telltale::Adas, true);
    add_telltale(
        &mut data_points,
        Telltale::MaxSpeedDisplayed,
        vehicle_state.cruise_state.system_state == CruiseSystemState::Engaged,
    );

    if let Some(max_speed) = &vehicle_state.cruise_state.set_speed {
        data_points.push(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
            topic: VehicleSpeedTopic::MaxSpeed,
            speed: VehicleSpeed {
                precise_speed: max_speed.as_mph(),
                speed: max_speed.as_mph() as u32,
            },
        }));
    }

    add_telltale(
        &mut data_points,
        Telltale::SpeedLimitDisplayed,
        vehicle_state.speed_limit != SpeedLimit::Unknown,
    );

    if let SpeedLimit::US(speed) = &vehicle_state.speed_limit {
        data_points.push(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
            topic: VehicleSpeedTopic::Speedlimit,
            speed: VehicleSpeed { precise_speed: speed.as_mph(), speed: speed.as_mph() as u32 },
        }));
    }

    data_points.push(PublishVehicleDataRequest::AdasParkingSensors(
        harry_control_api::vehicle_data::PublishAdasParkingSensors {
            front_sensors: vehicle_state.parking_assistant_state.front_sensors.clone(),
            rear_sensors: vehicle_state.parking_assistant_state.rear_sensors.clone(),
        },
    ));

    data_points.push(PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
        topic: EngineRpmTopic::EngineRpm,
        rpm: EngineRpm { rpm: vehicle_state.engine_rpm },
    }));

    data_points
}

/// A simple API to play canned vehicle data sequences
pub fn get_vehicle_state(script_id: &ScriptID, uptime: f32, running: bool) -> VehicleState {
    match script_id {
        ScriptID::VsDemo => {
            vs_demo::get_vehicle_state(uptime, running, &CAR, &TRUCK, &ROAD_MARKING)
        }
    }
}
