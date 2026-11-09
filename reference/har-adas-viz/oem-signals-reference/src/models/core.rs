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

use adas_renderer::model;
use viz_framework::Color;

use super::adas::{CarVizObject, LaneBoundary, LaneSurface, RoadLanes};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
/// State of the drive unit
pub enum DriveUnitPowerState {
    /// The drive unit is off
    #[default]
    Off,
    /// The drive unit is on
    On,
}

/// The vehicle's gear shift state
#[derive(Debug, Clone, Copy, PartialEq, Hash, Default)]
pub enum ShiftState {
    /// Park
    #[default]
    P,
    /// Reverse
    R,
    /// Neutral
    N,
    /// Drive
    D,
    /// Some other generic shift state
    Other,
}
impl ShiftState {
    /// Returns true if the vehicle is in a driving gear (not Park or Neutral).
    pub fn is_producing(&self) -> bool {
        !matches!(self, ShiftState::P | ShiftState::N)
    }
}

/// Status of an individual light or lamp.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LightStatus {
    /// Lights are on
    On,
    /// Lights are off
    #[default]
    Off,
}
impl LightStatus {
    /// Checks if the light is currently on.
    pub fn on(&self) -> bool {
        matches!(self, LightStatus::On)
    }
    /// Converts a boolean directly into a LightStatus.
    pub fn from_bool(b: bool) -> LightStatus {
        if b {
            LightStatus::On
        } else {
            LightStatus::Off
        }
    }
}

/// Represents the comprehensive state of all exterior lights.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LightState {
    /// Left signal light state
    pub turn_left: LightStatus,
    /// Right signal light state
    pub turn_right: LightStatus,
    /// Main headlight state
    pub main_beam: LightStatus,
    /// High beam state
    pub high_beam: LightStatus,
    /// Day-time Running Lamp state
    pub daytime_running_lamp: LightStatus,
    /// Break light state
    pub brakes: LightStatus,
    /// Reverse light state
    pub reverse_light: LightStatus,
}

/// Status of an individual door or trunk lid.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum DoorStatus {
    /// Door is closed
    #[default]
    Closed,
    /// Door is slightly open
    Ajar,
    /// Door is open
    Open,
}

impl DoorStatus {
    /// Converts a boolean directly into an Open/Closed DoorStatus.
    pub fn from_bool(b: bool) -> DoorStatus {
        if b {
            DoorStatus::Open
        } else {
            DoorStatus::Closed
        }
    }
    /// Checks if the door is currently open.
    pub fn is_open(&self) -> bool {
        *self == DoorStatus::Open
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
/// The state of all vehicle doors and trunk
pub struct BodyState {
    /// Driver door state
    pub door_state_driver: DoorStatus,
    /// Passenger door state
    pub door_state_passenger: DoorStatus,
    /// Rear left door state
    pub door_state_rl: DoorStatus,
    /// Rear right door state
    pub door_state_rr: DoorStatus,
    /// Front trunk state
    pub door_state_front_trunk: DoorStatus,
    /// Rear trunk state
    pub door_state_rear_trunk: DoorStatus,
}

/// The state of the seatbelts
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeatbeltState {
    /// Is the driver seatbelt fastened?
    pub driver_seatbelt_fastened: bool,
    /// Is the passenger seatbelt fastened?
    pub passenger_seatbelt_fastened: bool,
}
impl SeatbeltState {
    /// Chainable builder for driver seatbelt state.
    pub fn driver(self, fastened: bool) -> Self {
        SeatbeltState { driver_seatbelt_fastened: fastened, ..self }
    }
    /// Chainable builder for passenger seatbelt state.
    pub fn passenger(self, fastened: bool) -> Self {
        SeatbeltState { passenger_seatbelt_fastened: fastened, ..self }
    }
}
impl Default for SeatbeltState {
    fn default() -> Self {
        SeatbeltState { driver_seatbelt_fastened: true, passenger_seatbelt_fastened: true }
    }
}

/// The current operational status of the lateral control (lane keeping) system.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LateralControlSystemState {
    /// System is completely disabled or unavailable.
    #[default]
    Unavailable,
    /// System is ready to be engaged.
    Available,
    /// System is actively controlling lateral movement.
    Engaged,
    /// System was just turned off.
    RecentlyDisengaged,
    /// Initial failure to engage.
    FailedToEngage1,
    /// Secondary failure to engage.
    FailedToEngage2,
    /// Critical takeover request issued.
    TakeOverImmediately,
    /// Imminent takeover request issued.
    TakeOverSoon,
    /// System is losing confidence in lane lines.
    LowConfidence,
    /// System is ready but suggesting engagement.
    AvailablePromptEngage,
    /// System is engaged but needs driver input/awareness.
    EngagedNeedsDriversActivity,
}

/// Complete state covering the lateral control system engagement and targeted lanes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LateralControlState {
    /// The high-level mode of the lateral controller.
    pub system_state: LateralControlSystemState,
    /// Indicates if the system is currently tracking the left lane line.
    pub left_lane: bool,
    /// Indicates if the system is currently tracking the right lane line.
    pub right_lane: bool,
}
impl LateralControlState {
    /// Chainable builder for updating the internal system state enum.
    pub fn system_state(self, system_state: LateralControlSystemState) -> Self {
        LateralControlState { system_state, ..self }
    }
}

/// Representation of ultrasonic or similar distance sensors around the vehicle.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParkingAssistantState {
    /// Array of distance readings for sensors sweeping the front bumper.
    pub front_sensors: Vec<f32>,
    /// Array of distance readings for sensors sweeping the rear bumper.
    pub rear_sensors: Vec<f32>,
}
impl ParkingAssistantState {
    /// Chainable builder to update a specific front sensor value by index.
    pub fn front_sensor(self, index: usize, value: f32) -> Self {
        let mut sensors = self.front_sensors;
        sensors[index] = value;
        ParkingAssistantState { front_sensors: sensors, ..self }
    }
    /// Chainable builder to update a specific rear sensor value by index.
    pub fn rear_sensor(self, index: usize, value: f32) -> Self {
        let mut sensors = self.rear_sensors;
        sensors[index] = value;
        ParkingAssistantState { rear_sensors: sensors, ..self }
    }
}

/// Intent or active state of an automated lane change maneuver.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum LaneChangeDir {
    /// No lane change is active.
    #[default]
    None,
    /// Changing to the left lane.
    Left,
    /// Changing to the right lane.
    Right,
}

/// Status of blindspot detection for a given side of the vehicle.
#[derive(Debug, Clone, PartialEq)]
pub enum BlindspotState {
    /// Standard rendering state with a custom solid color (often transparent).
    Normal(Color),
    /// Critical warning state indicating an object in the blindspot.
    Warn,
    /// A bespoke shader material applied over the blindspot mesh.
    Custom(model::Shader, Color),
}
impl Default for BlindspotState {
    fn default() -> Self {
        BlindspotState::Normal(Color::from_u8s(0, 0, 0, 0))
    }
}
/// The collection of all active blindspot alerts around the vehicle.
#[derive(Debug, Clone, PartialEq)]
pub struct Blindspots {
    /// State of the left blindspot monitor.
    pub left: BlindspotState,
    /// State of the right blindspot monitor.
    pub right: BlindspotState,
    /// Z-axis start coordinate mapping blindspot geometry.
    pub back_z: f32,
    /// Z-axis end coordinate mapping blindspot geometry.
    pub front_z: f32,
}
impl Default for Blindspots {
    fn default() -> Self {
        Blindspots {
            left: BlindspotState::default(),
            right: BlindspotState::default(),
            back_z: -6.0,
            front_z: 4.0,
        }
    }
}
impl Blindspots {
    /// Builder pattern applied to update the left detection state.
    pub fn left(self, left: BlindspotState) -> Self {
        Blindspots { left, ..self }
    }
    /// Builder pattern applied to update the right detection state.
    pub fn right(self, right: BlindspotState) -> Self {
        Blindspots { right, ..self }
    }
}

/// Representation of the road scene; this may be too low level and need another pass to
/// decide on highlighting & color/presentation stuff based on the target vehicle UI and
/// on other state
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RoadScene {
    /// Collection of tracked external actors (cars, pedestrians).
    pub objects: Vec<CarVizObject>,
    /// Any automated lane change maneuvers currently in progress.
    pub pending_lane_change: LaneChangeDir,
    /// Comprehensive lane configuration enclosing the current viewpoint.
    pub road_lanes: RoadLanes,
}
impl RoadScene {
    /// Updates the viewable range spanning the derived lanes.
    pub fn lane_view_range(self, range: f32) -> Self {
        RoadScene { road_lanes: self.road_lanes.lane_view_range(range), ..self }
    }
    /// Injects geometric line configurations.
    pub fn lines(self, lines: Vec<LaneBoundary>, line_offset: f32) -> Self {
        RoadScene { road_lanes: self.road_lanes.lines(lines, line_offset), ..self }
    }
    /// Replaces the primary highlighted lane definitions.
    pub fn lanes(self, lanes: Vec<LaneSurface>) -> Self {
        RoadScene { road_lanes: self.road_lanes.lanes(lanes), ..self }
    }
}

/// VehicleState contains a collection of state members that represent the overall state
/// of the vehicle
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleState {
    /// Operational status of the EV powertrain.
    pub drive_unit_power_state: DriveUnitPowerState,
    /// Status overview of occupant restraints.
    pub seatbelt_state: SeatbeltState,
    /// Transmission gear selection.
    pub shift_state: ShiftState,
    /// Active illumination systems.
    pub light_state: LightState,
    /// Open/close status of doors and trunks.
    pub body_state: BodyState,
    /// Curvature projection derived from steering wheels.
    pub turn_angle: f32,
    /// Ego vehicle velocity magnitude.
    pub vehicle_speed: f32,
    /// Lane keeping and steering assist state parameters.
    pub lateral_control_state: LateralControlState,
    /// Low-speed ultrasonic proximity sensor readings.
    pub parking_assistant_state: ParkingAssistantState,
    /// Aggregated structures tracking lanes and dynamic agents.
    pub road_scene: RoadScene,
    /// Side collision and proximity warnings.
    pub blindspots: Blindspots,
}

impl Default for VehicleState {
    fn default() -> VehicleState {
        VehicleState {
            drive_unit_power_state: DriveUnitPowerState::Off,
            shift_state: ShiftState::P,
            light_state: LightState::default(),
            body_state: BodyState::default(),
            seatbelt_state: SeatbeltState::default(),
            vehicle_speed: 0.0,
            turn_angle: 0.0,
            lateral_control_state: LateralControlState::default(),
            parking_assistant_state: ParkingAssistantState::default(),
            road_scene: RoadScene::default(),
            blindspots: Blindspots::default(),
        }
    }
}
