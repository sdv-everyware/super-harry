/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! A mock ADAS perception domain controller for generating simulated vehicle data.

use harry_control_api::vehicle_data::{
    AdasLaneSurface, AdasLineType, AdasObject, AdasObjectState, AdasSpline, AdasSplineState,
    AdasSystemState, LateralControlState, PublishAdasLaneSurfaces, PublishAdasObjects,
    PublishAdasSplines, PublishAdasSystemState, PublishVehicleDataRequest,
};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};
use viz_framework::math::{
    eval_cubic_poly, lane_change_cubic_poly, sample_cubic_poly, sample_cubic_poly_angle,
};

/// A mock ADAS perception domain controller.
pub struct FakePerception {}

impl FakePerception {
    /// Starts the background thread that emits simulated ADAS perception data.
    pub fn start(tx: Sender<PublishVehicleDataRequest>) -> std::thread::JoinHandle<()> {
        thread::spawn(move || {
            let start_time = Instant::now();
            loop {
                let time = start_time.elapsed().as_secs_f32();
                let (objects, splines, surfaces, system_state) = generate_perception_data(time);

                if let Err(e) =
                    tx.send(PublishVehicleDataRequest::AdasSystemState(PublishAdasSystemState {
                        state: system_state,
                    }))
                {
                    log::warn!("FakePerception: Failed to send system state: {:?}", e);
                    break;
                }

                if let Err(e) =
                    tx.send(PublishVehicleDataRequest::AdasLaneSurfaces(PublishAdasLaneSurfaces {
                        surfaces,
                    }))
                {
                    log::warn!("FakePerception: Failed to send surfaces: {:?}", e);
                    break;
                }

                if let Err(e) =
                    tx.send(PublishVehicleDataRequest::AdasSplines(PublishAdasSplines { splines }))
                {
                    log::warn!("FakePerception: Failed to send splines: {:?}", e);
                    break;
                }

                if let Err(e) =
                    tx.send(PublishVehicleDataRequest::AdasObjects(PublishAdasObjects { objects }))
                {
                    log::warn!("FakePerception: Failed to send objects: {:?}", e);
                    break;
                }

                // 20Hz update rate
                thread::sleep(Duration::from_millis(50));
            }
        })
    }
}

/// Generates a single frame of simulated ADAS perception data for the given elapsed time.
pub fn generate_perception_data(
    time: f32,
) -> (Vec<AdasObject>, Vec<AdasSpline>, Vec<AdasLaneSurface>, AdasSystemState) {
    let time = time % 80.0;
    let mut objects = Vec::new();
    let mut splines = Vec::new();
    let mut surfaces = Vec::new();
    let mut lanekeep_engaged = false;

    if time > 16.0 {
        let mut c0 = (time * 20.0).sin() / 280.0;
        let c2 = ((time / 2.0 + 0.7).sin() + 1.0) / 1200.0;

        let mut lead_car_distance = 20.0 + (time * 10.0).sin() * 0.05 + (time / 3.0).sin() * 2.0;
        let slow_car_amount = ((time - 19.0) % 17.0) / 17.0;
        let slow_car_distance = 40.0 - slow_car_amount * 35.0;

        let passing_car_amount = ((time - 15.0) % 15.0) / 15.0;
        let mut passing_car_distance = -15.0 + passing_car_amount * 45.0;

        let lead_car_opacity = 1.0;

        let mut lead_car_state = AdasObjectState::Normal;
        let mut ldw_left = false;

        // Simulate FCW
        if time > 25.0 && time < 30.0 {
            let mut fcw_amount = (time - 25.0) / 5.0;
            fcw_amount = fcw_amount * fcw_amount;
            if fcw_amount < 0.25 {
                let close = fcw_amount / 0.25;
                lead_car_distance = lead_car_distance * (1.0 - close) + close * 8.0;
                if fcw_amount > 0.2 {
                    lead_car_state = AdasObjectState::Warning;
                }
            } else {
                let close = (fcw_amount - 0.25) / 0.75;
                lead_car_distance = lead_car_distance * close + 8.0 * (1.0 - close);
                if fcw_amount < 0.4 {
                    lead_car_state = AdasObjectState::Warning;
                }
            }
        }

        // Simulate LDW
        if time > 31.0 && time < 35.0 {
            let ldw_amount = (std::f32::consts::PI * (time - 31.0) / 4.0).sin();
            c0 -= ldw_amount * ldw_amount;
            if ldw_amount > 0.5 {
                ldw_left = true;
            }
        }

        // Lanekeeping engaged
        if time > 36.0 {
            lanekeep_engaged = true;
            lead_car_state = AdasObjectState::Lead;
        }

        if time > 53.0 && time < 59.0 {
            let lane_change_amount = (std::f32::consts::PI * (time - 53.0) / 12.0).sin();
            if lane_change_amount >= 0.25 {
                let d = (lane_change_amount - 0.25) / 0.75;
                c0 -= 3.0 * d;
            }
        }
        if time > 59.0 {
            c0 -= 3.0;
            passing_car_distance = -20.0;
            lead_car_state = AdasObjectState::Normal;
        }

        // Generate physical lane lines AFTER c0 is adjusted, so they shift underneath the ego car
        let right_lane_points = eval_cubic_poly(-1.5 + c0, 0.0, c2, 0.0);
        let left_lane_points = eval_cubic_poly(1.5 + c0, 0.0, c2, 0.0);
        let outer_left_points = eval_cubic_poly(4.5 + c0, 0.0, c2, 0.0);

        let mut right_lane_state =
            if lanekeep_engaged { AdasSplineState::Active } else { AdasSplineState::Normal };
        let left_lane_state = if ldw_left {
            AdasSplineState::Warning
        } else if lanekeep_engaged {
            AdasSplineState::Active
        } else {
            AdasSplineState::Normal
        };
        let mut outer_left_state = AdasSplineState::Normal;

        if time > 53.0 && time < 59.0 {
            let lane_change_amount = (std::f32::consts::PI * (time - 53.0) / 12.0).sin();
            if lane_change_amount >= 0.25 {
                right_lane_state = AdasSplineState::Normal;
                outer_left_state = AdasSplineState::Active;
            }
        }
        if time > 59.0 {
            right_lane_state = AdasSplineState::Normal;
            outer_left_state = AdasSplineState::Active;
        }

        let mut left_line_type = AdasLineType::Solid;
        if time > 53.0 && time < 59.0 {
            left_line_type = AdasLineType::Dashed(4);
        }

        splines.push(AdasSpline {
            id: 1,
            semantic_tag: "LaneBoundaryRight".to_string(),
            state: right_lane_state,
            line_type: AdasLineType::Solid,
            points: right_lane_points.clone(),
            width: 0.2,
        });
        splines.push(AdasSpline {
            id: 2,
            semantic_tag: "LaneBoundaryLeft".to_string(),
            state: left_lane_state,
            line_type: left_line_type,
            points: left_lane_points.clone(),
            width: 0.2,
        });
        splines.push(AdasSpline {
            id: 3,
            semantic_tag: "LaneBoundaryOuterLeft".to_string(),
            state: outer_left_state,
            line_type: AdasLineType::Solid,
            points: outer_left_points.clone(),
            width: 0.2,
        });

        // The blue carpet (surface) uses an S-curve to snake into the new lane during a lane change.
        let mut surface_right_points = right_lane_points.clone();
        let mut surface_left_points = left_lane_points.clone();

        if time > 53.0 && time < 59.0 {
            let lane_change_amount = (std::f32::consts::PI * (time - 53.0) / 12.0).sin();
            if lane_change_amount < 0.25 {
                let d = lane_change_amount / 0.25;
                surface_right_points = lane_change_cubic_poly(-1.5 + c0, 0.0, c2, 0.0, 3.0 * d);
                surface_left_points = lane_change_cubic_poly(1.5 + c0, 0.0, c2, 0.0, 3.0 * d);
            } else {
                let d = (lane_change_amount - 0.25) / 0.75;
                let id = 1.0 - d;
                surface_right_points =
                    lane_change_cubic_poly(-1.5 + (c0 + 3.0 * d), 0.0, c2, 0.0, 3.0 * id);
                surface_left_points =
                    lane_change_cubic_poly(1.5 + (c0 + 3.0 * d), 0.0, c2, 0.0, 3.0 * id);
            }
        } else if time >= 59.0 {
            // After the lane change is complete, the physical coordinate system (c0) has shifted
            // by 3 meters. The ego car is now bounded by the original 'left' and 'outer_left' lanes.
            surface_right_points = left_lane_points.clone();
            surface_left_points = outer_left_points.clone();
        }

        if lanekeep_engaged {
            surfaces.push(AdasLaneSurface {
                id: 1,
                left_points: surface_left_points,
                right_points: surface_right_points,
                is_active: true,
            });
        }

        // Lead car
        let lead_car_offset = sample_cubic_poly(c0, 0.0, c2, 0.0, lead_car_distance + 5.0);
        let lead_car_heading = sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, lead_car_distance + 5.0);
        objects.push(AdasObject {
            id: 10,
            class_tag: "Car".to_string(),
            state: lead_car_state,
            position_x: lead_car_offset,
            position_y: 0.0,
            position_z: lead_car_distance,
            heading_rad: lead_car_heading,
            confidence: lead_car_opacity,
        });

        // Passing car
        let passing_car_offset =
            sample_cubic_poly(3.0 + c0, 0.0, c2, 0.0, passing_car_distance + 5.0);
        let passing_car_heading =
            sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, passing_car_distance + 5.0);
        let passing_car_amount = passing_car_amount.clamp(0.0, 1.0);
        let passing_car_opacity = if passing_car_amount < 0.05 {
            passing_car_amount / 0.05
        } else if passing_car_amount > 0.7 {
            (1.0 - (passing_car_amount - 0.7) / 0.05).max(0.0)
        } else {
            1.0
        };

        let mut passing_car_state = AdasObjectState::Normal;
        if passing_car_distance > -6.0 && passing_car_distance < 4.0 {
            passing_car_state = AdasObjectState::InBlindspotLeft;
        }

        if passing_car_opacity > 0.01 {
            objects.push(AdasObject {
                id: 11,
                class_tag: "Truck".to_string(),
                state: passing_car_state,
                position_x: passing_car_offset,
                position_y: 0.0,
                position_z: passing_car_distance,
                heading_rad: passing_car_heading,
                confidence: passing_car_opacity,
            });
        }

        // Slow car
        let slow_car_offset = sample_cubic_poly(-3.0 + c0, 0.0, c2, 0.0, slow_car_distance + 5.0);
        let slow_car_heading = sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, slow_car_distance + 5.0);
        let slow_car_amount = slow_car_amount.clamp(0.0, 1.0);
        let slow_car_opacity = if slow_car_amount < 0.02 {
            slow_car_amount / 0.02
        } else if slow_car_amount > 0.98 {
            1.0 - (slow_car_amount - 0.98) / 0.02
        } else {
            1.0
        };
        if slow_car_opacity > 0.01 {
            objects.push(AdasObject {
                id: 12,
                class_tag: "Car".to_string(),
                state: AdasObjectState::Normal,
                position_x: slow_car_offset,
                position_y: 0.0,
                position_z: slow_car_distance,
                heading_rad: slow_car_heading,
                confidence: slow_car_opacity,
            });
        }

        // HOV marking
        let carpool_marker_amount = (time % 27.0) / 27.0;
        let carpool_marker_distance = 40.0 - carpool_marker_amount * 620.0;
        let carpool_marker_offset =
            sample_cubic_poly(3.0 + c0, 0.0, c2, 0.0, carpool_marker_distance + 5.0);
        let carpool_marker_heading =
            sample_cubic_poly_angle(0.0, 0.0, c2, 0.0, carpool_marker_distance + 5.0);
        objects.push(AdasObject {
            id: 13,
            class_tag: "RoadMarking_HighOccupancyVehicle".to_string(),
            state: AdasObjectState::Normal,
            position_x: carpool_marker_offset,
            position_y: 0.0,
            position_z: carpool_marker_distance,
            heading_rad: carpool_marker_heading,
            confidence: 1.0,
        });
    }

    let lateral_control_state = if lanekeep_engaged {
        LateralControlState::Engaged
    } else {
        LateralControlState::Available
    };

    (objects, splines, surfaces, AdasSystemState { lateral_control_state })
}
