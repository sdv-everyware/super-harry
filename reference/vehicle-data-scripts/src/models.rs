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

// use crate::Color;
// use renderer_rs::model;
use std::collections::HashSet;
use std::fmt;
use std::slice::Iter;

use crate::adas_models::{CarVizObject, LaneBoundary, LaneSurface, RoadLanes};

#[derive(Debug, Clone, PartialEq)]
pub struct Color {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Color {
    pub fn from_u8s(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: a as f32 / 255.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// Type of unit to describe distance
pub enum DistanceUnits {
    /// Meters, kilometers, KPH
    Metric,
    /// Inches, miles, MPH
    Imperial,
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// Type of units to describe vehicle range
pub enum RangeUnits {
    /// Vehicle range expressed as the amount of distance that can be travelled
    Distance,
    /// Vehicle range expressed as a percentage of battery remaining
    Percentage,
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// Type of unit to describe temperature
pub enum TemperatureUnits {
    /// Celsius
    Celsius,
    /// Fahrenheight
    Fahrenheit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// Type of unit to describe
pub enum ClockType {
    /// 24 hour clock
    Clock24,
    /// 12 hour am/pm clock
    Clock12,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplaySettings {
    /// The type of distance unit to display
    pub distance_units: DistanceUnits,
    /// The type of range unit to display
    pub range_units: RangeUnits,
    /// The type of temperature unit to display
    pub temp_units: TemperatureUnits,
    /// The type of clock to display
    pub clock_type: ClockType,
}

impl Default for DisplaySettings {
    fn default() -> DisplaySettings {
        DisplaySettings {
            distance_units: DistanceUnits::Imperial,
            range_units: RangeUnits::Percentage,
            temp_units: TemperatureUnits::Fahrenheit,
            clock_type: ClockType::Clock12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// State of the drive unit
pub enum DriveUnitPowerState {
    /// The drive unit is off
    Off,
    /// The drive unit is on
    On,
    // XXX: Charging?
}
/// The state of the vehicle with respect to charging.
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum ChargeState {
    /// There is nothing plugged into the charge port
    NotPluggedIn,
    /// The car is scheduled to be charged at a later time
    Scheduled,
    /// The car is currently charging
    ChargingInProgress,
    /// The car has completed charging
    ChargingComplete,
}

impl ChargeState {
    /// Returns true if the charger is plugged into the charge port
    pub fn is_plugged_in(&self) -> bool {
        *self != ChargeState::NotPluggedIn
    }
}

/// The vehicle screen's power state
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum ScreenPowerState {
    /// The screen is off
    Off,
    /// The screen is on
    On,
    /// The screen is in Dim mode. This typically happens if the car is parked with occupants but
    /// there has been no activity for some time.
    Dim,
}

impl ScreenPowerState {
    /// Returns true if the screen is On or Dim
    pub fn is_screen_on(&self) -> bool {
        *self != ScreenPowerState::Off
    }
}

/// Describes what kind of occupants, if any, are in the car
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum OccupantState {
    /// There is a driver present
    DriverPresent,
    /// There is no driver present but there is at least one other person in the car
    PassengersPresent,
    /// There is nobody in the car
    Empty,
}

impl OccupantState {
    /// Returns true if the car has at least one occupant
    pub fn has_occupant(&self) -> bool {
        *self != OccupantState::Empty
    }
}

/// The vehicle's speed
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Speed {
    /// Speed in MPH
    Mph(f32),
    /// Speed in KPH
    Kph(f32),
}
impl Speed {
    /// Constructs a Speed from the given units
    pub fn from_units(speed: f32, unit: DistanceUnits) -> Speed {
        match unit {
            DistanceUnits::Metric => Speed::Kph(speed),
            DistanceUnits::Imperial => Speed::Mph(speed),
        }
    }
    /// Returns true if the vehicle speed is 0
    pub fn is_zero(&self) -> bool {
        match self {
            Speed::Mph(x) => *x < 0.1,
            Speed::Kph(x) => *x < 0.1,
        }
    }
    /// Convert speed into MPH
    pub fn as_mph(&self) -> f32 {
        match self {
            Speed::Mph(x) => *x,
            Speed::Kph(x) => *x / 1.609344,
        }
    }
    /// Convert speed into KPH
    pub fn as_kph(&self) -> f32 {
        match self {
            Speed::Mph(x) => *x * 1.609344,
            Speed::Kph(x) => *x,
        }
    }
    /// Convert speed to meters/second {
    pub fn as_meters_per_sec(&self) -> f32 {
        match self {
            Speed::Mph(x) => *x * 0.44704,
            Speed::Kph(x) => *x * 0.27778,
        }
    }
    /// Convert speed into the specified distance unit
    pub fn as_units(&self, units: DistanceUnits) -> f32 {
        match units {
            DistanceUnits::Metric => self.as_kph(),
            DistanceUnits::Imperial => self.as_mph(),
        }
    }
}

/// A temperature measurement in Celsius or Fahrenheit
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Temperature {
    /// Temperature in Celsius
    Celsius(f32),
    /// Temperature in Fahrenheit
    Fahrenheit(f32),
}
impl Temperature {
    /// Convert speed into Celsius
    pub fn as_celsius(&self) -> f32 {
        match self {
            Temperature::Celsius(x) => *x,
            Temperature::Fahrenheit(x) => (*x - 32.0) / 1.8,
        }
    }
    /// Convert speed into Fahrenheit
    pub fn as_fahrenheit(&self) -> f32 {
        match self {
            Temperature::Celsius(x) => *x * 1.8 + 32.0,
            Temperature::Fahrenheit(x) => *x,
        }
    }
    /// Convert speed into the specified distance unit
    pub fn as_units(&self, units: TemperatureUnits) -> f32 {
        match units {
            TemperatureUnits::Celsius => self.as_celsius(),
            TemperatureUnits::Fahrenheit => self.as_fahrenheit(),
        }
    }
}

/// A model for the current media that is playing
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaNowPlaying {
    pub track: String,
    pub artist: String,
    pub album: String,
    pub art_uri: String,
}

impl MediaNowPlaying {
    pub fn new(track: String, artist: String, album: String, art_uri: String) -> MediaNowPlaying {
        MediaNowPlaying { track, artist, album, art_uri }
    }
}
/// A model for the navigation info needed to display nav instructions and info in the UI
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NavState {
    // This needs to be expanded to have a lot more data
    pub arrival_time: String,
}

impl NavState {
    pub fn new(arrival_time: &str) -> NavState {
        NavState { arrival_time: arrival_time.to_string() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Distance {
    /// Distance in miles
    Miles(f32),
    /// Distance in kilometers
    Kilometers(f32),
}
impl Distance {
    /// Convert distance into miles
    pub fn as_miles(&self) -> f32 {
        match self {
            Distance::Miles(mi) => *mi,
            Distance::Kilometers(km) => km / 1.609344,
        }
    }
    /// Convert distance into kilometers
    pub fn as_kilometers(&self) -> f32 {
        match self {
            Distance::Miles(mi) => mi * 1.609344,
            Distance::Kilometers(km) => *km,
        }
    }
    /// Convert distance to the specified unit
    pub fn as_unit(&self, unit: DistanceUnits) -> f32 {
        match unit {
            DistanceUnits::Imperial => self.as_miles(),
            DistanceUnits::Metric => self.as_kilometers(),
        }
    }
    /// Initialize from the given units
    pub fn from_units(dist: f32, unit: DistanceUnits) -> Self {
        match unit {
            DistanceUnits::Imperial => Distance::Miles(dist),
            DistanceUnits::Metric => Distance::Kilometers(dist),
        }
    }
}
impl Default for Distance {
    fn default() -> Distance {
        Distance::Miles(0.0)
    }
}

/// The vehicle's gear shift state
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum ShiftState {
    /// Park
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
    pub fn is_producing(&self) -> bool {
        match self {
            ShiftState::P => false,
            ShiftState::N => false,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightStatus {
    /// Lights are on
    On,
    /// Lights are off
    Off,
}
impl Default for LightStatus {
    fn default() -> LightStatus {
        LightStatus::Off
    }
}
impl LightStatus {
    pub fn on(&self) -> bool {
        match self {
            LightStatus::On => true,
            _ => false,
        }
    }
    pub fn from_bool(b: bool) -> LightStatus {
        if b {
            LightStatus::On
        } else {
            LightStatus::Off
        }
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DoorStatus {
    /// Door is closed
    Closed,
    /// Door is slightly open
    Ajar,
    /// Door is open
    Open,
}

impl Default for DoorStatus {
    fn default() -> DoorStatus {
        DoorStatus::Closed
    }
}

impl DoorStatus {
    pub fn from_bool(b: bool) -> DoorStatus {
        if b {
            DoorStatus::Open
        } else {
            DoorStatus::Closed
        }
    }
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
    // We might also want info on switches, since we can observe when the switch is
    // being pulled but the closure is locked.

    // Can also do window position.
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
    pub fn driver(self, fastened: bool) -> Self {
        SeatbeltState { driver_seatbelt_fastened: fastened, ..self }
    }
    pub fn passenger(self, fastened: bool) -> Self {
        SeatbeltState { passenger_seatbelt_fastened: fastened, ..self }
    }
}
impl Default for SeatbeltState {
    fn default() -> Self {
        SeatbeltState { driver_seatbelt_fastened: true, passenger_seatbelt_fastened: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WiperState {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClimateState {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LockState {}

/// This enum contains the common ISO 2575 telltale types. All of the
/// telltales listed in this enum can be rendered by the Telltales
/// component.
#[derive(Debug, Clone, Copy, PartialEq, Hash, Eq)]
pub enum Telltale {
    HighBeam,       // ISO 2575 A.01
    LowBeam,        // ISO 2675 A.02
    FrontFogLight,  // ISO 2675 A.05
    RearFogLight,   // ISO 2675 A.06
    PositionLights, // ISO 2675 A.09

    BrakeFailure,         // ISO 2675 B.01
    ParkingBrake,         // ISO 2675 B.02
    AntiLockBrakeFailure, // ISO 2675 B.05

    StabilityControl, // ISO 2675 J.14

    SeatBelt, // ISO 2675 K.01
    Airbag,   // ISO 2675 K.02

    LowTirePressure, // ISO 2675 K.10
}
impl Telltale {
    pub fn asset_name(&self) -> &'static str {
        match self {
            Telltale::HighBeam => "telltale/lights/highbeam.png",
            Telltale::LowBeam => "telltale/lights/lowbeam.png",
            Telltale::FrontFogLight => "telltale/lights/frontfog.png",
            Telltale::RearFogLight => "telltale/lights/rearfog.png",
            Telltale::PositionLights => "telltale/lights/sidelights.png",

            Telltale::BrakeFailure => "telltale/brakes/failure.png",
            Telltale::ParkingBrake => "telltale/brakes/parking.png",
            Telltale::AntiLockBrakeFailure => "telltale/brakes/abs.png",

            Telltale::StabilityControl => "telltale/stability/failure.png",

            Telltale::SeatBelt => "telltale/seatbelt/seatbelt.png",
            Telltale::Airbag => "telltale/airbag/driver.png",

            Telltale::LowTirePressure => "telltale/tpms/warning.png",
        }
    }
    pub fn iterator() -> Iter<'static, Telltale> {
        // XXX: This *must* be kept up to date with the enum. It's used by the telltale
        //      display to load all of the assets.
        static TELLTALES: [Telltale; 12] = [
            Telltale::HighBeam,
            Telltale::LowBeam,
            Telltale::FrontFogLight,
            Telltale::RearFogLight,
            Telltale::PositionLights,
            Telltale::BrakeFailure,
            Telltale::ParkingBrake,
            Telltale::AntiLockBrakeFailure,
            Telltale::StabilityControl,
            Telltale::SeatBelt,
            Telltale::Airbag,
            Telltale::LowTirePressure,
        ];
        TELLTALES.iter()
    }
}
#[allow(non_camel_case_types, dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Hash, Eq)]
pub enum StatusIconType {
    E10E_ice_crystal,    // Icy road
    E11F_Reifendruck,    // Tire pressure
    E15B_Halteassistent, // Hold assist
    E33B_Park_Text,
    E100_Bremse,           // Brake
    E110_EPS,              // Emergency power steering
    E126_hint,             // Hint to show during popups
    E159_EPB,              // Parking brake
    E300_ABS,              // Anti-lock brakes
    E303_Airbag,           // Airbag
    E337_Anhaengerblinker, // Trailer turn signals
    E338_MIL,              // Check engine

    E12B_Gurtschloss_offen(u32), // Seatbelt open (can have multiple)
    E12C_Gurtschloss_geschlossen(u32), // Seatbelt closed (can have multiple)
    E168_HandsFree,              // Hands free
    E334_Handsoff(u32),          // Lane guidance inactive (multiple colors)
    E341_ACA_QF_Lenkrad(u32),    // Lane guidance active (multiple colors)
    E33D_PEA,                    // Foot off accelerator
    E33E_LDW,                    // Lane departure warning
    E26E_Staupilot,              // Traffic jam pilot?
    E33F_Fernlicht,              // High Beam
    E287_Abblendlicht,           // Dimmed headlights
    E288_Standlicht,             // Parking light
    E157_ESP,                    // Stability
    E13A_Gurtwarnung,            // Seatbelt warning
    E307_ACC(u32),               // Auto cruise control
    E307_ACC_HighSpeed,          // ACC speed set higher than speed limit
}

impl fmt::Display for StatusIconType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AlertStyle {
    Silent,
    TelltaleOnly,
    Notification,
    Popup,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AlertChime {
    NoChime,
    SeatBeltReminder,
    OhOh,
}
impl AlertChime {
    pub fn repeats(&self) -> bool {
        match self {
            AlertChime::NoChime => false,
            AlertChime::SeatBeltReminder => true,
            AlertChime::OhOh => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Alert {
    id: u32, // This is a combination of some ECU ID and some alert id.
    telltale: Option<Telltale>,
    style: AlertStyle,
    chime: AlertChime,
}

/// State of cruise control
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CruiseSystemState {
    /// Cruise is unavailable
    Unavailable,
    /// Cruise is available but not being used
    Available,
    /// Cruise is available and engaged
    Engaged,
    /// Cruise is engaged but driver is accelerating
    EngagedDriverOverride,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CruiseState {
    pub system_state: CruiseSystemState,
    pub set_speed: Option<Speed>, // None means no set speed
                                  // XXX: Need stuff on lead car, I think, maybe on max set speed.
                                  // XXX: Does front collision warning go here?
}
impl Default for CruiseState {
    fn default() -> Self {
        CruiseState { system_state: CruiseSystemState::Unavailable, set_speed: None }
    }
}

// Detected speed limit
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpeedLimit {
    Unknown,
    US(Speed),
    Vienna(Speed),
}
impl Default for SpeedLimit {
    fn default() -> Self {
        SpeedLimit::Unknown
    }
}

pub enum DriverAttentionState {
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LateralControlSystemState {
    Unavailable,
    Available,
    Engaged,
    RecentlyDisengaged,
    FailedToEngage1,
    FailedToEngage2,
    TakeOverImmediately,
    TakeOverSoon,
    LowConfidence,
    AvailablePromptEngage,
    EngagedNeedsDriversActivity,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LateralControlState {
    pub system_state: LateralControlSystemState,
    pub left_lane: bool,
    pub right_lane: bool,
}
impl Default for LateralControlState {
    fn default() -> Self {
        LateralControlState {
            system_state: LateralControlSystemState::Unavailable,
            left_lane: false,
            right_lane: false,
        }
    }
}
impl LateralControlState {
    pub fn system_state(self, system_state: LateralControlSystemState) -> Self {
        LateralControlState { system_state, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmergencyAutonomousVehicleOverrideState {
    Available,
    ForwardCollisionWarningActivated,     // FCW
    AutonomousEmergencyBrakingActivated,  // AEB
    AutonomousEmergencySteeringActivated, // AES
    EmegencySteeringSupportActivated,     // ESS
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParkingAssistantState {
    pub front_sensors: Vec<f32>,
    pub rear_sensors: Vec<f32>,
}
impl ParkingAssistantState {
    pub fn front_sensor(self, index: usize, value: f32) -> Self {
        let mut sensors = self.front_sensors;
        sensors[index] = value;
        ParkingAssistantState { front_sensors: sensors, ..self }
    }
    pub fn rear_sensor(self, index: usize, value: f32) -> Self {
        let mut sensors = self.rear_sensors;
        sensors[index] = value;
        ParkingAssistantState { rear_sensors: sensors, ..self }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LaneChangeDir {
    None,
    Left,
    Right,
}
impl Default for LaneChangeDir {
    fn default() -> Self {
        LaneChangeDir::None
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum BlindspotState {
    Normal(Color),
    Warn,
    //Custom(model::Shader, Color),
}
impl Default for BlindspotState {
    fn default() -> Self {
        BlindspotState::Normal(Color::from_u8s(0, 0, 0, 0))
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Blindspots {
    pub left: BlindspotState,
    pub right: BlindspotState,
    pub back_z: f32,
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
    pub fn left(self, left: BlindspotState) -> Self {
        Blindspots { left, ..self }
    }
    pub fn right(self, right: BlindspotState) -> Self {
        Blindspots { right, ..self }
    }
}

/// Representation of the road scene; this may be too low level and need another pass to
/// decide on highlighting & color/presentation stuff based on the target vehicle UI and
/// on other state
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RoadScene {
    pub objects: Vec<CarVizObject>,
    pub pending_lane_change: LaneChangeDir,
    pub road_lanes: RoadLanes,
}
impl RoadScene {
    pub fn lane_view_range(self, range: f32) -> Self {
        RoadScene { road_lanes: self.road_lanes.lane_view_range(range), ..self }
    }
    pub fn lines(self, lines: Vec<LaneBoundary>, line_offset: f32) -> Self {
        RoadScene { road_lanes: self.road_lanes.lines(lines, line_offset), ..self }
    }
    pub fn lanes(self, lanes: Vec<LaneSurface>) -> Self {
        RoadScene { road_lanes: self.road_lanes.lanes(lanes), ..self }
    }
}

/// Simple struct to represent current time
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClockTime {
    pub hour: u32,
    pub minutes: u32,
    pub seconds: u32,
}

// XXX: Will need to expand upon this in a big way, and that will require
//      splitting it into more sub-structs.
/// VehicleState contains a collection of state members that represent the overall state
/// of the vehicle
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleState {
    pub display_settings: DisplaySettings,
    //pub alerts: Vec<Alert>,
    pub telltales: HashSet<Telltale>,
    pub status_icons: HashSet<StatusIconType>,
    pub drive_unit_power_state: DriveUnitPowerState,
    pub charge_state: ChargeState,
    pub screen_power_state: ScreenPowerState,
    pub occupancy_state: OccupantState,
    pub seatbelt_state: SeatbeltState,
    pub shift_state: ShiftState,
    pub light_state: LightState,
    pub body_state: BodyState,
    pub lock_state: LockState,
    pub climate_state: ClimateState,
    pub wiper_state: WiperState,
    pub turn_angle: f32,
    pub vehicle_speed: Speed,
    pub power_level: f32, // -ve for regen, +ve for energy consumed, kW. Hopefully from BMS so you can see HVAC impact.
    pub state_of_charge: f32, // percentage
    pub range: Distance,
    pub odometer: Distance,
    pub outside_temp: Temperature,
    pub media_now_playing: MediaNowPlaying,
    pub nav_state: NavState,
    pub speed_limit: SpeedLimit,
    pub cruise_state: CruiseState,
    pub lateral_control_state: LateralControlState,
    pub emergency_autonomous_vehicle_override_state: EmergencyAutonomousVehicleOverrideState,
    pub parking_assistant_state: ParkingAssistantState,
    pub road_scene: RoadScene,
    pub blindspots: Blindspots,
    pub clock_time: ClockTime,
    pub engine_rpm: u32,
}
impl Default for VehicleState {
    fn default() -> VehicleState {
        VehicleState {
            display_settings: DisplaySettings::default(),
            //alerts: vec![],
            telltales: HashSet::new(),
            status_icons: HashSet::new(),
            drive_unit_power_state: DriveUnitPowerState::Off,
            charge_state: ChargeState::NotPluggedIn,
            screen_power_state: ScreenPowerState::On,
            occupancy_state: OccupantState::DriverPresent,
            shift_state: ShiftState::P,
            light_state: LightState::default(),
            body_state: BodyState::default(),
            seatbelt_state: SeatbeltState::default(),
            lock_state: LockState {},
            climate_state: ClimateState {},
            wiper_state: WiperState {},
            vehicle_speed: Speed::Mph(0.0),
            turn_angle: 0.0,
            power_level: 0.0,
            state_of_charge: 100.0,
            range: Distance::Miles(0.0),
            odometer: Distance::Miles(0.0),
            outside_temp: Temperature::Fahrenheit(68.0),
            media_now_playing: MediaNowPlaying::default(),
            nav_state: NavState::default(),
            speed_limit: SpeedLimit::default(),
            cruise_state: CruiseState::default(),
            lateral_control_state: LateralControlState::default(),
            emergency_autonomous_vehicle_override_state:
                EmergencyAutonomousVehicleOverrideState::Available,
            parking_assistant_state: ParkingAssistantState::default(),
            road_scene: RoadScene::default(),
            blindspots: Blindspots::default(),
            clock_time: ClockTime::default(),
            engine_rpm: 0,
        }
    }
}
