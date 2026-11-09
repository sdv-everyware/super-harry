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
use crate::utils::*;
use core::time::Duration;
use harry_control_api::vehicle_data::Gear;
use harry_control_api::vehicle_data::Location;
use harry_control_api::vehicle_data::Telltale;
use harry_control_api::vehicle_data::VehicleSpeedTopic;
/// Creates the demo sequence we can play.
pub fn create_demo_sequence() -> Vec<Task> {
    StepsBuilder::new()
        // Driver enters vehicle. Car in Parked mode.
        .and_then(Task::set_gear(Gear::P))
        .and_then(Task::set_engine_rpm(0))
        .and_then(Task::change_speed(
            VehicleSpeedTopic::VehicleSpeed,
            0,
            0,
            Duration::from_millis(10),
        ))
        // Set tire pressure
        .and_then(Task::set_tire_pressure(Location::RearLeft, 38i32))
        .and_then(Task::set_tire_pressure(Location::RearRight, 38i32))
        .and_then(Task::set_tire_pressure(Location::FrontLeft, 38i32))
        .and_then(Task::set_tire_pressure(Location::FrontRight, 38i32))
        // Add a delay so we can see the initial state too
        .and_then(Task::delay(Duration::from_secs(1)))
        // All telltales light up briefly, turn off.
        .and_then(Task::set_all_telltales_alert(true))
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::set_all_telltales_alert(false))
        .and_then(Task::delay(Duration::from_secs(2)))
        // Seatbelt warning is on.
        .and_then(Task::set_telltale_alert(Telltale::SeatbeltDriver, true))
        .and_then(Task::set_telltale_alert(Telltale::LowTirePressure, true))
        .and_then(Task::delay(Duration::from_secs(4)))
        .and_then(Task::set_telltale_alert(Telltale::LowTirePressure, false))
        // Start the engine, wait a little.
        .and_then(Task::change_rpm(0, 1200, Duration::from_millis(700)))
        .and_then(Task::change_rpm(1200, 800, Duration::from_millis(400)))
        .and_then(Task::delay(Duration::from_secs(2)))
        // Gear shifts to Reverse
        .and_then(Task::set_gear(Gear::R))
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            0,    // speed_from
            5,    // speed_to
            800,  // rpm_from
            1500, // rpm_to
            Duration::from_secs_f32(1.5),
        ))
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            5,    // speed_from
            0,    // speed_to
            1500, // rpm_from
            800,  // rpm_to
            Duration::from_secs_f32(1.0),
        ))
        .and_then(Task::delay(Duration::from_secs(1)))
        // Gear shifts to Drive
        .and_then(Task::set_gear(Gear::D))
        .and_then(Task::set_telltale_alert(Telltale::SeatbeltDriver, false)) // Driver fastens seatbelt
        // Accelerate from 0 to 40 mph
        // 1st Gear: 0-15 mph, RPM 800 -> 3000
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            0,
            15,
            800,
            3000,
            Duration::from_secs_f32(1.5),
        ))
        // Shift to 2nd Gear: RPM drops, speed 15-30 mph, RPM 2000 -> 3200
        .and_then(Task::set_engine_rpm(2000)) // Simulate gear shift RPM drop
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            15,
            30,
            2000,
            3200,
            Duration::from_secs_f32(2.0),
        ))
        // Shift to 3rd Gear: RPM drops, speed 30-40 mph, RPM 2200 -> 2800
        .and_then(Task::set_engine_rpm(2200)) // Simulate gear shift RPM drop
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            30,
            40,
            2200,
            2800,
            Duration::from_secs_f32(1.5),
        ))
        // Left Indicator turns on, slow down for a turn (40 to 20 mph)
        .and_then(Task::set_telltale_alert(Telltale::TurnSignalLeft, true))
        // Look in the mirror then start the turn.
        .and_then(Task::delay(Duration::from_secs(1)))
        // Decelerate: 40-30 mph, RPM 2800 -> 2000 (engine braking/light braking)
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            40,
            30,
            2800,
            2000,
            Duration::from_secs_f32(1.5),
        ))
        // Downshift to 2nd (simulated): RPM might bump or stay, speed 30-20mph, RPM 2500 -> 1800
        .and_then(Task::set_engine_rpm(2500)) // RPM bump for downshift/coasting
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            30,
            20,
            2500,
            1800,
            Duration::from_secs_f32(1.5),
        ))
        .and_then(Task::delay(Duration::from_secs_f32(0.5))) // Completing turn
        .and_then(Task::set_telltale_alert(Telltale::TurnSignalLeft, false))
        // Accelerate again from 20 to 40 mph
        // In 2nd gear: 20-30 mph, RPM 1800 -> 3200
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            20,
            30,
            1800,
            3200,
            Duration::from_secs_f32(1.5),
        ))
        // Shift to 3rd Gear: RPM drops, speed 30-40 mph, RPM 2200 -> 2800
        .and_then(Task::set_engine_rpm(2200))
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            30,
            40,
            2200,
            2800,
            Duration::from_secs_f32(1.5),
        ))
        // Right Indicator turns on, slow down for another turn (40 to 20 mph)
        .and_then(Task::set_telltale_alert(Telltale::TurnSignalRight, true))
        // Look in the mirror then start the turn.
        .and_then(Task::delay(Duration::from_secs(1)))
        // Decelerate: 40-30 mph, RPM 2800 -> 2000
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            40,
            30,
            2800,
            2000,
            Duration::from_secs_f32(1.0),
        ))
        // Downshift to 2nd (simulated): RPM might bump or stay, speed 30-20mph, RPM 2500 -> 1800
        .and_then(Task::set_engine_rpm(2500))
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            30,
            20,
            2500,
            1800,
            Duration::from_secs_f32(1.0),
        ))
        .and_then(Task::delay(Duration::from_secs_f32(0.5))) // Completing turn
        .and_then(Task::set_telltale_alert(Telltale::TurnSignalRight, false))
        // Speed up to about 40mph gradually
        // In 2nd gear: 20-30 mph, RPM 1800 -> 3200
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            20,
            30,
            1800,
            3200,
            Duration::from_secs_f32(1.5),
        ))
        // Shift to 3rd Gear: RPM drops, speed 30-40 mph, RPM 2200 -> 2800
        .and_then(Task::set_engine_rpm(2200))
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            30,
            40,
            2200,
            2800,
            Duration::from_secs_f32(1.5),
        ))
        // Keep the speed for a little
        .and_then(Task::delay(Duration::from_secs(2)))
        // Speed goes down to 0mph in about 3 seconds (coming to a stop)
        // Decelerate in 3rd: 40-25 mph, RPM 2800 -> 1800
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            40,
            25,
            2800,
            1800,
            Duration::from_secs_f32(1.0),
        ))
        // Downshift to 2nd (simulated): 25-10 mph, RPM 2200 -> 1200
        .and_then(Task::set_engine_rpm(2200))
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            25,
            10,
            2200,
            1200,
            Duration::from_secs_f32(1.0),
        ))
        // Downshift to 1st (simulated) / coasting to stop: 10-0 mph, RPM 1500 -> 800 (idle)
        .and_then(Task::set_engine_rpm(1500))
        .and_then(Task::change_speed_and_rpm(
            VehicleSpeedTopic::VehicleSpeed,
            10,
            0,
            1500,
            800,
            Duration::from_secs_f32(1.0),
        ))
        // Gear shifts to Park
        .and_then(Task::set_gear(Gear::P))
        // Start the engine, wait a little.
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::change_rpm(800, 0, Duration::from_millis(400)))
        .and_then(Task::delay(Duration::from_secs(2)))
        // Driver removes seatbelt. Seatbelt warning comes on.
        .and_then(Task::set_telltale_alert(Telltale::SeatbeltDriver, true))
        .and_then(Task::delay(Duration::from_secs(5))) // Stay in final state for a bit
        // Done
        .build()
}
