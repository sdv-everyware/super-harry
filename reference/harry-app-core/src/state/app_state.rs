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
use harry::design_tokens_and_variables::{VariableMode, VariableSource};
use harry::state::Remember;
use std::collections::{BTreeSet, HashMap};
use std::time::Instant;

use crate::state::actions::ContainerSize;
use crate::state::app_state::VehicleDoor::Locked;
#[cfg(feature = "ego-car")]
use crate::state::ego_car::EgoCarState;
use crate::state::timer::DelayedActions;
use har_platform_api::i18n::locale::Locale;
use har_platform_api::looper::DisplayId;

/// The top-level state for the application.
#[derive(Debug)]
pub struct State {
    /// The timer for delayed actions.
    pub timer: DelayedActions,
    /// The state of the vehicle.
    pub vehicle: VehicleState,
    /// The state of the guest.
    pub guest: GuestInfo,
    /// The settings state.
    pub settings: SettingsState,
    /// The camera preview state.
    pub camera_preview: CameraPreviewState,
    /// The instrument cluster state.
    pub instrument_cluster: GuestInfo,
    /// The ego car state.
    #[cfg(feature = "ego-car")]
    pub ego_car: EgoCarState,
    /// The container size.
    pub container_size: HashMap<DisplayId, ContainerSize>,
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
    /// Creates an empty state.
    pub fn empty_state(delayed_actions: DelayedActions) -> State {
        State {
            container_size: HashMap::new(),
            timer: delayed_actions,
            guest: GuestInfo { state: GuestState::Disconnected, uptime: 0 },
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
            },
            camera_preview: CameraPreviewState {
                framebuffer: None,
                guest_info: GuestInfo { state: GuestState::Disconnected, uptime: 0 },
                last_update: Instant::now(),
            },
            instrument_cluster: GuestInfo { state: GuestState::Disconnected, uptime: 0 },
            #[cfg(feature = "ego-car")]
            ego_car: Default::default(),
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
}
const HARRY_APP_MATERIAL_THEME_NAME: &str = "material-theme";
const HARRY_APP_CUSTOM_THEME_NAME: &str = "custom-theme";
const HARRY_APP_LOCAL_MATERIAL_THEME_NAME: &str = "local-material-theme";
const HARRY_APP_LOCAL_CUSTOM_THEME_NAME: &str = "local-custom-theme";
impl HarryAppTheme {
    /// Returns the name of the theme.
    pub fn name(&self) -> String {
        match self {
            HarryAppTheme::MaterialTheme => HARRY_APP_MATERIAL_THEME_NAME.to_string(),
            HarryAppTheme::CustomTheme => HARRY_APP_CUSTOM_THEME_NAME.to_string(),
            HarryAppTheme::LocalMaterialTheme => HARRY_APP_LOCAL_MATERIAL_THEME_NAME.to_string(),
            HarryAppTheme::LocalCustomTheme => HARRY_APP_LOCAL_CUSTOM_THEME_NAME.to_string(),
        }
    }

    /// Creates a theme from a string.
    pub fn from_string(theme: &str) -> Option<Self> {
        match theme {
            HARRY_APP_MATERIAL_THEME_NAME => Some(HarryAppTheme::MaterialTheme),
            HARRY_APP_CUSTOM_THEME_NAME => Some(HarryAppTheme::CustomTheme),
            HARRY_APP_LOCAL_MATERIAL_THEME_NAME => Some(HarryAppTheme::LocalMaterialTheme),
            HARRY_APP_LOCAL_CUSTOM_THEME_NAME => Some(HarryAppTheme::LocalCustomTheme),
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
#[derive(Clone, Debug, PartialEq)]
pub struct GuestStartingState {
    // ..
}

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
