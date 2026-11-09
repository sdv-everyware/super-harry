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
use crate::models::Telltale;
use crate::models::{
    CruiseSystemState, EmergencyAutonomousVehicleOverrideState, LightStatus, VehicleState,
};
use crate::models::{ShiftState, SpeedLimit};
use crate::vs_demo;
use har_platform_api::vehicle_data::{vehicle_data_new, VehicleDataType};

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
        vehicle_state.telltales.contains(&Telltale::LowTirePressure),
    ));
    data_points
        .push(vehicle_data_new("airbag", vehicle_state.telltales.contains(&Telltale::Airbag)));
    data_points.push(vehicle_data_new(
        "abs",
        vehicle_state.telltales.contains(&Telltale::AntiLockBrakeFailure),
    ));
    data_points
        .push(vehicle_data_new("brake", vehicle_state.telltales.contains(&Telltale::BrakeFailure)));
    data_points.push(vehicle_data_new(
        "traction",
        vehicle_state.telltales.contains(&Telltale::StabilityControl),
    ));
    data_points.push(vehicle_data_new(
        "fog_lights",
        vehicle_state.telltales.contains(&Telltale::FrontFogLight)
            || vehicle_state.telltales.contains(&Telltale::RearFogLight),
    ));
    data_points.push(vehicle_data_new(
        "park_lights",
        vehicle_state.telltales.contains(&Telltale::ParkingBrake),
    ));
    data_points
        .push(vehicle_data_new("hibeam", vehicle_state.telltales.contains(&Telltale::HighBeam)));
    data_points
        .push(vehicle_data_new("lowbeam", vehicle_state.telltales.contains(&Telltale::LowBeam)));
    data_points.push(vehicle_data_new(
        "turn_signal_left",
        vehicle_state.light_state.turn_left == LightStatus::On,
    ));
    data_points.push(vehicle_data_new(
        "turn_signal_right",
        vehicle_state.light_state.turn_right == LightStatus::On,
    ));
    // Always show adas messages, but these aren't currently drawn by harry.
    data_points.push(vehicle_data_new(
        "adas",
        true,
        // vehicle_state.emergency_autonomous_vehicle_override_state
        //     != EmergencyAutonomousVehicleOverrideState::Available,
    ));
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
