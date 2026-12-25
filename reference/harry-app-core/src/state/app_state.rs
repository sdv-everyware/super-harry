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

use crate::ui::model::{HarUIStyle, HarUIWrapperVariant};

use har_platform_api::camera::FrameBufferEventDesc;
use har_types::animation::AnimationName;
use harry::design_tokens_and_variables::{VariableMode, VariableSource};
use harry::state::Remember;
use std::collections::{BTreeSet, HashMap};
use std::time::Instant;

use crate::state::actions::ContainerSize;
use crate::state::app_state::VehicleDoor::Locked;
use crate::state::ego_car::EgoCarState;
use crate::state::timer::DelayedActions;
use crate::test_log::TestLog;
use har_platform_api::i18n::locale::Locale;
use har_platform_api::looper::DisplayId;

/// Represents a static UI element from data.json.
#[derive(serde::Deserialize, Debug, Clone)]
pub struct StaticUiElement {
    /// The X coordinate.
    pub x: u32,
    /// The Y coordinate.
    pub y: u32,
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
    /// The element name.
    pub name: String,
}

/// Represents the data.json structure.
#[derive(serde::Deserialize, Debug, Clone)]
pub struct DataJson {
    /// The static UI elements.
    pub static_ui_elements: Vec<StaticUiElement>,
}

/// The top-level state for the application.
#[derive(Debug)]
pub struct State {
    /// The step of the welcome animation.
    pub welcome_animation_step: u8,
    /// The timer guard for the welcome animation cycle.
    pub welcome_animation_timer: Option<crate::state::timer::DelayedActionRequest>,
    /// The timer guard for the heartbeat icon long press debug menu toggle.
    pub heartbeat_long_press_timer: Option<crate::state::timer::DelayedActionRequest>,
    /// The timer guard for the telltale icon long press move buggy action.
    pub telltale_long_press_timer: Option<crate::state::timer::DelayedActionRequest>,
    /// The timer for delayed actions.
    pub timer: DelayedActions,
    /// The state of the vehicle.
    pub vehicle: VehicleState,
    /// The state of the guest.
    pub guest: GuestInfo,
    /// Map of display_id to GuestState for multi-display support.
    pub guest_states: HashMap<u32, GuestState>,
    /// The settings state.
    pub settings: SettingsState,
    /// The camera preview state.
    pub camera_preview: CameraPreviewState,
    /// The instrument cluster state.
    pub instrument_cluster: GuestInfo,
    /// The ego car state.
    pub ego_car: EgoCarState,
    /// The container size.
    pub container_size: HashMap<DisplayId, ContainerSize>,
    /// The display initialization error.
    pub display_error: Option<String>,
    /// The instantiated test event logger.
    pub test_log: TestLog,
}

/// Represents an active alert.
#[derive(Debug, Hash, Eq, PartialEq, Copy, Clone, Ord, PartialOrd)]
pub enum ActiveAlert {
    /// The tire pressure is low.
    LowTirePressure,
}

impl ActiveAlert {
    /// Returns the priority of the alert.
    pub fn priority(&self) -> u32 {
        match &self {
            ActiveAlert::LowTirePressure => 1,
        }
    }
}

impl State {
    /// Creates an empty state and accepts an explicit TestLog instance.
    pub fn empty_state(delayed_actions: DelayedActions, test_log: TestLog) -> State {
        State {
            welcome_animation_step: 0,
            welcome_animation_timer: None,
            heartbeat_long_press_timer: None,
            telltale_long_press_timer: None,
            container_size: HashMap::new(),
            timer: delayed_actions,
            guest: GuestInfo { state: GuestState::Disconnected, uptime: 0 },
            guest_states: HashMap::new(),
            test_log,
            vehicle: VehicleState {
                gear: "P".into(),
                charging: false,
                speed: 0f32,
                engine_rpm: 0u32,
                temperature: 80f32,
                doors: vec![Locked, Locked, Locked, Locked],
                telltales: Telltales::default(),
                ev_battery_level: EvBatteryLevel::default(),
                active_alerts: BTreeSet::new(),
                current_alert: Remember::new(None),
                hvac: HvacState::default(),
            },
            settings: SettingsState {
                theme: HarryAppTheme::MaterialTheme,
                variable_mode: HarryVariableMode::Default,
                ui_style: HarUIStyle::Retro,
                wrapper_variant: HarUIWrapperVariant::Full,
                locale: HarryAppLocale::DesignDefault.locale(),
                units: DisplayUnits {
                    speed: DistanceUnit::Imperial,
                    distance: DistanceUnit::Imperial,
                    fuel_level: FuelLevelUnit::Percentage,
                    temperature: TemperatureUnit::F,
                },
                // Switch between Local or Remote VariableCollection
                variable_source: VariableSourceSetting::Remote,
                debug_state: Default::default(),
                debug_menu_visible: false,
                ignore_vehicle_data: false,
                show_sm_outlines: true,
                debug_panel_tab: Default::default(),
                always_heartbeat_enabled: false,
                actual_guest_states: HashMap::new(),
                enable_debug_mode: false,
                color_tokens: HashMap::new(),
                animation_name: None,
                animation_overrides: HashMap::new(),
            },
            camera_preview: CameraPreviewState {
                framebuffer: None,
                guest_info: GuestInfo { state: GuestState::Disconnected, uptime: 0 },
                last_update: Instant::now(),
                timeout_refresh: None,
            },
            instrument_cluster: GuestInfo { state: GuestState::Disconnected, uptime: 0 },
            ego_car: Default::default(),
            display_error: None,
        }
    }
}

/// Represents information about the guest.
#[derive(Clone, Debug)]
pub struct GuestInfo {
    /// The state of the guest.
    pub state: GuestState,
    /// The uptime of the guest.
    pub uptime: u128,
}

// -- settings / user

/// Represents the settings state.
#[derive(Debug)]
pub struct SettingsState {
    /// The display units.
    pub units: DisplayUnits,
    /// The application theme.
    pub theme: HarryAppTheme,
    /// The locale.
    pub locale: Locale,
    /// The variable mode.
    pub variable_mode: HarryVariableMode,
    /// The UI style.
    pub ui_style: HarUIStyle,
    /// The HAR UI wrapper variant.
    pub wrapper_variant: HarUIWrapperVariant,
    /// The variable source.
    pub variable_source: VariableSourceSetting,
    /// The debug mode.
    pub debug_state: DebugState,
    /// Whether the on-screen debug menu overlay is visible.
    pub debug_menu_visible: bool,
    /// Whether to ignore incoming vehicle data (for debugging/testing).
    pub ignore_vehicle_data: bool,
    /// Whether to show safety monitor outlines in the UI.
    pub show_sm_outlines: bool,
    /// The currently selected tab in the debug panel.
    pub debug_panel_tab: DebugPanelTabSetting,
    /// Whether heartbeat override is enabled.
    pub always_heartbeat_enabled: bool,
    /// Real guest states saved during override.
    pub actual_guest_states: HashMap<u32, GuestState>,
    /// Whether debug mode is explicitly enabled.
    pub enable_debug_mode: bool,
    /// Color tokens map overrides.
    pub color_tokens: HashMap<String, dc_bundle::color::Color>,
    /// Global animation override currently active.
    pub animation_name: Option<AnimationName>,
    /// Node-specific animation overrides keyed by node identifier.
    pub animation_overrides: HashMap<String, AnimationName>,
}

/// Represents the selected tab in the debug panel.
#[derive(Clone, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum DebugPanelTabSetting {
    /// The theme selection and general controls tab.
    #[default]
    Theme,
    /// The safety monitor telltales controls tab.
    SafetyMonitor,
}

impl SettingsState {
    /// Toggle through UI style variants
    pub fn toggle_ui_style(&mut self) {
        match self.ui_style {
            HarUIStyle::Modern => self.ui_style = HarUIStyle::ModernADAS,
            HarUIStyle::ModernADAS => self.ui_style = HarUIStyle::Retro,
            HarUIStyle::Retro => self.ui_style = HarUIStyle::RetroADAS,
            HarUIStyle::RetroADAS => self.ui_style = HarUIStyle::Compact,
            HarUIStyle::Compact => self.ui_style = HarUIStyle::Thin,
            // Medium currently crashes due to no #HAR-UI node found.
            //HarUIStyle::Thin => self.ui_style = HarUIStyle::Medium,
            HarUIStyle::Thin => self.ui_style = HarUIStyle::Maps,
            HarUIStyle::Medium => self.ui_style = HarUIStyle::Maps,
            HarUIStyle::Maps => self.ui_style = HarUIStyle::Modern,
            HarUIStyle::ModernCamera => self.ui_style = HarUIStyle::RetroCamera,
            HarUIStyle::RetroCamera => self.ui_style = HarUIStyle::CompactCamera,
            HarUIStyle::CompactCamera => self.ui_style = HarUIStyle::ThinCamera,
            HarUIStyle::ThinCamera => self.ui_style = HarUIStyle::MediumCamera,
            HarUIStyle::MediumCamera => self.ui_style = HarUIStyle::MapsCamera,
            HarUIStyle::MapsCamera => self.ui_style = HarUIStyle::ModernCamera,
        }
    }
}

/// Represents the variable source setting.
#[derive(Clone, Debug)]
pub enum VariableSourceSetting {
    /// Local variable source.
    Local,
    /// Remote variable source.
    Remote,
}

impl VariableSourceSetting {
    /// Converts to a `VariableSource`.
    pub fn to_variable_source(&self) -> VariableSource {
        match self {
            VariableSourceSetting::Local => VariableSource::Local,
            VariableSourceSetting::Remote => VariableSource::Remote,
        }
    }
}

/// Represents a distance unit.
#[derive(Clone, Debug)]
pub enum DistanceUnit {
    /// Metric units.
    Metric,
    /// Imperial units.
    Imperial,
    /// Something else.
    SomethingElse,
}

/// Represents a temperature unit.
#[derive(Clone, Debug, PartialEq)]
pub enum TemperatureUnit {
    /// Celsius.
    C,
    /// Fahrenheit.
    F,
}

/// Represents the size of the cluster.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum ClusterSize {
    /// Small cluster.
    Small,
    /// Medium cluster.
    Medium,
    /// Full cluster.
    #[default]
    Full,
}

impl ClusterSize {
    /// Returns the width of the cluster.
    pub fn width(&self) -> u32 {
        match self {
            ClusterSize::Small => 580,
            ClusterSize::Medium => 850,
            ClusterSize::Full => 1200,
        }
    }
}

/// Represents the theme of the application.
#[derive(Clone, Debug)]
pub enum HarryAppTheme {
    /// Remote Material theme.
    MaterialTheme,
    /// Remote custom theme.
    CustomTheme,
    /// A local material theme.
    LocalMaterialTheme,
    /// A local custom theme.
    LocalCustomTheme,
    /// Material You dynamic theme.
    MaterialYou,
}
const HARRY_APP_MATERIAL_THEME_NAME: &str = "material-theme";
const HARRY_APP_CUSTOM_THEME_NAME: &str = "custom-theme";
const HARRY_APP_LOCAL_MATERIAL_THEME_NAME: &str = "local-material-theme";
const HARRY_APP_LOCAL_CUSTOM_THEME_NAME: &str = "local-custom-theme";
const HARRY_APP_MATERIAL_YOU_THEME_NAME: &str = "material-you";
impl HarryAppTheme {
    /// Returns the name of the theme.
    pub fn name(&self) -> String {
        match self {
            HarryAppTheme::MaterialTheme => HARRY_APP_MATERIAL_THEME_NAME.to_string(),
            HarryAppTheme::CustomTheme => HARRY_APP_CUSTOM_THEME_NAME.to_string(),
            HarryAppTheme::LocalMaterialTheme => HARRY_APP_LOCAL_MATERIAL_THEME_NAME.to_string(),
            HarryAppTheme::LocalCustomTheme => HARRY_APP_LOCAL_CUSTOM_THEME_NAME.to_string(),
            HarryAppTheme::MaterialYou => HARRY_APP_MATERIAL_YOU_THEME_NAME.to_string(),
        }
    }

    /// Creates a theme from a string.
    pub fn from_string(theme: &str) -> Option<Self> {
        match theme {
            HARRY_APP_MATERIAL_THEME_NAME => Some(HarryAppTheme::MaterialTheme),
            HARRY_APP_CUSTOM_THEME_NAME => Some(HarryAppTheme::CustomTheme),
            HARRY_APP_LOCAL_MATERIAL_THEME_NAME => Some(HarryAppTheme::LocalMaterialTheme),
            HARRY_APP_LOCAL_CUSTOM_THEME_NAME => Some(HarryAppTheme::LocalCustomTheme),
            HARRY_APP_MATERIAL_YOU_THEME_NAME => Some(HarryAppTheme::MaterialYou),
            _ => None,
        }
    }
}

/// Represents the variable mode of the application.
#[derive(Clone, Debug)]
pub enum HarryVariableMode {
    /// The default mode.
    Default,
    /// The light mode.
    Light,
    /// The dark mode.
    Dark,
}
const HARRY_APP_DEFAULT_MODE_NAME: &str = "Default";
const HARRY_APP_LIGHT_MODE_NAME: &str = "Light";
const HARRY_APP_DARK_MODE_NAME: &str = "Dark";
impl HarryVariableMode {
    /// Returns the variable mode.
    pub fn variable_mode(&self) -> VariableMode {
        match self {
            HarryVariableMode::Default => VariableMode::Default,
            HarryVariableMode::Light => VariableMode::named(HARRY_APP_LIGHT_MODE_NAME),
            HarryVariableMode::Dark => VariableMode::named(HARRY_APP_DARK_MODE_NAME),
        }
    }

    /// Creates a variable mode from a string.
    pub fn from_string(variable_mode: &str) -> Option<Self> {
        match variable_mode {
            HARRY_APP_DEFAULT_MODE_NAME => Some(HarryVariableMode::Default),
            HARRY_APP_LIGHT_MODE_NAME => Some(HarryVariableMode::Light),
            HARRY_APP_DARK_MODE_NAME => Some(HarryVariableMode::Dark),
            _ => None,
        }
    }
}

/// Represents the locale of the application.
#[derive(Clone, Debug)]
pub enum HarryAppLocale {
    /// The default locale from the design.
    DesignDefault,
    /// English.
    English,
    /// French.
    French,
    /// Canadian French.
    CanadianFrench,
}
const HARRY_APP_LOCALE_ENGLISH: &str = "en";
const HARRY_APP_LOCALE_FRENCH: &str = "fr";
const HARRY_APP_LOCALE_CANADIAN_FRENCH: &str = "fr-CA";
impl HarryAppLocale {
    /// Returns the locale.
    pub fn locale(&self) -> Locale {
        match self {
            HarryAppLocale::DesignDefault => Locale::DesignDefault,
            HarryAppLocale::English => Locale::Default,
            HarryAppLocale::French => Locale::LocaleString(HARRY_APP_LOCALE_FRENCH.to_string()),
            HarryAppLocale::CanadianFrench => {
                Locale::LocaleString(HARRY_APP_LOCALE_CANADIAN_FRENCH.to_string())
            }
        }
    }

    /// Creates a locale from a `Locale`.
    pub fn from_locale(locale: &Locale) -> Option<Self> {
        match locale {
            Locale::DesignDefault => Some(HarryAppLocale::DesignDefault),
            Locale::Default => Some(HarryAppLocale::English),
            Locale::LocaleString(locale_string) => Self::from_string(locale_string.as_str()),
        }
    }

    /// Creates a locale from a string.
    pub fn from_string(locale_string: &str) -> Option<Self> {
        match locale_string {
            // Locale::English is used both for "en" String, and Default.
            HARRY_APP_LOCALE_ENGLISH => Some(HarryAppLocale::English),
            HARRY_APP_LOCALE_FRENCH => Some(HarryAppLocale::French),
            HARRY_APP_LOCALE_CANADIAN_FRENCH => Some(HarryAppLocale::CanadianFrench),
            _ => None,
        }
    }
}

/// Represents the display units.
#[derive(Debug)]
pub struct DisplayUnits {
    /// The distance unit.
    pub distance: DistanceUnit,
    /// The speed unit.
    pub speed: DistanceUnit,
    /// The temperature unit.
    pub temperature: TemperatureUnit,
    /// The fuel level unit.
    pub fuel_level: FuelLevelUnit,
}

/// Represents the fuel level unit.
#[derive(Clone, Debug)]
pub enum FuelLevelUnit {
    /// Distance.
    Distance,
    /// Percentage.
    Percentage,
}

// -- vehicle

/// Represents the telltales.
#[derive(Clone, Debug)]
pub struct Telltales {
    /// The oil pressure telltale.
    pub oil_pressure: bool,
    /// The engine temperature telltale.
    pub engine_temp: bool,
    /// The check engine telltale.
    pub check_engine: bool,
    /// The charging failure telltale.
    pub charging_failure: bool,
    /// The driver's seatbelt telltale.
    pub seatbelt_driver: bool,
    /// The passenger's seatbelt telltale.
    pub seatbelt_passenger: bool,
    /// The seatbelt sign telltale.
    pub seatbelt_sign: Remember<bool>,
    /// The low tire pressure telltale.
    pub low_tire_pressure: Remember<bool>,
    /// The airbag telltale.
    pub airbag: bool,
    /// The ABS telltale.
    pub abs: bool,
    /// The brake telltale.
    pub brake: bool,
    /// The traction control telltale.
    pub traction: bool,
    /// The fog lights telltale.
    pub fog_lights: bool,
    /// The park lights telltale.
    pub park_lights: bool,
    /// The high beam telltale.
    pub hibeam: bool,
    /// The low beam telltale.
    pub lowbeam: bool,
    /// The left turn signal telltale.
    pub turn_signal_left: bool,
    /// The right turn signal telltale.
    pub turn_signal_right: bool,
    /// The ADAS telltale.
    pub adas: bool,
    /// Whether the max speed is displayed.
    pub max_speed_displayed: bool,
    /// The max speed.
    pub max_speed: i32,
    /// Whether the speed limit is displayed.
    pub speed_limit_displayed: bool,
    /// The speed limit.
    pub speed_limit: i32,
    /// The emergency light telltale.
    pub emergency_light: bool,
    /// The open doors telltale.
    pub open_doors: bool,
    /// The open trunk telltale.
    pub open_trunk: bool,
}

impl Telltales {
    /// Sets the driver's seatbelt alert.
    pub fn set_driver_seatbelt_alert(&mut self, value: bool) {
        self.seatbelt_driver = value;
        self.seatbelt_sign.update(self.seatbelt_driver | self.seatbelt_passenger);
    }

    /// Sets the passenger's seatbelt alert.
    pub fn set_passenger_seatbelt_alert(&mut self, value: bool) {
        self.seatbelt_passenger = value;
        self.seatbelt_sign.update(self.seatbelt_driver | self.seatbelt_passenger);
    }
}

impl Default for Telltales {
    fn default() -> Self {
        Telltales {
            oil_pressure: false,
            engine_temp: false,
            check_engine: false,
            charging_failure: false,
            seatbelt_driver: false,
            seatbelt_passenger: false,
            seatbelt_sign: Remember::new(false),
            low_tire_pressure: Remember::new(false),
            airbag: false,
            abs: false,
            brake: false,
            traction: false,
            fog_lights: false,
            park_lights: false,
            hibeam: false,
            lowbeam: false,
            turn_signal_left: false,
            turn_signal_right: false,
            adas: false,
            max_speed_displayed: true,
            max_speed: 55i32,
            speed_limit_displayed: true,
            speed_limit: 65i32,
            emergency_light: false,
            open_doors: false,
            open_trunk: false,
        }
    }
}

/// Represents the state of HVAC control.
#[derive(Debug)]
pub struct HvacState {
    /// AC state.
    pub ac_on: bool,
    /// Fan state.
    pub fan_on: bool,
    /// Vent defrost state.
    pub vent_defrost_on: bool,
    /// Vent face state.
    pub vent_face_on: bool,
    /// Vent feet state.
    pub vent_feet_on: bool,
    /// Left seat heat level.
    pub left_seat_heat_level: u8,
    /// Right seat heat level.
    pub right_seat_heat_level: u8,
    /// AC pressed state.
    pub ac_pressed: bool,
    /// Fan pressed state.
    pub fan_pressed: bool,
    /// Vent defrost pressed state.
    pub vent_defrost_pressed: bool,
    /// Vent face pressed state.
    pub vent_face_pressed: bool,
    /// Vent feet pressed state.
    pub vent_feet_pressed: bool,
    /// Left seat heat pressed state.
    pub left_seat_heat_pressed: bool,
    /// Right seat heat pressed state.
    pub right_seat_heat_pressed: bool,
    /// Left temperature.
    pub left_temp: u32,
    /// Right temperature.
    pub right_temp: u32,
    /// Left temp minus pressed state.
    pub left_temp_minus_pressed: bool,
    /// Left temp plus pressed state.
    pub left_temp_plus_pressed: bool,
    /// Right temp minus pressed state.
    pub right_temp_minus_pressed: bool,
    /// Right temp plus pressed state.
    pub right_temp_plus_pressed: bool,
}

impl Default for HvacState {
    fn default() -> Self {
        Self {
            ac_on: false,
            fan_on: false,
            vent_defrost_on: false,
            vent_face_on: false,
            vent_feet_on: false,
            left_seat_heat_level: 0,
            right_seat_heat_level: 0,
            ac_pressed: false,
            fan_pressed: false,
            vent_defrost_pressed: false,
            vent_face_pressed: false,
            vent_feet_pressed: false,
            left_seat_heat_pressed: false,
            right_seat_heat_pressed: false,
            left_temp: 72,
            right_temp: 72,
            left_temp_minus_pressed: false,
            left_temp_plus_pressed: false,
            right_temp_minus_pressed: false,
            right_temp_plus_pressed: false,
        }
    }
}

/// Represents the state of the vehicle.
#[derive(Debug)]
pub struct VehicleState {
    /// The telltales.
    pub telltales: Telltales,
    /// The doors.
    pub doors: Vec<VehicleDoor>,
    /// The gear.
    pub gear: String,
    /// Whether the vehicle is charging.
    pub charging: bool,
    /// The temperature.
    pub temperature: f32,
    /// The speed.
    // allow more than the predefined ones?
    pub speed: f32,
    /// The engine RPM.
    pub engine_rpm: u32,
    /// The EV battery level.
    pub ev_battery_level: EvBatteryLevel,
    /// The active alerts.
    pub active_alerts: BTreeSet<ActiveAlert>,
    /// The current alert.
    pub current_alert: Remember<Option<ActiveAlert>>,
    /// The HVAC state.
    pub hvac: HvacState,
}

impl VehicleState {
    /// Updates the seatbelt state and any related vehicle states on this struct.
    pub fn update_low_tire_pressure_alert(&mut self, alert_active: bool) {
        self.update_alerts(ActiveAlert::LowTirePressure, alert_active);
    }

    /// Updates the stored active alerts.
    /// - `alert_type`: The alert type to enable or disable.
    /// - `active`: If the given alert type is currently active.
    pub fn update_alerts(&mut self, alert_type: ActiveAlert, active: bool) {
        if active {
            if !self.active_alerts.contains(&alert_type) {
                self.active_alerts.insert(alert_type);
            }
        } else {
            // Remove anything that equals the given alert type.
            self.active_alerts.retain(|item| !matches!(item, _alert_type));
        }
        // Update the current active alert.
        self.current_alert.update(self.active_alerts.iter().next().cloned());
    }
}

/// Represents the state of a vehicle door.
#[derive(Clone, Debug)]
pub enum VehicleDoor {
    /// The door is locked.
    Locked,
    /// The door is opening.
    Opening,
    /// The door is open.
    Open,
    /// The door is closing.
    Closing,
    /// The door is closed.
    Closed,
}

/// Represents the fuel level.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum FuelLevel {
    /// Gas fuel.
    Gas,
    /// Electric fuel.
    Electric,
    /// Hybrid fuel.
    Hybrid,
}

/// Represents the gas fuel level.
#[derive(Debug)]
pub struct GasFuelLevel {
    /// The percentage of fuel remaining.
    pub percentage: f32,
}

/// Represents the EV battery level.
#[derive(Clone, Debug)]
pub struct EvBatteryLevel {
    /// The percentage of battery remaining.
    pub percentage: i32,
    /// The voltage of the battery.
    pub volts: f32,
    /// The remaining range.
    pub remaining_range: f32,
}

impl Default for EvBatteryLevel {
    fn default() -> Self {
        EvBatteryLevel { percentage: 60i32, volts: 220f32, remaining_range: 110f32 }
    }
}

// --- guest
/// Represents the state of the guest.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum GuestState {
    /// The guest is disconnected.
    #[default]
    Disconnected,
    /// The guest is booting.
    Booting(GuestStartingState),
    /// The guest is running.
    Running(GuestRunningState),
}

/// Represents the starting state of the guest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuestStartingState {}

/// Represents the running state of the guest.
#[derive(Clone, Debug, PartialEq)]
pub struct GuestRunningState {
    // ..
}

/// Represents the state of the camera preview.
#[derive(Debug)]
pub struct CameraPreviewState {
    /// The framebuffer.
    pub framebuffer: Option<FrameBufferEventDesc>,
    /// Information about the guest.
    pub guest_info: GuestInfo,
    /// The last time the state was updated.
    pub last_update: Instant,
    /// The pending call of the presenter for the end of the heartbeat timeout.
    pub timeout_refresh: Option<crate::state::timer::DelayedActionRequest>,
}

/// The current state of the Buggy node.
#[derive(Debug, Clone, Copy)]
pub struct BuggyState {
    /// Visibility of Buggy.
    enabled: bool,
    /// x-coordinate of Buggy.
    x: Option<f32>,
    /// y-coordinate of Buggy.
    y: Option<f32>,
}

#[allow(dead_code)]
impl BuggyState {
    /// Buggy constructor
    pub fn new(x: Option<f32>, y: Option<f32>) -> Self {
        BuggyState { enabled: true, x, y }
    }

    /// Set buggy position
    pub fn set_pos(&mut self, x: f32, y: f32) {
        self.x = Some(x);
        self.y = Some(y);
    }

    /// check if enabled
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// return x coordinate
    pub fn x(&self) -> Option<f32> {
        self.x
    }

    /// return y coordinate
    pub fn y(&self) -> Option<f32> {
        self.y
    }
}

/// Current Debug state of the app.
#[derive(Debug, Default)]
pub struct DebugState {
    /// State of the buggy node.
    pub buggy: Option<BuggyState>,
    /// Outlines for specific nodes.
    pub node_outlines: HashMap<String, harry_control_api::debug::DebugStatus>,
    enabled: bool,
    /// Loaded static UI elements from data.json.
    pub static_ui_elements: Vec<StaticUiElement>,
}

impl DebugState {
    /// Set debug outlines for nodes.
    pub fn set_node_outlines(
        &mut self,
        statuses: Vec<harry_control_api::debug::TelltaleDebugStatus>,
    ) {
        self.node_outlines.clear();
        for status in statuses {
            self.node_outlines.insert(status.node_id, status.status);
        }
    }

    /// Set buggy position
    pub fn set_buggy(&mut self, x: Option<f32>, y: Option<f32>) {
        if x.is_some() && y.is_some() {
            self.buggy = Some(BuggyState::new(x, y));
        }
    }

    /// Clear buggy
    pub fn clear_buggy(&mut self) {
        self.buggy = None;
    }

    /// Toggle debug mode
    pub fn toggle_debug(&mut self) {
        self.enabled = !self.enabled
    }

    /// Enable debug mode
    pub fn enable_debug(&mut self) {
        self.enabled = true;
    }

    /// Disable debug mode
    pub fn disable_debug(&mut self) {
        self.enabled = false;
    }

    /// Get Debug enabled state
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}
