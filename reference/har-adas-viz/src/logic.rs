use oem_signals_reference::models::adas::{
    CarVizObject, CarVizObjectTrackingState, CarVizObjectType, LaneBoundary, LaneSurface, LineType,
};
use oem_signals_reference::models::core::{
    DoorStatus, DriveUnitPowerState, LateralControlSystemState, LightStatus, ShiftState,
    VehicleState,
};
use std::f32::consts::PI;

use viz_framework::math::{
    eval_cubic_poly, lane_change_cubic_poly, sample_cubic_poly, sample_cubic_poly_angle,
};
use viz_framework::Color;

const DASH_LEN: u32 = 4;
const FRONT_COLLISION_ALPHA_MARK: u8 = 254;

fn rad2deg(x: f32) -> f32 {
    x * 180.0 / std::f32::consts::PI
}

fn set_speed(speed: f32, time_elapsed: f32, vehicle_state: &mut VehicleState) {
    vehicle_state.vehicle_speed = speed;
    let line_offset =
        if speed > 0.0 { (speed.min(20.0) * time_elapsed) % (DASH_LEN as f32 * 2.0) } else { 0.0 };
    vehicle_state.road_scene.road_lanes.line_offset = line_offset;
}

/// Calculates the simulated vehicle state for the given `time`.
///
/// Returns a [VehicleState] prepolulated with a simulated scene, driving
/// commands, and lane line detections that change over `time`.
pub fn calculate_vehicle_state(
    time: f32,
    car: CarVizObjectType,
    truck: CarVizObjectType,
    hov_marking: CarVizObjectType,
) -> VehicleState {
    let time = time % 80.0;

    let mut vehicle_state = VehicleState {
        drive_unit_power_state: DriveUnitPowerState::Off,
        shift_state: ShiftState::P,
        vehicle_speed: 0.0,
        seatbelt_state: oem_signals_reference::models::core::SeatbeltState {
            driver_seatbelt_fastened: true,
            passenger_seatbelt_fastened: true,
        },
        ..Default::default()
    };
    vehicle_state.road_scene.road_lanes.line_offset = 0.0;

    if time < 2.0 {
        vehicle_state.body_state.door_state_passenger = DoorStatus::Open;
        vehicle_state.body_state.door_state_driver = DoorStatus::Open;
        vehicle_state.body_state.door_state_rear_trunk = DoorStatus::Open;
    }
    if time > 5.0 {
        vehicle_state.drive_unit_power_state = DriveUnitPowerState::On;
        vehicle_state.seatbelt_state.driver_seatbelt_fastened = false;
        vehicle_state.seatbelt_state.passenger_seatbelt_fastened = false;
    }
    if time > 10.0 {
        vehicle_state.shift_state = ShiftState::R;
        vehicle_state.seatbelt_state.driver_seatbelt_fastened = true;
        vehicle_state.vehicle_speed = (time - 11.0).clamp(0.0, 3.0) * 0.44704; // ~3mph in m/s

        if time < 20.0 {
            let d = (time - 10.0) / 10.0;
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
                near_offset + 0.1 - wobble_b + d / 5.0,
            ];
        }
    }
    if time > 12.0 {
        vehicle_state.seatbelt_state.passenger_seatbelt_fastened = true;
    }
    if time > 20.0 {
        vehicle_state.shift_state = ShiftState::D;
        // Do a ramp up to the speed following a sine wave. So the ramp up is between
        // 0 and pi/2.
        let start_accel_time = 20.0;
        let accel_duration = 12.0;
        let speed_percentage =
            (((time - start_accel_time).min(accel_duration) / accel_duration) * (PI / 2.0)).sin();
        set_speed(speed_percentage * 65.0 * 0.44704, time, &mut vehicle_state);
    }

    if time > 22.0 {
        // Start to perceive lane lines with some very slight curvature going on.
        let mut c0 = (time * 20.0).sin() / 280.0;
        let c2 = ((time / 2.0 + 0.7).sin() + 1.0) / 1200.0;

        let inactive_lane_line_color_distant = Color::from_u8s(120, 120, 120, 80);
        let inactive_lane_line_color = Color::from_u8s(120, 120, 120, 255);
        let active_lane_line_color = Color::from_u8s(78, 126, 168, 255);

        let mut lane_line_color = inactive_lane_line_color;
        let mut outer_right_lane_line_color = inactive_lane_line_color;
        let mut outer_left_lane_line_color = inactive_lane_line_color_distant;
        let mut lead_car_distance = 20.0 + (time * 10.0).sin() * 0.05 + (time / 3.0).sin() * 2.0;
        let slow_car_amount = ((time - 19.0) % 17.0) / 17.0;
        let slow_car_distance = 40.0 - slow_car_amount * 35.0;

        let mut lead_car_tracking_state = CarVizObjectTrackingState::Visible;
        vehicle_state.lateral_control_state.system_state = LateralControlSystemState::Available;
        vehicle_state.road_scene.road_lanes.front_lane_view_range = 50.0;

        let mut ldw_left = false;

        let passing_car_amount = ((time - 15.0) % 15.0) / 15.0;
        let mut passing_car_distance = -15.0 + passing_car_amount * 45.0;

        if passing_car_distance > -6.0 && passing_car_distance < 4.0 {
            vehicle_state.blindspots.left =
                oem_signals_reference::models::core::BlindspotState::Warn;
        }

        // Simulate an FCW with Lateral Control disabled.
        if time > 25.0 && time < 30.0 {
            let mut fcw_amount = (time - 25.0) / 5.0;
            fcw_amount = fcw_amount * fcw_amount; // make it non-linear
                                                  // For the first 25% of the FCW time we make the car in front slam on the brakes,
                                                  // then we make it go out again.
            if fcw_amount < 0.25 {
                let close = fcw_amount / 0.25;
                lead_car_distance = lead_car_distance * (1.0 - close) + close * 8.0;
                if fcw_amount > 0.2 {
                    lead_car_tracking_state =
                        CarVizObjectTrackingState::WarnWithAlphaMask(FRONT_COLLISION_ALPHA_MARK);
                }
            } else {
                let close = (fcw_amount - 0.25) / 0.75;
                lead_car_distance = lead_car_distance * close + 8.0 * (1.0 - close);
                if fcw_amount < 0.4 {
                    lead_car_tracking_state =
                        CarVizObjectTrackingState::WarnWithAlphaMask(FRONT_COLLISION_ALPHA_MARK);
                }
            }
        }

        // Simulate an LDW with Lateral Control disabled
        if time > 31.0 && time < 35.0 {
            let ldw_amount = (std::f32::consts::PI * (time - 31.0) / 4.0).sin();
            c0 -= ldw_amount * ldw_amount;
            if ldw_amount > 0.5 {
                ldw_left = true;
            }
        }

        // Enable ACC

        // Enable lateral control
        if time > 36.0 {
            vehicle_state.lateral_control_state.system_state = LateralControlSystemState::Engaged;
            lead_car_tracking_state = CarVizObjectTrackingState::Lead;
            lane_line_color = active_lane_line_color;
            outer_right_lane_line_color = active_lane_line_color;
        }

        // Simulate a hillcrest with limited visibility
        if time > 41.0 && time < 49.0 {
            let hillcrest_amount = (std::f32::consts::PI * (time - 41.0) / 8.0).sin();
            vehicle_state.road_scene.road_lanes.front_lane_view_range =
                50.0 - hillcrest_amount * 35.0;
        }

        let mut auto_lane_change = false;
        let mut left_lane_boundary = eval_cubic_poly(-1.5 + c0, 0.0, c2, 0.0);
        let mut right_lane_boundary = eval_cubic_poly(1.5 + c0, 0.0, c2, 0.0);
        // Do a lane change
        if time > 53.0 && time < 59.0 {
            let lane_change_amount = (std::f32::consts::PI * (time - 53.0) / 12.0).sin();

            vehicle_state.light_state.turn_left = LightStatus::On;
            auto_lane_change = true;
            if lane_change_amount < 0.25 {
                let d = lane_change_amount / 0.25;
                left_lane_boundary = lane_change_cubic_poly(-1.5 + c0, 0.0, c2, 0.0, 3.0 * d);
                right_lane_boundary = lane_change_cubic_poly(1.5 + c0, 0.0, c2, 0.0, 3.0 * d);
            } else {
                // Now move c0 so we transition to the adjacent lane.
                let d = (lane_change_amount - 0.25) / 0.75;
                let id = 1.0 - d;
                left_lane_boundary = lane_change_cubic_poly(-1.5 + c0, 0.0, c2, 0.0, 3.0 * id);
                right_lane_boundary = lane_change_cubic_poly(1.5 + c0, 0.0, c2, 0.0, 3.0 * id);
                // only move c0 after we've generated the path, because the path must start under the car.
                c0 -= 3.0 * d;
                outer_right_lane_line_color = inactive_lane_line_color_distant;
                outer_left_lane_line_color = active_lane_line_color;
            }
        }
        if time > 59.0 {
            c0 -= 3.0;
            passing_car_distance = -20.0;
            lead_car_tracking_state = CarVizObjectTrackingState::Visible;
            outer_right_lane_line_color = inactive_lane_line_color_distant;
            outer_left_lane_line_color = active_lane_line_color;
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
        let passing_car_amount = passing_car_amount.clamp(0.0, 1.0);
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
                0.7,
                0.7,
                0.7,
                0.6 * passing_car_opacity * range_opacity(passing_car_distance),
            ),
            lateral_offset: passing_car_offset,
            longitudinal_offset: passing_car_distance,
            ground_offset: 0.0,
            heading: rad2deg(passing_car_heading),
        });

        let slow_car_offset = sample_cubic_poly(-3.0 + c0, 0.0, c2, 0.0, slow_car_distance + 5.0);
        let slow_car_heading = sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, slow_car_distance + 5.0);
        // Fade in/out
        let slow_car_amount = slow_car_amount.clamp(0.0, 1.0);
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

    vehicle_state
}
