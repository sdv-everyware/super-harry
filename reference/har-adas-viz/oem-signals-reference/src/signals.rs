// Copyright (C) 2024 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use crate::models::adas::{CarVizObject, RoadLanes};
use crate::models::core::{
    BodyState, DriveUnitPowerState, LateralControlState, LightState, ParkingAssistantState,
    SeatbeltState, ShiftState,
};
use std::time::Duration;
use viz_framework::math::KalmanFilter1D;

/// Raw noisy signals from the vehicle CAN/Ethernet bus.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawVehicleSignals {
    /// Ego speed in m/s
    pub speed: f32,
    /// Steering angle in radians
    pub steering_angle: f32,
    /// Detected lane lines
    pub lanes: RoadLanes,
    /// Detected surrounding objects
    pub objects: Vec<CarVizObject>,
    /// Drive state (P, R, N, D)
    pub shift_state: ShiftState,
    /// Seatbelt state
    pub seatbelt_state: SeatbeltState,
    /// Body state (doors, trunks)
    pub body_state: BodyState,
    /// Light state (turn signals, headlights, etc.)
    pub light_state: LightState,
    /// Parking assistant state (ultrasonics)
    pub parking_assistant_state: ParkingAssistantState,
    /// Lateral control system state (lane keep availability/engagement)
    pub lateral_control_state: LateralControlState,
    /// Drive unit power state
    pub drive_unit_power_state: DriveUnitPowerState,
}

/// Smoothed and filtered signals ready for visualization.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FilteredVehicleSignals {
    /// Smoothed ego speed in m/s
    pub speed: f32,
    /// Smoothed steering angle in radians
    pub steering_angle: f32,
    /// Dead-reckoned and smoothed lane lines
    pub lanes: RoadLanes,
    /// Dead-reckoned and smoothed objects
    pub objects: Vec<CarVizObject>,
    /// Drive state (P, R, N, D)
    pub shift_state: ShiftState,
    /// Seatbelt state
    pub seatbelt_state: SeatbeltState,
    /// Body state (doors, trunks)
    pub body_state: BodyState,
    /// Light state (turn signals, headlights, etc.)
    pub light_state: LightState,
    /// Parking assistant state (ultrasonics)
    pub parking_assistant_state: ParkingAssistantState,
    /// Lateral control system state (lane keep availability/engagement)
    pub lateral_control_state: LateralControlState,
    /// Drive unit power state
    pub drive_unit_power_state: DriveUnitPowerState,
}

/// The state kept between frames to allow for filtering
#[derive(Debug, Clone)]
pub struct FilterState {
    /// Filter for ego speed.
    pub speed_filter: KalmanFilter1D,
    /// Filter for steering angle.
    pub steering_filter: KalmanFilter1D,
}

impl Default for FilterState {
    fn default() -> Self {
        Self {
            speed_filter: KalmanFilter1D::new(0.0, 1.0, 0.1, 0.5),
            steering_filter: KalmanFilter1D::new(0.0, 1.0, 0.1, 0.5),
        }
    }
}

/// Maps raw, noisy OEM signals into clean, continuous states using the framework's mathematical primitives.
pub fn filter_signals(
    raw_signals: &RawVehicleSignals,
    _dt: Duration,
    mut state: FilterState,
) -> (FilteredVehicleSignals, FilterState) {
    // 1. Predict using our internal model (assumes constant velocity model for now)
    state.speed_filter.predict(0.0);
    state.steering_filter.predict(0.0);

    // 2. Update with raw measurements
    state.speed_filter.update(raw_signals.speed);
    state.steering_filter.update(raw_signals.steering_angle);

    // 3. For complex structures like lanes and objects, we might lerp or dead-reckon their positions
    // based on ego-vehicle speed and steering. For Iteration 1, we pass them directly or apply simple smoothing.
    // In a full implementation, we'd iterate over raw_signals.objects and apply exponential decay or Kalman filters
    // to their lateral and longitudinal offsets.

    let mut filtered_objects = raw_signals.objects.clone();
    for _obj in &mut filtered_objects {
        // Example: Apply simple exponential decay to object heading to smooth it out
        // (In reality, we'd maintain a HashMap of Kalman filters per object ID)
        // Here we just use the raw value for now to keep the signature intact.
    }

    let filtered = FilteredVehicleSignals {
        speed: state.speed_filter.state,
        steering_angle: state.steering_filter.state,
        lanes: raw_signals.lanes.clone(),
        objects: filtered_objects,
        shift_state: raw_signals.shift_state,
        seatbelt_state: raw_signals.seatbelt_state,
        body_state: raw_signals.body_state,
        light_state: raw_signals.light_state,
        parking_assistant_state: raw_signals.parking_assistant_state.clone(),
        lateral_control_state: raw_signals.lateral_control_state,
        drive_unit_power_state: raw_signals.drive_unit_power_state,
    };

    (filtered, state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::core::ShiftState;

    #[test]
    fn test_speed_smoothing() {
        let mut raw = RawVehicleSignals {
            speed: 0.0,
            steering_angle: 0.0,
            lanes: RoadLanes::default(),
            objects: vec![],
            shift_state: ShiftState::P,
            seatbelt_state: Default::default(),
            body_state: Default::default(),
            light_state: Default::default(),
            parking_assistant_state: Default::default(),
            lateral_control_state: Default::default(),
            drive_unit_power_state: crate::models::core::DriveUnitPowerState::Off,
        };

        let state = FilterState {
            speed_filter: KalmanFilter1D::new(0.0, 1.0, 0.1, 0.5),
            steering_filter: KalmanFilter1D::new(0.0, 1.0, 0.1, 0.5),
        };

        // Inject sudden noise into speed
        raw.speed = 10.0;
        let dt = Duration::from_secs_f32(0.016); // 60fps

        let (filtered, _new_state) = filter_signals(&raw, dt, state);

        // Output should be smoothed, not immediately jumping to 10
        assert!(filtered.speed > 0.0);
        assert!(filtered.speed < 10.0);
    }
}
