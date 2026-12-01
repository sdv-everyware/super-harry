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

//! Defines the vehicle data API for Harry, the reference implementation.
//!
//! This module contains the data structures and traits that define the vehicle data API.

/// The topic of the vehicle speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum VehicleSpeedTopic {
    /// The current speed of the vehicle.
    VehicleSpeed = 0,
    /// The maximum speed of the vehicle.
    MaxSpeed = 1,
    /// The speed limit of the current road.
    Speedlimit = 2,
}

/// The speed of the vehicle.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleSpeed {
    /// The speed of the vehicle in km/h.
    pub speed: u32,
    /// The precise speed of the vehicle in km/h.
    pub precise_speed: f32,
}

/// The telltale to be displayed on the instrument cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum Telltale {
    /// The oil pressure telltale.
    OilPressure = 0,
    /// The engine temperature telltale.
    EngineTemp = 1,
    /// The check engine telltale.
    CheckEngine = 2,
    /// The charging failure telltale.
    ChargingFailure = 3,
    /// The driver seatbelt telltale.
    SeatbeltDriver = 4,
    /// The passenger seatbelt telltale.
    SeatbeltPassenger = 5,
    /// The low tire pressure telltale.
    LowTirePressure = 6,
    /// The airbag telltale.
    Airbag = 7,
    /// The ABS telltale.
    Abs = 8,
    /// The brake telltale.
    Brake = 9,
    /// The traction control telltale.
    Traction = 10,
    /// The fog lights telltale.
    FogLights = 11,
    /// The park lights telltale.
    ParkLights = 12,
    /// The high beam telltale.
    Hibeam = 13,
    /// The low beam telltale.
    Lowbeam = 14,
    /// The left turn signal telltale.
    TurnSignalLeft = 15,
    /// The right turn signal telltale.
    TurnSignalRight = 16,
    /// The ADAS telltale.
    Adas = 17,
    /// The max speed displayed telltale.
    MaxSpeedDisplayed = 18,
    /// The speed limit displayed telltale.
    SpeedLimitDisplayed = 20,
    /// The emergency light telltale.
    EmergencyLight = 22,
    /// The open doors telltale.
    OpenDoors = 23,
    /// The open trunk telltale.
    OpenTrunk = 24,
}

/// The status of the telltale.
#[derive(Clone, Debug, PartialEq)]
pub struct TellTaleStatus {
    /// Whether the telltale should be displayed.
    pub alert: bool,
}

/// The gear of the vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum Gear {
    /// Park.
    P = 0,
    /// Reverse.
    R = 1,
    /// Neutral.
    N = 2,
    /// Drive.
    D = 3,
}

/// The topic of the current gear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum CurrentGearTopic {
    /// The current gear of the vehicle.
    Gear = 0,
}

/// The current gear of the vehicle.
#[derive(Clone, Debug, PartialEq)]
pub struct CurrentGear {
    /// The current gear of the vehicle.
    pub gear: Gear,
}

/// The topic of the engine RPM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum EngineRpmTopic {
    /// The engine RPM of the vehicle.
    EngineRpm = 0,
}

/// The engine RPM of the vehicle.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineRpm {
    /// The engine RPM of the vehicle.
    pub rpm: u32,
}

/// The location of the tire.
// From: vehicle_tire.proto
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum Location {
    /// The front left tire.
    FrontLeft = 0,
    /// The front right tire.
    FrontRight = 1,
    /// The rear left tire.
    RearLeft = 2,
    /// The rear right tire.
    RearRight = 3,
    /// The fifth wheel.
    FifthWheel = 4,
}

/// The pressure of the tire.
#[derive(Clone, Debug, PartialEq)]
pub struct TirePressure {
    /// The pressure of the tire in kPa.
    pub pressure: u32,
}

/// The temperature of the tire.
#[derive(Clone, Debug, PartialEq)]
pub struct TireTemperature {
    /// The temperature of the tire in Celsius.
    pub temperature: u32,
}

/// The status of the publish vehicle data response.
// From: vehicledata_grpc_service.proto
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum PublishVehicleDataResponseStatus {
    /// The status is unknown.
    StatusUnknown = 0,
    /// The status is OK.
    StatusOk = 1,
    /// The status is not delivered.
    StatusNotDelivered = 2,
}

/// The vehicle speed data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishVehicleSpeed {
    /// The topic of the vehicle speed.
    pub topic: VehicleSpeedTopic,
    /// The speed of the vehicle.
    pub speed: VehicleSpeed,
}

/// The telltale status data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishTelltaleStatus {
    /// The topic of the telltale.
    pub topic: Telltale,
    /// The status of the telltale.
    pub status: TellTaleStatus,
}

/// The current gear data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishCurrentGear {
    /// The topic of the current gear.
    pub topic: CurrentGearTopic,
    /// The current gear of the vehicle.
    pub gear: CurrentGear,
}

/// The tire pressure data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishTirePressure {
    /// The topic of the tire pressure.
    pub topic: Location,
    /// The pressure of the tire.
    pub pressure: TirePressure,
}

/// The engine RPM data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishEngineRpm {
    /// The topic of the engine RPM.
    pub topic: EngineRpmTopic,
    /// The engine RPM of the vehicle.
    pub rpm: EngineRpm,
}

/// The topic of the remaining range signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum RangeRemainingTopic {
    /// The remaining range.
    RangeRemaining = 0,
}

/// The remaining range data.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeRemaining {
    /// The remaining range in distance units.
    pub remaining_range: f32,
}

/// The remaining range data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishRangeRemaining {
    /// The topic of the remaining range signal.
    pub topic: RangeRemainingTopic,
    /// The remaining range data.
    pub status: RangeRemaining,
}

/// The state of an ADAS object.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum AdasObjectState {
    /// Normal state.
    #[default]
    Normal,
    /// Lead vehicle (e.g. ACC target).
    Lead,
    /// Warning state (e.g. FCW).
    Warning,
    /// Object is in the left blindspot.
    InBlindspotLeft,
    /// Object is in the right blindspot.
    InBlindspotRight,
}

/// An ADAS tracked dynamic object (e.g., car, pedestrian).
#[derive(Clone, Debug, PartialEq)]
pub struct AdasObject {
    /// Persistent tracker ID.
    pub id: u64,
    /// Semantic class tag (e.g., "Car", "Pedestrian").
    pub class_tag: String,
    /// The semantic state of the object.
    pub state: AdasObjectState,
    /// Lateral offset (meters).
    pub position_x: f32,
    /// Elevation (meters).
    pub position_y: f32,
    /// Longitudinal distance (meters).
    pub position_z: f32,
    /// Rotation relative to ego (radians).
    pub heading_rad: f32,
    /// Detection certainty (0.0 - 1.0).
    pub confidence: f32,
}

/// ADAS tracked dynamic objects data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishAdasObjects {
    /// The tracked ADAS objects.
    pub objects: Vec<AdasObject>,
}

/// The state of an ADAS spline.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum AdasSplineState {
    /// Normal state.
    #[default]
    Normal,
    /// Active state (e.g. lanekeeping engaged).
    Active,
    /// Warning state (e.g. LDW).
    Warning,
}

/// The physical type of the lane boundary.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum AdasLineType {
    /// A solid line.
    #[default]
    Solid,
    /// A dashed line with a specific dash length.
    Dashed(u32),
    /// A double solid line.
    DoubleSolid,
    /// Botts dots (raised pavement markers).
    BottsDots,
}

/// An ADAS path prediction or lane marking.
#[derive(Clone, Debug, PartialEq)]
pub struct AdasSpline {
    /// Spline ID.
    pub id: u32,
    /// Semantic tag (e.g., "LeftLaneBoundary").
    pub semantic_tag: String,
    /// The semantic state of the spline.
    pub state: AdasSplineState,
    /// The physical line type.
    pub line_type: AdasLineType,
    /// (X, Z) coordinate pairs in ego space.
    pub points: Vec<(f32, f32)>,
    /// Line thickness (meters).
    pub width: f32,
}

/// ADAS tracked splines data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishAdasSplines {
    /// The tracked ADAS splines.
    pub splines: Vec<AdasSpline>,
}

/// An ADAS lane surface (a highlighted path between two boundaries).
#[derive(Clone, Debug, PartialEq)]
pub struct AdasLaneSurface {
    /// Surface ID.
    pub id: u32,
    /// Left boundary points.
    pub left_points: Vec<(f32, f32)>,
    /// Right boundary points.
    pub right_points: Vec<(f32, f32)>,
    /// Whether this surface is actively engaged/highlighted.
    pub is_active: bool,
}

/// ADAS lane surfaces data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishAdasLaneSurfaces {
    /// The lane surfaces.
    pub surfaces: Vec<AdasLaneSurface>,
}

/// The state of the lateral control system (e.g., lanekeeping).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum LateralControlState {
    /// System is unavailable or faulting.
    #[default]
    Unavailable,
    /// System is available to be engaged.
    Available,
    /// System is actively engaged.
    Engaged,
}

/// Global state for the ADAS perception system.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AdasSystemState {
    /// The state of the lateral control system.
    pub lateral_control_state: LateralControlState,
}

/// ADAS system state to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishAdasSystemState {
    /// The ADAS system state.
    pub state: AdasSystemState,
}

/// ADAS parking sensors data to be published.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishAdasParkingSensors {
    /// The front parking sensors.
    pub front_sensors: Vec<f32>,
    /// The rear parking sensors.
    pub rear_sensors: Vec<f32>,
}

/// The request to publish vehicle data.
///
/// This enum represents all the possible vehicle data that can be published.
#[derive(Clone, Debug)]
pub enum PublishVehicleDataRequest {
    /// The vehicle speed data.
    VehicleSpeed(PublishVehicleSpeed),
    /// The telltale status data.
    TelltaleStatus(PublishTelltaleStatus),
    /// The current gear data.
    CurrentGear(PublishCurrentGear),
    /// The tire pressure data.
    TirePressure(PublishTirePressure),
    /// The engine RPM data.
    EngineRpm(PublishEngineRpm),
    /// The remaining range data.
    RangeRemaining(PublishRangeRemaining),
    /// The ADAS objects data.
    AdasObjects(PublishAdasObjects),
    /// The ADAS splines data.
    AdasSplines(PublishAdasSplines),
    /// The ADAS lane surfaces data.
    AdasLaneSurfaces(PublishAdasLaneSurfaces),
    /// The ADAS global system state.
    AdasSystemState(PublishAdasSystemState),
    /// The ADAS parking sensors data.
    AdasParkingSensors(PublishAdasParkingSensors),
}
