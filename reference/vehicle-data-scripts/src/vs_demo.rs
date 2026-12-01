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

use std::f32::consts::PI;

//use crate::{car_ui::CarVizObjectType, hooks::use_animation_timer, ComponentInstance, ToolkitView};
use crate::adas_models::CarVizObjectType;
use crate::adas_models::{
    CarVizObject, CarVizObjectTrackingState, LaneBoundary, LaneSurface, LineType,
};
use crate::models::{
    ClockType, CruiseSystemState, Distance, DoorStatus, DriveUnitPowerState,
    EmergencyAutonomousVehicleOverrideState, LateralControlSystemState, LightStatus, RangeUnits,
    ShiftState, Speed, SpeedLimit, Telltale, VehicleState,
};
// use vsw_core::Color;
use crate::models::Color;

const DASH_LEN: u32 = 4;

fn eval_cubic_poly(c0: f32, c1: f32, c2: f32, c3: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(100);
    for i in 0..100 {
        let x = (i as f32) / 3.0;
        let y = c0 + c1 * x + c2 * x * x + c3 * x * x * x;
        out.push((y, x));
    }
    out
}
fn sample_cubic_poly(c0: f32, c1: f32, c2: f32, c3: f32, x: f32) -> f32 {
    c0 + c1 * x + c2 * x * x + c3 * x * x * x
}
fn sample_cubic_poly_angle(_c0: f32, c1: f32, c2: f32, c3: f32, x: f32) -> f32 {
    let gradient = c1 + 2.0 * c2 * x + 3.0 * c3 * x * x;
    gradient.atan()
}
fn lane_change_cubic_poly(c0: f32, c1: f32, c2: f32, c3: f32, d: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(100);
    for i in 0..100 {
        let x = (i as f32) / 3.0;
        let y0 = c0 + c1 * x + c2 * x * x + c3 * x * x * x;
        let s_curve_progress = if i < 25 {
            0.0
        } else if i > 75 {
            1.0
        } else {
            (i as f32 - 25.0) / 50.0
        };
        let amount = (s_curve_progress * std::f32::consts::PI / 2.0).sin();
        out.push((y0 + amount * amount * amount * d, x));
    }
    out
}
fn rad2deg(x: f32) -> f32 {
    x * 180.0 / std::f32::consts::PI
}
fn set_speed(speed: Speed, time_elapsed: f32, vehicle_state: &mut VehicleState) {
    vehicle_state.vehicle_speed = speed;
    let velocity = speed.as_meters_per_sec();
    let line_offset = if velocity > 0.0 {
        (velocity.min(20.0) * time_elapsed) % (DASH_LEN as f32 * 2.0)
    } else {
        0.0
    };
    vehicle_state.road_scene.road_lanes.line_offset = line_offset;
}

const OPEN_DOOR_DUR: f32 = 2.0;
const DRIVE_RAIL_ON: f32 = OPEN_DOOR_DUR + 3.0;
const BULB_CHECK_DUR: f32 = 5.0;
const START_REVERSING: f32 = 10.0;
const REVERSING_DUR: f32 = 5.0;
const PASSENGER_FASTENED: f32 = 12.0;
const START_DRIVING: f32 = START_REVERSING + REVERSING_DUR;
const SPEED_LIMIT_KNOWN: f32 = START_DRIVING + 1.0;
const LANES_VISIBLE: f32 = START_DRIVING + 2.0;
const FCW_START: f32 = LANES_VISIBLE + 3.0;
const FCW_DUR: f32 = 5.0;
const LDW_START: f32 = FCW_START + FCW_DUR + 1.0;
const LDW_DUR: f32 = 4.0;
const ACC_START: f32 = LDW_START + 3.0;
const LC_START: f32 = ACC_START + 2.0;
const CUT_IN_START: f32 = LC_START + 4.0;
const CUT_IN_DUR: f32 = 8.0;
const REDUCED_RANGE_START: f32 = LC_START + 8.0;
const REDUCED_RANGE_DUR: f32 = 16.0;
const LANE_CHANGE_START: f32 = REDUCED_RANGE_START + REDUCED_RANGE_DUR + 4.0;
const LANE_CHANGE_EXPAND_DUR: f32 = 1.5; // expand the lane highlight to the adjacent lane
const LANE_CHANGE_WAIT: f32 = 6.0; // wait for the truck to move on.
const LANE_CHANGE_DUR: f32 = 12.0;

/// Calculate simulated engine RPM based on speed and gear
fn compute_simulated_rpm(speed: f32, gear: ShiftState) -> u32 {
    match gear {
        ShiftState::P | ShiftState::N => {
            // When parked, idle at 800 RPM
            800
        }
        ShiftState::R => {
            // Reversing: linear ramp from 800 to 2200 RPM
            (800.0 + speed * 400.0) as u32
        }
        ShiftState::D => {
            // Driving: simulate gear shifts based on speed!
            let speed_mph = speed;
            if speed_mph < 15.0 {
                // 1st Gear: 800 -> 3050 RPM
                (800.0 + speed_mph * 150.0) as u32
            } else if speed_mph < 30.0 {
                // 2nd Gear: 1000 -> 2800 RPM
                (1000.0 + (speed_mph - 15.0) * 120.0) as u32
            } else if speed_mph < 45.0 {
                // 3rd Gear: 1200 -> 2550 RPM
                (1200.0 + (speed_mph - 30.0) * 90.0) as u32
            } else {
                // 4th Gear: 1500 -> 3250 RPM
                (1500.0 + (speed_mph - 45.0) * 50.0) as u32
            }
        }
        _ => 800,
    }
}

/// Run through a demo routine that performs a sample drive by manipulating VehicleData.
pub fn get_vehicle_state(
    uptime: f32,
    run: bool,
    car: &CarVizObjectType,
    truck: &CarVizObjectType,
    hov_marking: &CarVizObjectType,
    // instance: &mut ComponentInstance<ToolkitView>,
) -> VehicleState {
    //let time = use_animation_timer(run, instance).as_secs_f32() % 80.0;
    let time = uptime % 80.0;

    let mut vehicle_state = VehicleState::default();
    //vehicle_state.drive_unit_power_state = DriveUnitPowerState::Off;
    vehicle_state.shift_state = ShiftState::P;
    vehicle_state.state_of_charge = 75.0;
    vehicle_state.range = Distance::Kilometers(315.0 - (time * 0.1));
    vehicle_state.vehicle_speed = Speed::Mph(0.0);
    vehicle_state.road_scene.road_lanes.line_offset = 0.0;
    vehicle_state.display_settings.range_units = RangeUnits::Distance;
    vehicle_state.display_settings.clock_type = ClockType::Clock12;
    vehicle_state.seatbelt_state.driver_seatbelt_fastened = true;
    vehicle_state.seatbelt_state.passenger_seatbelt_fastened = true;

    if time < OPEN_DOOR_DUR {
        vehicle_state.body_state.door_state_passenger = DoorStatus::Open;
        vehicle_state.body_state.door_state_driver = DoorStatus::Open;
        vehicle_state.body_state.door_state_rear_trunk = DoorStatus::Open;
    }
    if time > DRIVE_RAIL_ON {
        vehicle_state.drive_unit_power_state = DriveUnitPowerState::On;
        vehicle_state.seatbelt_state.driver_seatbelt_fastened = false;
        vehicle_state.seatbelt_state.passenger_seatbelt_fastened = false;
        if time < DRIVE_RAIL_ON + BULB_CHECK_DUR {
            // Bulb check
            vehicle_state.telltales.insert(Telltale::SeatBelt);
            vehicle_state.telltales.insert(Telltale::LowTirePressure);
            vehicle_state.telltales.insert(Telltale::Airbag);
            vehicle_state.telltales.insert(Telltale::AntiLockBrakeFailure);
            vehicle_state.telltales.insert(Telltale::BrakeFailure);
            vehicle_state.telltales.insert(Telltale::StabilityControl);
        }
    }
    if time > START_REVERSING {
        vehicle_state.shift_state = ShiftState::R;
        vehicle_state.seatbelt_state.driver_seatbelt_fastened = true;
        vehicle_state.vehicle_speed = Speed::Mph((time - START_REVERSING - 1.0).min(3.0).max(0.0)); // don't reverse faster than 3mph
        vehicle_state.power_level = 8.0 + ((time - 10.0) * 3.0).sin() * 0.4; // some base consumption plus powertrain.

        if time < START_REVERSING + REVERSING_DUR {
            let d = (time - START_REVERSING) / REVERSING_DUR;
            // Do a high frequency wobble
            let wobble_a = (d * 40.0).sin() * 0.025 + (d * 50.0).cos() * 0.005;
            let wobble_b = (d * 60.0 + 1.25).sin() * 0.025 + (d * 35.0 - 0.25).cos() * 0.005;

            let rear_obstruction = if d < 0.5 { 0.5 } else { 1.2 };
            let rear_obstruction_2 = if d < 0.5 { 5.0 } else { 1.2 };
            let near_offset = if d < 0.5 { 0.25 } else { 0.25 + (d - 0.5) * 2.0 };
            let wall_in_front = 0.5 + d * 2.0 + wobble_a / 2.5 + wobble_b / 3.0;

            // Do some sonics stuff while reversing
            vehicle_state.parking_assistant_state.front_sensors = vec![
                1.0 + wobble_a + d / 5.0,
                wall_in_front,
                wall_in_front,
                wall_in_front,
                wall_in_front,
                0.25 + wall_in_front / 3.0,
            ];
            vehicle_state.parking_assistant_state.rear_sensors = vec![
                near_offset + wobble_a + d / 5.0,
                rear_obstruction + wobble_b,
                rear_obstruction_2,
                5.0,
                5.0,
                near_offset + 0.1 - wobble_b + d / 5.0,
            ];
        }
    }
    if time > PASSENGER_FASTENED {
        vehicle_state.seatbelt_state.passenger_seatbelt_fastened = true;
    }
    if time > START_DRIVING {
        vehicle_state.shift_state = ShiftState::D;
        // Do a ramp up to the speed following a sine wave. So the ramp up is between
        // 0 and pi/2.
        let start_accel_time = START_DRIVING;
        let accel_duration = 12.0;
        let speed_percentage =
            (((time - start_accel_time).min(accel_duration) / accel_duration) * (PI / 2.0)).sin();
        set_speed(Speed::Mph(speed_percentage * 65.0), time, &mut vehicle_state);
        vehicle_state.power_level = 50.0
            + (((time - start_accel_time).min(accel_duration) / accel_duration) * (PI / 2.0)).cos()
                * 20.0
            + time.sin() * 5.0;
    }

    if time > SPEED_LIMIT_KNOWN {
        if (time % 20.0) < 10.0 {
            vehicle_state.speed_limit = SpeedLimit::US(Speed::Mph(65.0));
        } else {
            vehicle_state.speed_limit = SpeedLimit::US(Speed::Mph(80.0));
        }
    }

    let passing_car_amount_fn = |t| ((t - 18.0) % 11.0) / 11.0;
    let passing_car_position_fn = |amt| 5.0 + amt * 25.0;
    let mut passing_car_color = (0.6, 0.6, 0.6, 0.7);

    if time > LANES_VISIBLE {
        // Start to perceive lane lines with some very slight curvature going on.
        let mut c0 = (time * 20.0).sin() / 280.0;
        let c2 = ((time / 2.0 + 0.7).sin() + 1.0) / 1200.0;

        let inactive_lane_line_color_distant = Color::from_u8s(120, 120, 120, 80);
        let inactive_lane_line_color = Color::from_u8s(120, 120, 120, 255);
        let active_lane_line_color = Color::from_u8s(78, 126, 168, 255);

        let mut lane_line_color = inactive_lane_line_color.clone();
        let mut outer_right_lane_line_color = inactive_lane_line_color.clone();
        let mut outer_left_lane_line_color = inactive_lane_line_color_distant.clone();
        let mut lead_car_distance = 20.0 + (time * 10.0).sin() * 0.05 + (time / 3.0).sin() * 2.0;
        let mut passing_car_amount = passing_car_amount_fn(time);
        let mut passing_car_distance = passing_car_position_fn(passing_car_amount);
        let mut passing_car_x_offset = 0.0;
        let slow_car_amount = ((time - 19.0) % 17.0) / 17.0;
        let slow_car_distance = 40.0 - slow_car_amount * 35.0;

        let mut lead_car_tracking_state = CarVizObjectTrackingState::Visible;
        vehicle_state.lateral_control_state.system_state = LateralControlSystemState::Available;
        vehicle_state.road_scene.road_lanes.front_lane_view_range = 50.0;

        let mut ldw_left = false;

        // Simulate an FCW with Lateral Control disabled.
        if time > FCW_START && time < FCW_START + FCW_DUR {
            let mut fcw_amount = (time - FCW_START) / FCW_DUR;
            fcw_amount = fcw_amount * fcw_amount; // make it non-linear
                                                  // For the first 25% of the FCW time we make the car in front slam on the brakes,
                                                  // then we make it go out again.
            if fcw_amount < 0.25 {
                let close = fcw_amount / 0.25;
                lead_car_distance = lead_car_distance * (1.0 - close) + close * 8.0;
                if fcw_amount > 0.2 {
                    // This client demo is where we "know" the lead car will have a forward collision warning
                    // So specifying parameters for safety critical rendering must also come from here.
                    // Currently we're leveraging the WarnWithAlphaMask tracking state to do this, specifying a particular alpha value.
                    lead_car_tracking_state = CarVizObjectTrackingState::Warn;
                    vehicle_state.emergency_autonomous_vehicle_override_state =
                        EmergencyAutonomousVehicleOverrideState::ForwardCollisionWarningActivated;
                }
            } else {
                let close = (fcw_amount - 0.25) / 0.75;
                lead_car_distance = lead_car_distance * close + 8.0 * (1.0 - close);
                if fcw_amount < 0.4 {
                    // This client demo is where we "know" the lead car will have a forward collision warning
                    // So specifying parameters for safety critical rendering must also come from here.
                    // Currently we're leveraging the WarnWithAlphaMask tracking state to do this, specifying a particular alpha value.
                    //lead_car_tracking_state = CarVizObjectTrackingState::Warn;
                    vehicle_state.emergency_autonomous_vehicle_override_state =
                        EmergencyAutonomousVehicleOverrideState::ForwardCollisionWarningActivated;
                }
            }
        }

        // Simulate an LDW with Lateral Control disabled
        if time > LDW_START && time < LDW_START + LDW_DUR {
            let ldw_amount = (std::f32::consts::PI * (time - LDW_START) / LDW_DUR).sin();
            c0 = c0 - ldw_amount * ldw_amount;
            if ldw_amount > 0.5 {
                ldw_left = true;
            }
        }

        // XXX: We want to show radar warnings, but have not in fact implemented those.

        // Enable ACC
        if time > ACC_START {
            vehicle_state.cruise_state.set_speed = Some(Speed::Mph(65.0));
            vehicle_state.cruise_state.system_state = CruiseSystemState::Engaged;
        }

        // Enable lateral control
        if time > LC_START {
            vehicle_state.lateral_control_state.system_state = LateralControlSystemState::Engaged;
            lead_car_tracking_state = CarVizObjectTrackingState::Lead;
            lane_line_color = active_lane_line_color.clone();
            outer_right_lane_line_color = active_lane_line_color.clone();
        }

        // Passing car cuts in
        if time > CUT_IN_START && time < (CUT_IN_START + CUT_IN_DUR) {
            passing_car_x_offset =
                -(std::f32::consts::PI * (time - CUT_IN_START) / (CUT_IN_DUR * 1.0) + 0.5).sin()
                    * 1.3;
            if passing_car_x_offset < -1.0 {
                lead_car_tracking_state = CarVizObjectTrackingState::Visible;
                passing_car_color = (0.1, 0.2, 0.9, 1.0);
            }
            if passing_car_x_offset > 0.0 {
                passing_car_x_offset = 0.0;
            }
        }

        // Simulate a hillcrest with limited visibility
        if time > REDUCED_RANGE_START && time < REDUCED_RANGE_START + REDUCED_RANGE_DUR {
            let hillcrest_amount =
                (std::f32::consts::PI * (time - REDUCED_RANGE_START) / REDUCED_RANGE_DUR).sin();
            let hillcrest_amount = hillcrest_amount * hillcrest_amount * hillcrest_amount;
            vehicle_state.road_scene.road_lanes.front_lane_view_range =
                50.0 - hillcrest_amount * 35.0;
        }

        let mut auto_lane_change = false;
        let mut left_lane_boundary = eval_cubic_poly(-1.5 + c0, 0.0, c2, 0.0);
        let mut right_lane_boundary = eval_cubic_poly(1.5 + c0, 0.0, c2, 0.0);
        // Do a lane change
        if time > LANE_CHANGE_START && time < LANE_CHANGE_START + LANE_CHANGE_DUR {
            vehicle_state.light_state.turn_left = LightStatus::On;
            auto_lane_change = true;

            let waiting_car_amount = 0.2;

            if time < LANE_CHANGE_START + LANE_CHANGE_EXPAND_DUR {
                let expand_amount = (std::f32::consts::PI * (time - LANE_CHANGE_START)
                    / (LANE_CHANGE_EXPAND_DUR * 2.0))
                    .sin();
                left_lane_boundary =
                    lane_change_cubic_poly(-1.5 + c0, 0.0, c2, 0.0, 3.0 * expand_amount);
                right_lane_boundary =
                    lane_change_cubic_poly(1.5 + c0, 0.0, c2, 0.0, 3.0 * expand_amount);
                passing_car_amount = passing_car_amount_fn(LANE_CHANGE_START)
                    * (1.0 - expand_amount)
                    + waiting_car_amount * expand_amount
                    + (time - LANE_CHANGE_START).sin() * 0.05;
                passing_car_distance = passing_car_position_fn(passing_car_amount);
            } else if time < LANE_CHANGE_START + LANE_CHANGE_EXPAND_DUR + LANE_CHANGE_WAIT {
                left_lane_boundary = lane_change_cubic_poly(-1.5 + c0, 0.0, c2, 0.0, 3.0);
                right_lane_boundary = lane_change_cubic_poly(1.5 + c0, 0.0, c2, 0.0, 3.0);
                passing_car_amount = waiting_car_amount + (time - LANE_CHANGE_START).sin() * 0.05;
                passing_car_distance = passing_car_position_fn(passing_car_amount);
                passing_car_color = (0.4, 0.4, 0.4, 1.0);
            } else {
                let lane_change_movement_start =
                    LANE_CHANGE_START + LANE_CHANGE_EXPAND_DUR + LANE_CHANGE_WAIT;
                let remaining_time = LANE_CHANGE_DUR - (LANE_CHANGE_EXPAND_DUR + LANE_CHANGE_WAIT);
                let change_amount = (std::f32::consts::PI * (time - lane_change_movement_start)
                    / (remaining_time * 2.0))
                    .sin();
                // Move the truck out of the way.
                passing_car_amount = waiting_car_amount
                    + (time - LANE_CHANGE_START).sin() * 0.05
                    + change_amount * 0.3;
                passing_car_distance = passing_car_position_fn(passing_car_amount);
                // Now move c0 so we transition to the adjacent lane.
                let d = change_amount;
                let id = 1.0 - d;
                left_lane_boundary = lane_change_cubic_poly(-1.5 + c0, 0.0, c2, 0.0, 3.0 * id);
                right_lane_boundary = lane_change_cubic_poly(1.5 + c0, 0.0, c2, 0.0, 3.0 * id);
                // only move c0 after we've generated the path, because the path must start under the car.
                c0 -= 3.0 * d;
                outer_right_lane_line_color = inactive_lane_line_color_distant.clone();
                outer_left_lane_line_color = active_lane_line_color.clone();
            }
        }
        if time > LANE_CHANGE_START + LANE_CHANGE_DUR {
            c0 -= 3.0;
            passing_car_amount = 0.2 + (time - LANE_CHANGE_START).sin() * 0.05 + 0.3;
            passing_car_distance = passing_car_position_fn(passing_car_amount);
            lead_car_tracking_state = CarVizObjectTrackingState::Visible;
            outer_right_lane_line_color = inactive_lane_line_color_distant.clone();
            outer_left_lane_line_color = active_lane_line_color.clone();
            passing_car_color = (0.1, 0.2, 0.9, 0.9);
        }

        vehicle_state.road_scene.road_lanes.lines = vec![
            LaneBoundary::new(eval_cubic_poly(-1.5 + c0, 0.0, c2, 0.0), 0.2)
                .color(outer_right_lane_line_color),
            LaneBoundary::new(eval_cubic_poly(1.5 + c0, 0.0, c2, 0.0), 0.2)
                .color(if ldw_left { Color::from_u8s(255, 0, 0, 255) } else { lane_line_color })
                .line_type(if auto_lane_change {
                    LineType::Dashed(DASH_LEN)
                } else {
                    LineType::Solid
                }),
            LaneBoundary::new(eval_cubic_poly(4.5 + c0, 0.0, c2, 0.0), 0.2)
                .color(outer_left_lane_line_color),
        ];
        // Highlight the path.
        if vehicle_state.lateral_control_state.system_state == LateralControlSystemState::Engaged {
            vehicle_state.road_scene.road_lanes.lanes =
                vec![LaneSurface::new(left_lane_boundary, right_lane_boundary)
                    .color(Color::from_u8s(78, 126, 168, 60))]
        }

        let visible_range = vehicle_state.road_scene.road_lanes.front_lane_view_range;
        // This is all fairly repetitive and should be folded out into a function.
        let range_opacity = |dist: f32| {
            if dist < visible_range {
                1.0
            } else if dist > visible_range + 5.0 {
                0.0
            } else {
                1.0 - (dist - visible_range) / 5.0
            }
        };

        let lead_car_offset = sample_cubic_poly(c0, 0.0, c2, 0.0, lead_car_distance + 5.0);
        let lead_car_heading = sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, lead_car_distance + 5.0);

        vehicle_state.road_scene.objects.push(CarVizObject {
            id: 0,
            object_type: car.clone(),
            tracking_state: if range_opacity(lead_car_distance) < 1.0 {
                CarVizObjectTrackingState::Custom(0.1, 0.2, 0.9, range_opacity(lead_car_distance))
            } else {
                lead_car_tracking_state
            },
            lateral_offset: lead_car_offset,
            longitudinal_offset: lead_car_distance,
            ground_offset: 0.0,
            heading: rad2deg(lead_car_heading),
        });

        let passing_car_offset =
            sample_cubic_poly(3.0 + c0, 0.0, c2, 0.0, passing_car_distance + 5.0);
        let passing_car_heading =
            sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, passing_car_distance + 5.0);
        // If it's at the start of end of its journey then fade it out.
        let passing_car_opacity = if passing_car_amount < 0.05 {
            passing_car_amount / 0.05
        } else if passing_car_amount > 0.7 {
            (1.0 - (passing_car_amount - 0.7) / 0.05).max(0.0)
        } else {
            1.0
        };

        vehicle_state.road_scene.objects.push(CarVizObject {
            id: 0,
            object_type: truck.clone(),
            tracking_state: CarVizObjectTrackingState::Custom(
                passing_car_color.0,
                passing_car_color.1,
                passing_car_color.2,
                passing_car_color.3 * passing_car_opacity * range_opacity(passing_car_distance),
            ),
            lateral_offset: passing_car_offset + passing_car_x_offset,
            longitudinal_offset: passing_car_distance,
            ground_offset: 0.0,
            heading: rad2deg(passing_car_heading),
        });

        let slow_car_offset = sample_cubic_poly(-3.0 + c0, 0.0, c2, 0.0, slow_car_distance + 5.0);
        let slow_car_heading = sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, slow_car_distance + 5.0);
        // Fade in/out
        let slow_car_opacity = if slow_car_amount < 0.02 {
            slow_car_amount / 0.02
        } else if slow_car_amount > 0.98 {
            1.0 - (slow_car_amount - 0.98) / 0.02
        } else {
            1.0
        };
        vehicle_state.road_scene.objects.push(CarVizObject {
            id: 0,
            object_type: car.clone(),
            tracking_state: CarVizObjectTrackingState::Custom(
                0.7,
                0.7,
                0.7,
                0.6 * slow_car_opacity * range_opacity(slow_car_distance),
            ),
            lateral_offset: slow_car_offset,
            longitudinal_offset: slow_car_distance,
            ground_offset: 0.0,
            heading: rad2deg(slow_car_heading),
        });

        let carpool_marker_amount = (time % 27.0) / 27.0;
        let carpool_marker_distance = 40.0 - carpool_marker_amount * 620.0;
        let carpool_marker_offset =
            sample_cubic_poly(3.0 + c0, 0.0, c2, 0.0, carpool_marker_distance + 5.0);
        let carpool_marker_heading =
            sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, carpool_marker_distance + 5.0);
        vehicle_state.road_scene.objects.push(CarVizObject {
            id: 0,
            object_type: hov_marking.clone(),
            tracking_state: CarVizObjectTrackingState::Visible,
            lateral_offset: carpool_marker_offset,
            longitudinal_offset: carpool_marker_distance,
            ground_offset: 0.0,
            heading: rad2deg(carpool_marker_heading),
        });
    }

    vehicle_state.engine_rpm =
        compute_simulated_rpm(vehicle_state.vehicle_speed.as_mph(), vehicle_state.shift_state);

    vehicle_state
}
