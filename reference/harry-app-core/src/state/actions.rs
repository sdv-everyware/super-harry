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

use crate::audio::assets::AppAudioAsset;
use crate::state::actions::CustomActions::{GuestStateUpdateAction, ProcessFrameBufferAction};
use crate::state::app_state::HarryVariableMode;
use crate::state::app_state::{
    ActiveAlert, CameraPreviewState, ClusterSize, GuestRunningState, GuestState, State,
    VariableSourceSetting, VehicleState,
};
use crate::state::app_state::{HarryAppLocale, HarryAppTheme};
use crate::state::side_effects::CustomSideEffects;
use crate::ui::ivi_model::IviStage;
use crate::ui::model::{HarUIStyle, HarUIWrapperVariant};
use har_audio::stream_behaviors::{AudioStreamBehaviors, StreamEffects};

use crate::state::ego_car::EgoCarState;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::camera::FrameBufferEventDesc;
use har_platform_api::commlib::api::{AndroidData, CommunicationData};
use har_platform_api::i18n::locale::Locale;
use har_platform_api::looper::DisplayId;
use har_platform_api::vehicle_data::VehicleDataType;
use harry::side_effects::SideEffects;
use harry::state::{Remember, StateAction};
use harry_control_api::driver_ui::HeartbeatSource;
use harry_control_api::vehicle_data::{
    CurrentGearTopic, Gear, PublishVehicleDataRequest, RangeRemainingTopic, Telltale,
    VehicleSpeedTopic,
};
use log::{debug, info, trace, warn};
use std::time::{Duration, Instant};

fn toggle(b: &mut bool) {
    *b = !*b;
}

fn toggle_remembered(b: &mut Remember<bool>) {
    b.update(!b.value());
}

fn toggle_telltale_by_name(vehicle: &mut VehicleState, name: &str) {
    let clean_name = name.strip_prefix("telltale/").unwrap_or(name);
    match clean_name {
        "low-beam" => toggle(&mut vehicle.telltales.lowbeam),
        "no-seatbelt" => {
            toggle_remembered(&mut vehicle.telltales.seatbelt_sign);
        }
        "low-tire-pressure" => {
            toggle_remembered(&mut vehicle.telltales.low_tire_pressure);
            vehicle.update_low_tire_pressure_alert(vehicle.telltales.low_tire_pressure.value());
        }
        "airbag" => toggle(&mut vehicle.telltales.airbag),
        "abs" => toggle(&mut vehicle.telltales.abs),
        "brake" => toggle(&mut vehicle.telltales.brake),
        "traction" => toggle(&mut vehicle.telltales.traction),
        "fog-lights" => toggle(&mut vehicle.telltales.fog_lights),
        "park-lights" => toggle(&mut vehicle.telltales.park_lights),
        "hi-beam" => toggle(&mut vehicle.telltales.hibeam),
        "engine-temp" => toggle(&mut vehicle.telltales.engine_temp),
        "doors" => toggle(&mut vehicle.telltales.open_doors),
        "left-blinker" => toggle(&mut vehicle.telltales.turn_signal_left),
        "right-blinker" => toggle(&mut vehicle.telltales.turn_signal_right),
        "trunk" => toggle(&mut vehicle.telltales.open_trunk),
        "battery" => toggle(&mut vehicle.telltales.charging_failure),
        "range" => toggle(&mut vehicle.telltales.adas),
        _ => {}
    }
}

fn toggle_telltale_by_id(vehicle: &mut VehicleState, id: u32) {
    let name = match id {
        0 => "telltale/low-beam",
        1 => "telltale/no-seatbelt",
        2 => "telltale/low-tire-pressure",
        3 => "telltale/airbag",
        4 => "telltale/abs",
        5 => "telltale/brake",
        6 => "telltale/traction",
        7 => "telltale/fog-lights",
        8 => "telltale/park-lights",
        9 => "telltale/hi-beam",
        10 => "telltale/engine-temp",
        11 => "telltale/doors",
        12 => "telltale/left-blinker",
        13 => "telltale/right-blinker",
        14 => "telltale/trunk",
        15 => "telltale/battery",
        16 => "telltale/range",
        _ => return,
    };
    toggle_telltale_by_name(vehicle, name);
}

const CAMERA_HEARTBEAT_TIMEOUT: Duration = Duration::new(0, 100_000_000);

/// The application must define a series of `CustomActions` which describe the possible events which can change the state.
/// Each action will typically be associated with an application specific data struct to provide data to the StateAction implementation.
/// The application handles these actions in `StateAction<State, CustomSideEffects> for CustomActions`.
#[derive(Clone, Debug)]
pub enum CustomActions {
    /// The application received an update from the connected guest (Android) system.
    GuestStateUpdateAction(CommunicationData<AndroidData>),
    /// Actions to send during development
    DeveloperAction(DeveloperAction),
    /// The application received a new frame buffer for the camera preview.
    ProcessFrameBufferAction(FrameBufferEventDesc),
    /// The application received a vehicle data update.
    ProcessVehicleDataUpdate(PublishVehicleDataRequest),
    /// Cancels the alert indicator for a given alert.
    /// Note: This only hides the active alert message, does not fix the underlying cause (telltale).
    CancelAlert(ActiveAlert),
    /// Toggles which theme is active based on a pre-defined list of themes.
    ToggleTheme,
    /// Toggles between different Variable Modes (e.g. Light/Dark).
    ToggleVariableMode,
    /// Toggles between different Variable Sources (e.g. Local/Remote).
    ToggleVariableSource,
    /// Toggles through the available Locales.
    ToggleLocale,
    /// Toggles the debug mode.
    ToggleDebugMode,
    /// Direct change of active theme variable mode.
    ChangeThemeMode(String),
    /// Toggles the visibility of the on-screen debug overlay menu.
    ToggleDebugMenu,
    /// The scene of the ego car came on a display or left the last one.
    EgoCarOnScreen(bool),
    /// Directly changes the simulated vehicle speed value.
    ChangeSpeed(f32),
    /// Directly changes a component layout variant.
    ChangeVariant {
        /// The target layout node ID.
        node_id: String,
        /// The target variant spec.
        variant_spec: String,
    },
    /// Directly changes the simulated vehicle gear (PRND) state.
    ChangeGear(String),
    /// Toggles the UI design variant.
    ToggleUiVariant,
    /// Cycles the boot animation
    CycleWelcomeAnimation,
    /// Set debug outlines.
    SetDebugOutlines(harry_control_api::debug::SetDebugOutlinesRequest),
    /// Set whether to ignore incoming vehicle data.
    SetIgnoreVehicleData(bool),
    /// Toggles whether to ignore incoming vehicle data.
    ToggleIgnoreVehicleData,
    /// Toggles whether to show safety monitor outlines.
    ToggleShowSmOutlines,
    /// Toggles whether heartbeat override is enabled.
    ToggleAlwaysHeartbeat,
    /// Selects the active debug panel tab.
    SelectDebugTab(crate::state::app_state::DebugPanelTabSetting),
    /// Move the buggy icon.
    MoveBuggy {
        /// Target x coordinate
        x: Option<f32>,
        /// Target y coordinate
        y: Option<f32>,
        /// Target telltale name
        telltale: Option<String>,
    },
    /// Updates the size of the container.
    ContainerSizeChanged(DisplayId, ContainerSize),
    /// The application received a display initialization error.
    DisplayError(String),
    /// Dismisses the currently displayed initialization error.
    DismissError,
    /// HVAC control actions.
    HvacControl(HvacAction),
    /// Starts the 2-second heartbeat long press timer to toggle the debug menu.
    StartHeartbeatLongPress,
    /// Cancels the heartbeat long press timer.
    CancelHeartbeatLongPress,
    /// Starts the long press timer on a telltale button.
    StartTelltaleLongPress(String),
    /// Cancels the telltale long press timer.
    CancelTelltaleLongPress {
        /// The node ID of the button that was released.
        node_id: String,
    },
}

/// Represents all actions related to HVAC control.
#[derive(Clone, Debug, PartialEq)]
pub enum HvacAction {
    /// Toggles AC.
    ToggleAc,
    /// Toggles Fan.
    ToggleFan,
    /// Toggles Vent Defrost.
    ToggleVentDefrost,
    /// Toggles Vent Face.
    ToggleVentFace,
    /// Toggles Vent Feet.
    ToggleVentFeet,
    /// Cycles Left Seat Heat.
    CycleLeftSeatHeat,
    /// Cycles Right Seat Heat.
    CycleRightSeatHeat,
    /// Sets AC pressed state.
    SetAcPressed(bool),
    /// Sets Fan pressed state.
    SetFanPressed(bool),
    /// Sets Vent Defrost pressed state.
    SetVentDefrostPressed(bool),
    /// Sets Vent Face pressed state.
    SetVentFacePressed(bool),
    /// Sets Vent Feet pressed state.
    SetVentFeetPressed(bool),
    /// Sets Left Seat Heat pressed state.
    SetLeftSeatHeatPressed(bool),
    /// Sets Right Seat Heat pressed state.
    SetRightSeatHeatPressed(bool),
    /// Decreases Left Temp.
    DecreaseLeftTemp,
    /// Increases Left Temp.
    IncreaseLeftTemp,
    /// Decreases Right Temp.
    DecreaseRightTemp,
    /// Increases Right Temp.
    IncreaseRightTemp,
    /// Sets Left Temp Minus pressed state.
    SetLeftTempMinusPressed(bool),
    /// Sets Left Temp Plus pressed state.
    SetLeftTempPlusPressed(bool),
    /// Sets Right Temp Minus pressed state.
    SetRightTempMinusPressed(bool),
    /// Sets Right Temp Plus pressed state.
    SetRightTempPlusPressed(bool),
}

/// Represents the size of a container.
#[derive(Copy, Clone, Debug)]
pub struct ContainerSize {
    /// The width of the container.
    pub width: u32,
    /// The height of the container.
    pub height: u32,
}

/// Actions that can be dispatched during development.
#[derive(Clone, Debug)]
pub enum DeveloperAction {
    /// Adds a delta to the speed.
    AddSpeedDelta(f32),
    /// Toggles a blinker.
    ToggleBlinker(Blinker),
    /// Toggles a telltale.
    ToggleTelltale(u8),
}

/// Represents a blinker.
#[derive(Clone, Debug)]
pub enum Blinker {
    /// The left blinker.
    Left,
    /// The right blinker.
    Right,
    /// Both blinkers.
    Both,
}

impl VehicleState {
    fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
    }

    fn set_speed_limit(&mut self, speed_limit: i32) {
        self.telltales.speed_limit = speed_limit;
    }

    fn set_max_speed(&mut self, max_speed: i32) {
        self.telltales.max_speed = max_speed;
    }

    fn set_gear(&mut self, new_gear: String) {
        if self.gear != new_gear {
            // Force a change in the seatbelt sign so it can update its state/animations.
            self.telltales.seatbelt_sign.mark_changed();
            self.gear = new_gear;
        }
    }

    fn set_engine_rpm(&mut self, rpm: u32) {
        self.engine_rpm = rpm;
    }

    fn set_driver_seatbelt_alert(&mut self, value: bool) {
        self.telltales.set_driver_seatbelt_alert(value);
    }

    fn set_passenger_seatbelt_alert(&mut self, value: bool) {
        self.telltales.set_passenger_seatbelt_alert(value);
    }

    fn set_low_tire_pressure(&mut self, value: bool) {
        self.telltales.low_tire_pressure.update(value);
        self.update_low_tire_pressure_alert(value);
    }

    fn set_airbag(&mut self, value: bool) {
        self.telltales.airbag = value;
    }

    fn set_abs(&mut self, value: bool) {
        self.telltales.abs = value;
    }

    fn set_brake(&mut self, value: bool, side_effects: &mut Vec<SideEffects<CustomSideEffects>>) {
        self.telltales.brake = value;
        if value {
            side_effects.push(SideEffects::Custom(CustomSideEffects::ChimeWithBehaviors(
                AudioBus::Default,
                AppAudioAsset::Alert,
                AudioStreamBehaviors {
                    priority: 15,
                    effects: StreamEffects {
                        fade_in: Some(Duration::from_millis(50)),
                        fade_out: Some(Duration::from_millis(50)),
                        ..StreamEffects::default()
                    },
                    ..AudioStreamBehaviors::default()
                },
            )));
        }
    }

    fn set_traction(&mut self, value: bool) {
        self.telltales.traction = value;
    }

    fn set_fog_lights(&mut self, value: bool) {
        self.telltales.fog_lights = value;
    }

    fn set_park_lights(&mut self, value: bool) {
        self.telltales.park_lights = value;
    }

    fn set_hibeam(&mut self, value: bool) {
        self.telltales.hibeam = value;
    }

    fn set_lowbeam(&mut self, value: bool) {
        self.telltales.lowbeam = value;
    }

    fn set_turn_signal_left(&mut self, value: bool) {
        self.telltales.turn_signal_left = value;
    }

    fn set_turn_signal_right(&mut self, value: bool) {
        self.telltales.turn_signal_right = value;
    }

    fn set_adas(&mut self, value: bool) {
        self.telltales.adas = value;
    }

    fn set_max_speed_displayed(&mut self, value: bool) {
        self.telltales.max_speed_displayed = value;
    }

    fn set_speed_limit_displayed(&mut self, value: bool) {
        self.telltales.speed_limit_displayed = value;
    }

    fn set_open_doors(&mut self, value: bool) {
        self.telltales.open_doors = value;
    }

    fn set_open_trunk(&mut self, value: bool) {
        self.telltales.open_trunk = value;
    }

    fn set_charging_failure(&mut self, value: bool) {
        self.telltales.charging_failure = value;
    }

    fn set_oil_pressure(&mut self, value: bool) {
        self.telltales.oil_pressure = value;
    }
}

fn raw_source_to_display_id(source: i32) -> Option<u32> {
    if source == HeartbeatSource::SourceAndroid as i32 {
        Some(1) // Main Display
    } else if source == HeartbeatSource::SourceInstrumentCluster as i32 {
        Some(2) // Cluster Display
    } else {
        None // Other sources (e.g. Camera) don't map to a display for touch handover
    }
}

impl StateAction<State, CustomSideEffects> for CommunicationData<AndroidData> {
    fn apply(&self, state: &mut State, side_effects: &mut Vec<SideEffects<CustomSideEffects>>) {
        // Determine which display this event belongs to
        let display_id_opt = match &self.data {
            Some(AndroidData::Heartbeat(heartbeat)) => raw_source_to_display_id(heartbeat.source),
            _ => Some(1), // Default to Main for other messages
        };

        if let Some(display_id) = display_id_opt {
            let old_display_state =
                state.guest_states.get(&display_id).cloned().unwrap_or(GuestState::Disconnected);

            // If heartbeat override is enabled, incoming signals are treated as connected.
            // Also save the actual incoming state so we can restore it when override is toggled off.
            if state.settings.always_heartbeat_enabled {
                let actual_state = match self.connected {
                    true => GuestState::Running(GuestRunningState {}),
                    false => GuestState::Disconnected,
                };
                state.settings.actual_guest_states.insert(display_id, actual_state.clone());
                log::info!(
                    "[HeartbeatDebug] Override ACTIVE: Intercepted and saved actual display {} state as {:?}",
                    display_id,
                    actual_state
                );
            }

            let is_connected =
                if state.settings.always_heartbeat_enabled { true } else { self.connected };

            let new_display_state = match is_connected {
                true => GuestState::Running(GuestRunningState {}),
                false => GuestState::Disconnected,
            };

            if old_display_state != new_display_state {
                state.guest_states.insert(display_id, new_display_state.clone());

                // Maintain backward compatibility for legacy state.guest and state.instrument_cluster
                if display_id == 1 {
                    state.guest.state = new_display_state.clone();
                } else if display_id == 2 {
                    state.instrument_cluster.state = new_display_state.clone();
                }

                side_effects.push(SideEffects::Custom(
                    CustomSideEffects::PublishHostConsoleEvent {
                        display_id,
                        state: new_display_state,
                    },
                ));
            }

            // Legacy logic for instrument_cluster fallback (only for main display)
            // Only disconnect the instrument cluster if display 2 itself is not running.
            if display_id == 1 && !self.connected {
                if !matches!(state.guest_states.get(&2), Some(GuestState::Running(_))) {
                    state.instrument_cluster = state.guest.clone();
                }
            }
        }

        if let Some(data) = &self.data {
            match data {
                AndroidData::Heartbeat(heartbeat) => {
                    trace!(
                        "Android heartbeat uptime: {}, source: {}",
                        heartbeat.uptime,
                        heartbeat.source
                    );
                    state.guest.uptime = heartbeat.uptime;

                    match state.guest.state {
                        GuestState::Running(_) => {
                            if heartbeat.source == HeartbeatSource::SourceCameraService as i32 {
                                // Received a heartbeat message from the IVI camera service
                                // (camera guest).
                                if state.camera_preview.guest_info.state != state.guest.state {
                                    // A guest camera transited from GuestState::Disconnected to
                                    // GuestState::Running.
                                    state.camera_preview.last_update = Instant::now();
                                    state.camera_preview.guest_info.state =
                                        state.guest.state.clone();
                                } else {
                                    // A guest camera has stayed active since last heartbeat
                                    // message arrived.
                                    // We only need to update camera guest's uptime.
                                    state.camera_preview.guest_info.uptime =
                                        state.camera_preview.last_update.elapsed().as_nanos();
                                }
                            } else {
                                if heartbeat.source
                                    != HeartbeatSource::SourceInstrumentCluster as i32
                                {
                                    state.instrument_cluster = state.guest.clone();
                                } else {
                                    state.instrument_cluster.uptime = heartbeat.uptime;
                                }

                                if let GuestState::Running(_) =
                                    state.camera_preview.guest_info.state
                                {
                                    // Received a heartbeat message from other IVI services. We check
                                    // how much time is elapsed since the last heartbeat message from
                                    // camera guest and mark it as disconnected when it exceeds the
                                    // threshold.
                                    let elapsed = state.camera_preview.last_update.elapsed();
                                    if elapsed >= CAMERA_HEARTBEAT_TIMEOUT {
                                        // A timer expired.
                                        camera_disconnected(state);
                                    }
                                }
                            }
                        }
                        _ => {
                            state.instrument_cluster = state.guest.clone();
                            // We do not expect any heartbeat messages from a partner camera
                            // service when the IVI profile is not in GuestState::Running.
                        }
                    };
                }

                AndroidData::DocumentSwitch(document_switch, responder) => {
                    info!(
                        "Document swap requested. New document id: {:?}",
                        document_switch.document_id
                    );
                    side_effects.push(SideEffects::SwapDocument(
                        document_switch.clone(),
                        responder.clone(),
                    ));
                }

                AndroidData::DocumentUpdate(update_request, responder) => {
                    info!("Received updated document. Id: {}", &update_request.document_id);
                    side_effects.push(SideEffects::SaveAndLoadDocument(
                        update_request.clone(),
                        responder.clone(),
                    ));
                }

                AndroidData::DesignTokenUpdate(update_request) => {
                    info!("Received updated design tokens. {:?}", &update_request);
                    state.settings.color_tokens = update_request.color_tokens.clone();
                    if let Some(app_theme) = HarryAppTheme::from_string(&update_request.theme) {
                        match &app_theme {
                            // When we get theme name as LocalMaterialTheme,
                            // LocalCustomTheme or MaterialYou, we change the
                            // variable source to match it.
                            HarryAppTheme::LocalMaterialTheme
                            | HarryAppTheme::LocalCustomTheme
                            | HarryAppTheme::MaterialYou => {
                                state.settings.variable_source = VariableSourceSetting::Local;
                            }
                            _ => {
                                state.settings.variable_source = VariableSourceSetting::Remote;
                            }
                        }
                        state.settings.theme = app_theme;
                    } else {
                        warn!(
                            "Received invalid theme update \"{}\" does not exist",
                            &update_request.theme
                        )
                    }
                    if let Some(variable_mode) =
                        HarryVariableMode::from_string(&update_request.variable_mode)
                    {
                        state.settings.variable_mode = variable_mode;
                    } else {
                        warn!(
                            "Received invalid variable mode update \"{}\" does not exist",
                            &update_request.variable_mode
                        )
                    }
                }

                AndroidData::LocaleUpdate(update_request) => {
                    info!("Received updated locale. {:?}", &update_request);
                    state.settings.locale =
                        Locale::LocaleString(update_request.language_tag.clone());
                }

                AndroidData::VariantSwitch(variant_switch) => {
                    info!("Received variant switch. {:?}", &variant_switch);
                    state.settings.animation_name = variant_switch.animation_name.clone();
                    if let Some(ref anim) = variant_switch.animation_name {
                        state
                            .settings
                            .animation_overrides
                            .insert(variant_switch.node_id.clone(), anim.clone());
                    } else {
                        state.settings.animation_overrides.remove(&variant_switch.node_id);
                    }
                    state.settings.ui_style = match variant_switch.variant_spec.as_str() {
                        "Retro" => HarUIStyle::Retro,
                        "Modern" => HarUIStyle::Modern,
                        "RetroADAS" => HarUIStyle::RetroADAS,
                        "ModernADAS" => HarUIStyle::ModernADAS,
                        "Maps" => HarUIStyle::Maps,
                        "Compact" => HarUIStyle::Compact,
                        "Thin" => HarUIStyle::Thin,
                        _ => HarUIStyle::Retro, // Default Cluster
                    };
                    state.settings.wrapper_variant = match state.settings.ui_style {
                        HarUIStyle::Thin | HarUIStyle::ThinCamera => HarUIWrapperVariant::Thin,
                        _ => HarUIWrapperVariant::Full,
                    };
                }

                AndroidData::ContainerConfigurationChange(container_configuration) => {
                    info!(
                        "Received new container configuration. Display ID: {}, Width: {}, Height: {}, DPI: {}",
                        container_configuration.display_id,
                        container_configuration.width,
                        container_configuration.height,
                        container_configuration.dpi
                    );
                    // Update Cluster variants depending on the size configs from DriverUI
                    state.settings.ui_style = match container_configuration.width {
                        width if width < ClusterSize::Full.width() => HarUIStyle::Compact,
                        _ => HarUIStyle::Retro, // Default full Cluster
                    };
                    state.settings.wrapper_variant = match state.settings.ui_style {
                        HarUIStyle::Thin | HarUIStyle::ThinCamera => HarUIWrapperVariant::Thin,
                        _ => HarUIWrapperVariant::Full,
                    };
                    const DEFAULT_DPI: f32 = 160.0;
                    let scale_factor = container_configuration.dpi as f32 / DEFAULT_DPI;
                    state.container_size.insert(
                        DisplayId::new(container_configuration.display_id),
                        ContainerSize {
                            width: (container_configuration.width as f32 / scale_factor) as u32,
                            // Temporary 140 inset offset added because HAR renders over the top system bar of IVI
                            height: ((container_configuration.height + 140) as f32 / scale_factor)
                                as u32,
                        },
                    );
                }
            }
        };

        // For all updates other than the heartbeat message, we would calculate how much time has
        // elapesed since a guest camera became active and mark it as disconnected if we do not
        // receive any heartbeat message during last 100ms.
        if let GuestState::Running(_) = state.camera_preview.guest_info.state {
            if state.camera_preview.last_update.elapsed() >= CAMERA_HEARTBEAT_TIMEOUT {
                camera_disconnected(state);
            }
        }
    }
}

/// Marks the guest camera as disconnected.
///
/// The presenter shows our own camera when that has lasted for the timeout, so it is called again
/// then: no other frame may come by itself.
fn camera_disconnected(state: &mut State) {
    state.camera_preview.guest_info.state = GuestState::Disconnected;
    state.camera_preview.last_update = Instant::now();
    state.camera_preview.timeout_refresh = Some(
        state
            .timer
            .send_action_delayed(|| harry::reducer::Actions::Refresh, CAMERA_HEARTBEAT_TIMEOUT),
    );
}

impl StateAction<CameraPreviewState, CustomSideEffects> for FrameBufferEventDesc {
    fn apply(
        &self,
        camera_preview: &mut CameraPreviewState,
        _side_effects: &mut Vec<SideEffects<CustomSideEffects>>,
    ) {
        camera_preview.framebuffer = Some(self.clone());
    }
}

impl StateAction<EgoCarState, CustomSideEffects> for VehicleDataType {
    fn apply(
        &self,
        state: &mut EgoCarState,
        _side_effects: &mut Vec<SideEffects<CustomSideEffects>>, // TODO: what about here???
    ) {
        match &self {
            VehicleDataType::Bool(fragment) => match fragment.name.as_str() {
                "turn_signal_left" => {
                    state.driver_door_open = fragment.data;
                }
                _ => {
                    // NOOP.
                }
            },
            _ => {
                // NOOP.
            }
        }
    }
}

/// The application must implement the `StateAction` trait which defines the `apply` method.
/// This implementation defines the way in which all application specific `CustomActions` are applied to the overall application state.
/// State changes can be processed here or delegated to other structs implementing the same traits.
/// A state change should not ever do blocking operations but can produce side-effects which will be processed separately (typically on a separate thread).
impl StateAction<State, CustomSideEffects> for CustomActions {
    fn apply(&self, state: &mut State, side_effects: &mut Vec<SideEffects<CustomSideEffects>>) {
        match self {
            GuestStateUpdateAction(guest_state) => {
                guest_state.apply(state, side_effects);
                let connected = guest_state.connected;
                if state.test_log.is_enabled() {
                    state.test_log.info(
                        "GuestStateUpdateAction",
                        &format!("Connected: {connected}"),
                        "processed successfully",
                    );
                }
            }
            ProcessFrameBufferAction(framebuffer) => {
                if state.vehicle.gear == "R" {
                    framebuffer.apply(&mut state.camera_preview, side_effects);
                } else {
                    state.camera_preview.framebuffer = None;
                }
            }
            CustomActions::DeveloperAction(developer_action) => {
                match developer_action {
                    DeveloperAction::AddSpeedDelta(delta) => {
                        state.vehicle.speed += delta;
                    }
                    DeveloperAction::ToggleBlinker(blinker) => {
                        match blinker {
                            Blinker::Left => {
                                state.vehicle.telltales.turn_signal_left =
                                    !state.vehicle.telltales.turn_signal_left;
                                state.vehicle.telltales.turn_signal_right = false;
                            }
                            Blinker::Right => {
                                state.vehicle.telltales.turn_signal_right =
                                    !state.vehicle.telltales.turn_signal_right;
                                state.vehicle.telltales.turn_signal_left = false;
                            }
                            Blinker::Both => {
                                // using the left blinker as reference for simplicity
                                let new_state = !state.vehicle.telltales.turn_signal_left;
                                state.vehicle.telltales.turn_signal_left = new_state;
                                state.vehicle.telltales.turn_signal_right = new_state;
                            }
                        }
                    }
                    DeveloperAction::ToggleTelltale(telltale) => {
                        toggle_telltale_by_id(&mut state.vehicle, *telltale as u32);
                    }
                }
            }
            CustomActions::CancelAlert(alert_type) => {
                // Remove the alert.
                state.vehicle.update_alerts(*alert_type, false);
            }

            CustomActions::CycleWelcomeAnimation => {
                state.welcome_animation_step = (state.welcome_animation_step + 1) % 12; // increased modulo base for slower loops
                state.welcome_animation_timer = Some(state.timer.send_action_delayed(
                    || harry::reducer::Actions::CustomAction(CustomActions::CycleWelcomeAnimation),
                    Duration::from_millis(500),
                ));
            }
            CustomActions::ToggleTheme => {
                state.settings.theme = match state.settings.theme {
                    HarryAppTheme::MaterialTheme => HarryAppTheme::CustomTheme,
                    HarryAppTheme::CustomTheme => HarryAppTheme::LocalMaterialTheme,
                    HarryAppTheme::LocalMaterialTheme => HarryAppTheme::LocalCustomTheme,
                    HarryAppTheme::LocalCustomTheme => HarryAppTheme::MaterialYou,
                    HarryAppTheme::MaterialYou => HarryAppTheme::MaterialTheme,
                };
                state.settings.variable_source = match state.settings.theme {
                    HarryAppTheme::LocalMaterialTheme
                    | HarryAppTheme::LocalCustomTheme
                    | HarryAppTheme::MaterialYou => VariableSourceSetting::Local,
                    _ => VariableSourceSetting::Remote,
                };
                debug!("Changed App Theme to {:?}", state.settings.theme);
                debug!("Changed App Variable Source to {:?}", state.settings.variable_source);
                state.test_log.info("ToggleTheme", &state.settings.theme, "processed successfully");
            }
            CustomActions::ToggleVariableMode => {
                state.settings.variable_mode = match state.settings.variable_mode {
                    HarryVariableMode::Default => HarryVariableMode::Light,
                    HarryVariableMode::Light => HarryVariableMode::Dark,
                    HarryVariableMode::Dark => HarryVariableMode::Default,
                };
                debug!("Changed App Variable Mode to {:?}", state.settings.variable_mode);
                state.test_log.info(
                    "ToggleVariableMode",
                    &state.settings.variable_mode,
                    "processed successfully",
                );
            }
            CustomActions::ToggleVariableSource => {
                state.settings.variable_source = match state.settings.variable_source {
                    VariableSourceSetting::Local => VariableSourceSetting::Remote,
                    VariableSourceSetting::Remote => VariableSourceSetting::Local,
                };
                debug!("Changed App Variable Source to {:?}", state.settings.variable_source);
                state.test_log.info(
                    "ToggleVariableSource",
                    &state.settings.variable_source,
                    "processed successfully",
                );
            }
            CustomActions::ToggleLocale => {
                state.settings.locale = match HarryAppLocale::from_locale(&state.settings.locale) {
                    Some(HarryAppLocale::DesignDefault) => HarryAppLocale::English.locale(),
                    Some(HarryAppLocale::English) => HarryAppLocale::French.locale(),
                    Some(HarryAppLocale::French) => HarryAppLocale::CanadianFrench.locale(),
                    Some(HarryAppLocale::CanadianFrench) => HarryAppLocale::DesignDefault.locale(),
                    None => HarryAppLocale::DesignDefault.locale(),
                };
                info!("Changed App Locale to {:?}", state.settings.locale);
                state.test_log.info(
                    "ToggleLocale",
                    &state.settings.locale,
                    "processed successfully",
                );
            }
            CustomActions::ToggleDebugMode => {
                state.settings.debug_state.toggle_debug();

                info!("Toggled debug mode to {:?}", state.settings.debug_state.is_enabled());
            }
            CustomActions::ChangeThemeMode(mode) => {
                info!("Natively received theme mode switch request: {}", mode);
                use crate::state::app_state::HarryVariableMode;
                if let Some(var_mode) = HarryVariableMode::from_string(mode) {
                    state.settings.variable_mode = var_mode;
                }
            }
            CustomActions::EgoCarOnScreen(on_screen) => {
                state.ego_car.on_screen = *on_screen;
            }
            CustomActions::ChangeSpeed(speed) => {
                state.vehicle.speed = *speed;
                info!("Simulated speed updated natively to: {} km/h", speed);
            }
            CustomActions::ChangeGear(gear) => {
                state.vehicle.gear = gear.clone();
                info!("Simulated vehicle gear updated natively to: {}", gear);
            }
            CustomActions::ToggleDebugMenu => {
                state.settings.debug_menu_visible = !state.settings.debug_menu_visible;
                state.heartbeat_long_press_timer = None;
                info!("Toggled debug menu visibility to {}", state.settings.debug_menu_visible);
            }

            CustomActions::StartHeartbeatLongPress => {
                state.heartbeat_long_press_timer = Some(state.timer.send_action_delayed(
                    || harry::reducer::Actions::CustomAction(CustomActions::ToggleDebugMenu),
                    Duration::from_millis(1500),
                ));
                info!("Started 1.5-second heartbeat long press timer");
            }
            CustomActions::CancelHeartbeatLongPress => {
                if state.heartbeat_long_press_timer.is_some() {
                    state.heartbeat_long_press_timer = None;
                    info!("Cancelled heartbeat long press timer");
                }
            }
            CustomActions::StartTelltaleLongPress(name) => {
                let name_clone = name.clone();
                state.telltale_long_press_timer = Some(state.timer.send_action_delayed(
                    move || {
                        harry::reducer::Actions::CustomAction(CustomActions::MoveBuggy {
                            x: None,
                            y: None,
                            telltale: Some(name_clone.clone()),
                        })
                    },
                    Duration::from_millis(1000),
                ));
                info!("Started 1-second long press timer for telltale: {}", name);
            }
            CustomActions::CancelTelltaleLongPress { node_id } => {
                if state.telltale_long_press_timer.is_some() {
                    state.telltale_long_press_timer = None;
                    info!("Cancelled telltale long press timer (triggered tap)");
                    if let Some(name) = IviStage::telltale_name_from_node_id(node_id.as_str()) {
                        toggle_telltale_by_name(&mut state.vehicle, name);
                    }
                } else {
                    info!("Telltale long press completed, ignoring release");
                }
            }

            CustomActions::ChangeVariant { node_id, variant_spec } => {
                info!(
                    "Natively received variant switch. Node: {}, Spec: {}",
                    node_id, variant_spec
                );
                if node_id == "#HAR-UI" {
                    state.settings.ui_style = match variant_spec.as_str() {
                        "Retro" => HarUIStyle::Retro,
                        "Modern" => HarUIStyle::Modern,
                        "RetroADAS" => HarUIStyle::RetroADAS,
                        "ModernADAS" => HarUIStyle::ModernADAS,
                        "Compact" => HarUIStyle::Compact,
                        "Thin" => HarUIStyle::Thin,
                        _ => state.settings.ui_style.clone(),
                    };
                    state.settings.wrapper_variant = match state.settings.ui_style {
                        HarUIStyle::Thin | HarUIStyle::ThinCamera => HarUIWrapperVariant::Thin,
                        _ => HarUIWrapperVariant::Full,
                    };
                }
            }
            CustomActions::ToggleUiVariant => {
                state.settings.toggle_ui_style();

                info!("Toggled UI variant to {:?}", state.settings.ui_style);
            }

            CustomActions::SetIgnoreVehicleData(ignore) => {
                state.settings.ignore_vehicle_data = *ignore;
                log::info!("SetIgnoreVehicleData: {}", state.settings.ignore_vehicle_data);
            }

            CustomActions::ToggleIgnoreVehicleData => {
                state.settings.ignore_vehicle_data = !state.settings.ignore_vehicle_data;
                log::info!("ToggleIgnoreVehicleData: {}", state.settings.ignore_vehicle_data);
            }
            CustomActions::ToggleAlwaysHeartbeat => {
                state.settings.always_heartbeat_enabled = !state.settings.always_heartbeat_enabled;
                info!(
                    "[HeartbeatDebug] Toggled always_heartbeat_enabled to: {}",
                    state.settings.always_heartbeat_enabled
                );
                if state.settings.always_heartbeat_enabled {
                    info!("[HeartbeatDebug] Override ON: Forcefully setting guest and instrument_cluster states to Running");
                    use crate::state::app_state::{GuestRunningState, GuestState};

                    // Save current guest states before overriding
                    for display_id in [1u32, 2u32] {
                        let current_state = state
                            .guest_states
                            .get(&display_id)
                            .cloned()
                            .unwrap_or(GuestState::Disconnected);
                        state.settings.actual_guest_states.insert(display_id, current_state);
                    }

                    state.guest.state = GuestState::Running(GuestRunningState {});
                    state.instrument_cluster.state = GuestState::Running(GuestRunningState {});
                    for display_id in [1u32, 2u32] {
                        state
                            .guest_states
                            .insert(display_id, GuestState::Running(GuestRunningState {}));
                        side_effects.push(SideEffects::Custom(
                            crate::state::side_effects::CustomSideEffects::PublishHostConsoleEvent {
                                display_id,
                                state: GuestState::Running(GuestRunningState {}),
                            },
                        ));
                    }
                } else {
                    info!("[HeartbeatDebug] Override OFF: Restoring original signals from IVI/DriverUI: {:?}", state.settings.actual_guest_states);
                    use crate::state::app_state::GuestState;
                    for display_id in [1u32, 2u32] {
                        let restored_state = state
                            .settings
                            .actual_guest_states
                            .get(&display_id)
                            .cloned()
                            .unwrap_or(GuestState::Disconnected);
                        state.guest_states.insert(display_id, restored_state.clone());
                        if display_id == 1 {
                            state.guest.state = restored_state.clone();
                        } else if display_id == 2 {
                            state.instrument_cluster.state = restored_state.clone();
                        }
                        side_effects.push(SideEffects::Custom(
                            crate::state::side_effects::CustomSideEffects::PublishHostConsoleEvent {
                                display_id,
                                state: restored_state.clone(),
                            },
                        ));
                        info!(
                            "[HeartbeatDebug] Restored display {} to {:?}",
                            display_id, restored_state
                        );
                    }
                }
            }
            CustomActions::ToggleShowSmOutlines => {
                state.settings.show_sm_outlines = !state.settings.show_sm_outlines;
                log::info!("ToggleShowSmOutlines: {}", state.settings.show_sm_outlines);
            }
            CustomActions::SelectDebugTab(tab) => {
                state.settings.debug_panel_tab = tab.clone();
                log::info!("SelectDebugTab: {:?}", tab);
            }

            CustomActions::MoveBuggy { x, y, telltale } => {
                state.telltale_long_press_timer = None;
                if let Some(name) = telltale {
                    if let Some(element) =
                        state.settings.debug_state.static_ui_elements.iter().find(|e| {
                            &e.name == name
                                || e.name.strip_prefix("telltale/").unwrap_or(&e.name) == name
                        })
                    {
                        let buggy_width = 30.0;
                        let buggy_height = 30.0;
                        let cx = element.x as f32 + (element.width as f32 - buggy_width) / 2.0;
                        let cy = element.y as f32 + (element.height as f32 - buggy_height) / 2.0;
                        state.settings.debug_state.set_buggy(Some(cx), Some(cy));
                        state.settings.debug_state.enable_debug();
                        info!(
                            "Moved buggy to telltale {} at ({}, {}) and enabled debug",
                            name, cx, cy
                        );
                    } else {
                        warn!("Could not find telltale with name: {}", name);
                    }
                } else if (x.is_none() && y.is_none())
                    || x.is_some_and(|v| v < 0.0)
                    || y.is_some_and(|v| v < 0.0)
                {
                    state.settings.debug_state.clear_buggy();
                    state.settings.debug_state.disable_debug();
                    info!("Cleared buggy and disabled debug");
                } else {
                    state.settings.debug_state.set_buggy(*x, *y);
                    state.settings.debug_state.enable_debug();
                    info!("Moved buggy to ({:?},{:?}) and enabled debug", x, y);
                }
            }

            CustomActions::SetDebugOutlines(statuses) => {
                state.settings.debug_state.set_node_outlines(statuses.statuses.clone());
                trace!("Set debug outlines for {} nodes", statuses.statuses.len());
            }

            CustomActions::ContainerSizeChanged(display_id, size) => {
                state.container_size.insert(*display_id, *size);
                state.test_log.info(
                    "ContainerSizeChanged",
                    &(*display_id, *size),
                    "processed successfully",
                );
            }
            CustomActions::DisplayError(error_str) => {
                state.display_error = Some(error_str.clone());
            }
            CustomActions::DismissError => {
                state.display_error = None;
            }
            CustomActions::HvacControl(hvac_action) => match hvac_action {
                HvacAction::ToggleAc => {
                    log::info!(
                        "ToggleAc action received. Pressed: {}",
                        state.vehicle.hvac.ac_pressed
                    );
                    if state.vehicle.hvac.ac_pressed {
                        state.vehicle.hvac.ac_on = !state.vehicle.hvac.ac_on;
                    }
                    state.vehicle.hvac.ac_pressed = false;
                }
                HvacAction::ToggleFan => {
                    log::info!(
                        "ToggleFan action received. Pressed: {}",
                        state.vehicle.hvac.fan_pressed
                    );
                    if state.vehicle.hvac.fan_pressed {
                        state.vehicle.hvac.fan_on = !state.vehicle.hvac.fan_on;
                    }
                    state.vehicle.hvac.fan_pressed = false;
                }
                HvacAction::ToggleVentDefrost => {
                    log::info!(
                        "ToggleVentDefrost action received. Pressed: {}",
                        state.vehicle.hvac.vent_defrost_pressed
                    );
                    if state.vehicle.hvac.vent_defrost_pressed {
                        state.vehicle.hvac.vent_defrost_on = !state.vehicle.hvac.vent_defrost_on;
                    }
                    state.vehicle.hvac.vent_defrost_pressed = false;
                }
                HvacAction::ToggleVentFace => {
                    log::info!(
                        "ToggleVentFace action received. Pressed: {}",
                        state.vehicle.hvac.vent_face_pressed
                    );
                    if state.vehicle.hvac.vent_face_pressed {
                        state.vehicle.hvac.vent_face_on = !state.vehicle.hvac.vent_face_on;
                    }
                    state.vehicle.hvac.vent_face_pressed = false;
                }
                HvacAction::ToggleVentFeet => {
                    log::info!(
                        "ToggleVentFeet action received. Pressed: {}",
                        state.vehicle.hvac.vent_feet_pressed
                    );
                    if state.vehicle.hvac.vent_feet_pressed {
                        state.vehicle.hvac.vent_feet_on = !state.vehicle.hvac.vent_feet_on;
                    }
                    state.vehicle.hvac.vent_feet_pressed = false;
                }
                HvacAction::CycleLeftSeatHeat => {
                    log::info!(
                        "CycleLeftSeatHeat action received. Pressed: {}",
                        state.vehicle.hvac.left_seat_heat_pressed
                    );
                    if state.vehicle.hvac.left_seat_heat_pressed {
                        state.vehicle.hvac.left_seat_heat_level =
                            (state.vehicle.hvac.left_seat_heat_level + 1) % 4;
                    }
                    state.vehicle.hvac.left_seat_heat_pressed = false;
                }
                HvacAction::CycleRightSeatHeat => {
                    log::info!(
                        "CycleRightSeatHeat action received. Pressed: {}",
                        state.vehicle.hvac.right_seat_heat_pressed
                    );
                    if state.vehicle.hvac.right_seat_heat_pressed {
                        state.vehicle.hvac.right_seat_heat_level =
                            (state.vehicle.hvac.right_seat_heat_level + 1) % 4;
                    }
                    state.vehicle.hvac.right_seat_heat_pressed = false;
                }
                HvacAction::DecreaseLeftTemp => {
                    log::info!(
                        "DecreaseLeftTemp action received. Pressed: {}",
                        state.vehicle.hvac.left_temp_minus_pressed
                    );
                    if state.vehicle.hvac.left_temp_minus_pressed
                        && state.vehicle.hvac.left_temp > 60
                    {
                        state.vehicle.hvac.left_temp -= 1;
                    }
                    state.vehicle.hvac.left_temp_minus_pressed = false;
                }
                HvacAction::IncreaseLeftTemp => {
                    log::info!(
                        "IncreaseLeftTemp action received. Pressed: {}",
                        state.vehicle.hvac.left_temp_plus_pressed
                    );
                    if state.vehicle.hvac.left_temp_plus_pressed
                        && state.vehicle.hvac.left_temp < 85
                    {
                        state.vehicle.hvac.left_temp += 1;
                    }
                    state.vehicle.hvac.left_temp_plus_pressed = false;
                }
                HvacAction::DecreaseRightTemp => {
                    log::info!(
                        "DecreaseRightTemp action received. Pressed: {}",
                        state.vehicle.hvac.right_temp_minus_pressed
                    );
                    if state.vehicle.hvac.right_temp_minus_pressed
                        && state.vehicle.hvac.right_temp > 60
                    {
                        state.vehicle.hvac.right_temp -= 1;
                    }
                    state.vehicle.hvac.right_temp_minus_pressed = false;
                }
                HvacAction::IncreaseRightTemp => {
                    log::info!(
                        "IncreaseRightTemp action received. Pressed: {}",
                        state.vehicle.hvac.right_temp_plus_pressed
                    );
                    if state.vehicle.hvac.right_temp_plus_pressed
                        && state.vehicle.hvac.right_temp < 85
                    {
                        state.vehicle.hvac.right_temp += 1;
                    }
                    state.vehicle.hvac.right_temp_plus_pressed = false;
                }
                HvacAction::SetLeftTempMinusPressed(pressed) => {
                    state.vehicle.hvac.left_temp_minus_pressed = *pressed;
                }
                HvacAction::SetLeftTempPlusPressed(pressed) => {
                    state.vehicle.hvac.left_temp_plus_pressed = *pressed;
                }
                HvacAction::SetRightTempMinusPressed(pressed) => {
                    state.vehicle.hvac.right_temp_minus_pressed = *pressed;
                }
                HvacAction::SetRightTempPlusPressed(pressed) => {
                    state.vehicle.hvac.right_temp_plus_pressed = *pressed;
                }
                HvacAction::SetAcPressed(pressed) => {
                    log::info!("SetAcPressed: {}", pressed);
                    state.vehicle.hvac.ac_pressed = *pressed;
                }
                HvacAction::SetFanPressed(pressed) => {
                    log::info!("SetFanPressed: {}", pressed);
                    state.vehicle.hvac.fan_pressed = *pressed;
                }
                HvacAction::SetVentDefrostPressed(pressed) => {
                    log::info!("SetVentDefrostPressed: {}", pressed);
                    state.vehicle.hvac.vent_defrost_pressed = *pressed;
                }
                HvacAction::SetVentFacePressed(pressed) => {
                    log::info!("SetVentFacePressed: {}", pressed);
                    state.vehicle.hvac.vent_face_pressed = *pressed;
                }
                HvacAction::SetVentFeetPressed(pressed) => {
                    log::info!("SetVentFeetPressed: {}", pressed);
                    state.vehicle.hvac.vent_feet_pressed = *pressed;
                }
                HvacAction::SetLeftSeatHeatPressed(pressed) => {
                    log::info!("SetLeftSeatHeatPressed: {}", pressed);
                    state.vehicle.hvac.left_seat_heat_pressed = *pressed;
                }
                HvacAction::SetRightSeatHeatPressed(pressed) => {
                    log::info!("SetRightSeatHeatPressed: {}", pressed);
                    state.vehicle.hvac.right_seat_heat_pressed = *pressed;
                }
            },
            CustomActions::ProcessVehicleDataUpdate(data) => {
                if state.settings.ignore_vehicle_data {
                    return;
                }
                #[cfg(feature = "tracing")]
                let _span = tracing::info_span!("ProcessVehicleDataUpdate").entered();
                match data {
                    PublishVehicleDataRequest::VehicleSpeed(vehicle_speed) => {
                        match vehicle_speed.topic {
                            VehicleSpeedTopic::VehicleSpeed => {
                                state.vehicle.set_speed(vehicle_speed.speed.precise_speed);
                                side_effects.push(SideEffects::Custom(
                                    crate::state::side_effects::CustomSideEffects::UpdateEgoState(
                                        crate::state::side_effects::EgoStatePayload {
                                            speed: state.vehicle.speed,
                                            gear: state.vehicle.gear.clone(),
                                            open_doors: state.vehicle.telltales.open_doors,
                                            open_trunk: state.vehicle.telltales.open_trunk,
                                        },
                                    ),
                                ));
                            }
                            VehicleSpeedTopic::MaxSpeed => {
                                state.vehicle.set_max_speed(vehicle_speed.speed.speed as _);
                            }
                            VehicleSpeedTopic::Speedlimit => {
                                state.vehicle.set_speed_limit(vehicle_speed.speed.speed as _);
                            }
                        }
                    }
                    PublishVehicleDataRequest::TelltaleStatus(telltale_status) => {
                        let value = telltale_status.status.alert;
                        match telltale_status.topic {
                            Telltale::OilPressure => state.vehicle.set_oil_pressure(value),
                            Telltale::EngineTemp => {}  // Not used
                            Telltale::CheckEngine => {} // Not used
                            Telltale::ChargingFailure => state.vehicle.set_charging_failure(value),
                            Telltale::SeatbeltDriver => {
                                state.vehicle.set_driver_seatbelt_alert(value)
                            }
                            Telltale::SeatbeltPassenger => {
                                state.vehicle.set_passenger_seatbelt_alert(value)
                            }
                            Telltale::LowTirePressure => state.vehicle.set_low_tire_pressure(value),
                            Telltale::Airbag => state.vehicle.set_airbag(value),
                            Telltale::Abs => state.vehicle.set_abs(value),
                            Telltale::Brake => state.vehicle.set_brake(value, side_effects),
                            Telltale::Traction => state.vehicle.set_traction(value),
                            Telltale::FogLights => state.vehicle.set_fog_lights(value),
                            Telltale::ParkLights => state.vehicle.set_park_lights(value),
                            Telltale::Hibeam => state.vehicle.set_hibeam(value),
                            Telltale::Lowbeam => state.vehicle.set_lowbeam(value),
                            Telltale::TurnSignalLeft => state.vehicle.set_turn_signal_left(value),
                            Telltale::TurnSignalRight => state.vehicle.set_turn_signal_right(value),
                            Telltale::Adas => state.vehicle.set_adas(value),
                            Telltale::MaxSpeedDisplayed => {
                                state.vehicle.set_max_speed_displayed(value)
                            }
                            Telltale::SpeedLimitDisplayed => {
                                state.vehicle.set_speed_limit_displayed(value)
                            }
                            Telltale::EmergencyLight => {
                                state.vehicle.set_turn_signal_left(value);
                                state.vehicle.set_turn_signal_right(value);
                            }
                            Telltale::OpenDoors => {
                                state.vehicle.set_open_doors(value);
                                side_effects.push(SideEffects::Custom(
                                    crate::state::side_effects::CustomSideEffects::UpdateEgoState(
                                        crate::state::side_effects::EgoStatePayload {
                                            speed: state.vehicle.speed,
                                            gear: state.vehicle.gear.clone(),
                                            open_doors: state.vehicle.telltales.open_doors,
                                            open_trunk: state.vehicle.telltales.open_trunk,
                                        },
                                    ),
                                ));
                            }
                            Telltale::OpenTrunk => {
                                state.vehicle.set_open_trunk(value);
                                side_effects.push(SideEffects::Custom(
                                    crate::state::side_effects::CustomSideEffects::UpdateEgoState(
                                        crate::state::side_effects::EgoStatePayload {
                                            speed: state.vehicle.speed,
                                            gear: state.vehicle.gear.clone(),
                                            open_doors: state.vehicle.telltales.open_doors,
                                            open_trunk: state.vehicle.telltales.open_trunk,
                                        },
                                    ),
                                ));
                            }
                        }
                    }
                    PublishVehicleDataRequest::CurrentGear(current_gear) => {
                        match current_gear.topic {
                            CurrentGearTopic::Gear => {
                                let gear_str = match current_gear.gear.gear {
                                    Gear::P => "P",
                                    Gear::R => "R",
                                    Gear::N => "N",
                                    Gear::D => "D",
                                }
                                .to_string();
                                state.vehicle.set_gear(gear_str);
                                side_effects.push(SideEffects::Custom(
                                    crate::state::side_effects::CustomSideEffects::UpdateEgoState(
                                        crate::state::side_effects::EgoStatePayload {
                                            speed: state.vehicle.speed,
                                            gear: state.vehicle.gear.clone(),
                                            open_doors: state.vehicle.telltales.open_doors,
                                            open_trunk: state.vehicle.telltales.open_trunk,
                                        },
                                    ),
                                ));
                            }
                        }
                    }
                    PublishVehicleDataRequest::TirePressure(tire_pressure) => {
                        warn!("TirePressure update not handled: {tire_pressure:?}")
                    }
                    PublishVehicleDataRequest::AdasObjects(objects) => {
                        side_effects.push(SideEffects::Custom(
                            CustomSideEffects::UpdateAdasObjects(objects.objects.clone()),
                        ));
                    }
                    PublishVehicleDataRequest::AdasSplines(splines) => {
                        side_effects.push(SideEffects::Custom(
                            CustomSideEffects::UpdateAdasSplines(splines.splines.clone()),
                        ));
                    }
                    PublishVehicleDataRequest::AdasLaneSurfaces(surfaces) => {
                        side_effects.push(SideEffects::Custom(
                            CustomSideEffects::UpdateAdasLaneSurfaces(surfaces.surfaces.clone()),
                        ));
                    }
                    PublishVehicleDataRequest::AdasSystemState(sys_state) => {
                        side_effects.push(SideEffects::Custom(
                            CustomSideEffects::UpdateAdasSystemState(sys_state.state.clone()),
                        ));
                    }
                    PublishVehicleDataRequest::AdasParkingSensors(sensors) => {
                        side_effects.push(SideEffects::Custom(
                            CustomSideEffects::UpdateAdasParkingSensors(
                                sensors.front_sensors.clone(),
                                sensors.rear_sensors.clone(),
                            ),
                        ));
                    }
                    PublishVehicleDataRequest::EngineRpm(engine_rpm) => {
                        state.vehicle.set_engine_rpm(engine_rpm.rpm.rpm);
                    }
                    PublishVehicleDataRequest::RangeRemaining(range_remaining) => {
                        match range_remaining.topic {
                            RangeRemainingTopic::RangeRemaining => {
                                state.vehicle.ev_battery_level.remaining_range =
                                    range_remaining.status.remaining_range;
                            }
                        }
                    }
                }
                state.test_log.vehicle_data_processed(data);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::state::actions::CustomActions::{
        ProcessFrameBufferAction, ProcessVehicleDataUpdate,
    };
    use har_platform_api::camera::{CameraColorFormat, FrameBufferEventDesc, FrameBufferShared};

    use harry::reducer::reducer;

    use crate::state::app_state::State;
    use crate::state::timer::DelayedActions;
    use har_types::resources::ResourceToken;
    use harry_control_api::vehicle_data::{
        CurrentGear, CurrentGearTopic, Gear, PublishCurrentGear, PublishVehicleDataRequest,
        PublishVehicleSpeed, VehicleSpeed, VehicleSpeedTopic,
    };
    use std::sync::mpsc::channel;
    use std::sync::{Arc, RwLock};
    use std::time::{SystemTime, UNIX_EPOCH};
    use task_scheduler::TaskScheduler;

    #[test]
    fn the_presenter_is_called_when_the_timeout_of_a_lost_camera_is_over() {
        let (tx, rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );
        super::camera_disconnected(&mut state);
        let since = state.camera_preview.last_update;

        let action = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert!(matches!(action, harry::reducer::Actions::Refresh));
        assert!(since.elapsed() >= super::CAMERA_HEARTBEAT_TIMEOUT);
    }

    #[test]
    fn updates_vehicle_state() {
        // Given
        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );
        let speed: i32 = 123;
        assert!(matches!(state.vehicle.speed as i32, 0));

        let action = ProcessVehicleDataUpdate(PublishVehicleDataRequest::VehicleSpeed(
            PublishVehicleSpeed {
                topic: VehicleSpeedTopic::VehicleSpeed,
                speed: VehicleSpeed { speed: speed as _, precise_speed: speed as _ },
            },
        ));

        // when
        reducer(&mut state, action);

        // Then
        assert_eq!(state.vehicle.speed as i32, speed);
    }

    #[test]
    fn handles_camera_data() {
        // Given
        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );
        let data = vec![1, 2, 3, 4, 5];
        let locked_data = Arc::new(RwLock::new(data.clone()));
        let buffer_shared = FrameBufferShared::new(&locked_data);
        let framebuffer_action = ProcessFrameBufferAction(FrameBufferEventDesc {
            buffer_id: 100,
            width: 2,
            height: 2,
            stride: 2 * 4,
            format: CameraColorFormat::RGBA32,
            data: buffer_shared,
            timestamp: (SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as u64)
                .into(),
            resource_token: ResourceToken::new(0, 0),
            metadata: None,
        });

        let action_gear_park = PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
            topic: CurrentGearTopic::Gear,
            gear: CurrentGear { gear: Gear::P },
        });

        // When a gear is other than "R".
        reducer(&mut state, ProcessVehicleDataUpdate(action_gear_park));
        reducer(&mut state, framebuffer_action.clone());

        // Then
        if let Some(ref _data) = state.camera_preview.framebuffer {
            panic!("Data must not be available when gear is not R.");
        }

        // When a gear is "R".
        let action_gear_reverse = PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
            topic: CurrentGearTopic::Gear,
            gear: CurrentGear { gear: Gear::R },
        });
        reducer(&mut state, ProcessVehicleDataUpdate(action_gear_reverse));
        reducer(&mut state, framebuffer_action);

        // Then
        if let Some(ref v) = state.camera_preview.framebuffer {
            assert_eq!(data, *(v.data.read()));
        } else {
            panic!("Data must exist when gear is R");
        }
    }

    #[test]
    fn guest_state_transitions_trigger_publish_side_effect() {
        use crate::state::actions::CustomActions::GuestStateUpdateAction;
        use crate::state::app_state::{GuestRunningState, GuestState};
        use crate::state::side_effects::CustomSideEffects;
        use har_platform_api::commlib::api::CommunicationData;
        use harry::side_effects::SideEffects;
        use harry::state::StateAction;

        // Given
        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );

        // Initial state is Disconnected by default
        assert!(matches!(state.guest.state, GuestState::Disconnected));

        // 1. Transition to Running (connected: true)
        let action_connect =
            GuestStateUpdateAction(CommunicationData { connected: true, data: None });

        let mut side_effects = Vec::new();

        // When
        action_connect.apply(&mut state, &mut side_effects);

        // Then: Should trigger PublishHostConsoleEvent(Running)
        assert_eq!(side_effects.len(), 1);
        assert!(matches!(
            side_effects[0],
            SideEffects::Custom(CustomSideEffects::PublishHostConsoleEvent {
                display_id: 1,
                state: GuestState::Running(GuestRunningState {})
            })
        ));

        // 2. Call again with connected: true (no transition)
        let mut side_effects = Vec::new();
        action_connect.apply(&mut state, &mut side_effects);

        // Then: Should NOT trigger side effect
        assert_eq!(side_effects.len(), 0);

        // 3. Transition to Disconnected (connected: false)
        let action_disconnect =
            GuestStateUpdateAction(CommunicationData { connected: false, data: None });
        let mut side_effects = Vec::new();

        // When
        action_disconnect.apply(&mut state, &mut side_effects);

        // Then: Should trigger PublishHostConsoleEvent(Disconnected)
        assert_eq!(side_effects.len(), 1);
        assert!(matches!(
            side_effects[0],
            SideEffects::Custom(CustomSideEffects::PublishHostConsoleEvent {
                display_id: 1,
                state: GuestState::Disconnected
            })
        ));
    }

    #[test]
    fn multi_display_guest_state_transitions() {
        use crate::state::actions::CustomActions::GuestStateUpdateAction;
        use crate::state::app_state::{GuestRunningState, GuestState};
        use crate::state::side_effects::CustomSideEffects;
        use har_platform_api::commlib::api::{AndroidData, CommunicationData, HeartbeatData};
        use harry::side_effects::SideEffects;
        use harry::state::StateAction;
        use harry_control_api::driver_ui::HeartbeatSource;

        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );

        // 1. Cluster Display (SourceInstrumentCluster) transitions to Running
        let action_cluster_connect = GuestStateUpdateAction(CommunicationData {
            connected: true,
            data: Some(AndroidData::Heartbeat(HeartbeatData {
                uptime: 100,
                source: HeartbeatSource::SourceInstrumentCluster as i32,
            })),
        });
        let mut side_effects = Vec::new();
        action_cluster_connect.apply(&mut state, &mut side_effects);

        // Then: Should trigger PublishHostConsoleEvent(Running) for display_id: 2
        assert_eq!(side_effects.len(), 1);
        assert!(matches!(
            side_effects[0],
            SideEffects::Custom(CustomSideEffects::PublishHostConsoleEvent {
                display_id: 2,
                state: GuestState::Running(GuestRunningState {})
            })
        ));

        // 2. Camera Service (SourceCameraService) transitions (should be ignored for display events)
        let action_camera_connect = GuestStateUpdateAction(CommunicationData {
            connected: true,
            data: Some(AndroidData::Heartbeat(HeartbeatData {
                uptime: 100,
                source: HeartbeatSource::SourceCameraService as i32,
            })),
        });
        let mut side_effects = Vec::new();
        action_camera_connect.apply(&mut state, &mut side_effects);

        // Then: Should NOT trigger any side effects
        assert_eq!(side_effects.len(), 0);
    }

    #[test]
    fn test_move_buggy_clears_on_negative_or_none() {
        use crate::state::actions::CustomActions::MoveBuggy;
        use harry::state::StateAction;

        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );

        // Pre-enable debug and place buggy
        state.settings.debug_state.set_buggy(Some(100.0), Some(200.0));
        state.settings.debug_state.enable_debug();
        assert!(state.settings.debug_state.is_enabled());
        assert!(state.settings.debug_state.buggy.is_some());

        // 1. None coordinates and None telltale -> clears buggy and disables debug
        let mut side_effects = Vec::new();
        MoveBuggy { x: None, y: None, telltale: None }.apply(&mut state, &mut side_effects);
        assert!(!state.settings.debug_state.is_enabled());
        assert!(state.settings.debug_state.buggy.is_none());

        // Re-enable
        state.settings.debug_state.set_buggy(Some(100.0), Some(200.0));
        state.settings.debug_state.enable_debug();

        // 2. Negative X -> clears buggy and disables debug
        MoveBuggy { x: Some(-10.0), y: Some(50.0), telltale: None }
            .apply(&mut state, &mut side_effects);
        assert!(!state.settings.debug_state.is_enabled());
        assert!(state.settings.debug_state.buggy.is_none());

        // Re-enable
        state.settings.debug_state.set_buggy(Some(100.0), Some(200.0));
        state.settings.debug_state.enable_debug();

        // 3. Negative Y -> clears buggy and disables debug
        MoveBuggy { x: Some(50.0), y: Some(-5.0), telltale: None }
            .apply(&mut state, &mut side_effects);
        assert!(!state.settings.debug_state.is_enabled());
        assert!(state.settings.debug_state.buggy.is_none());

        // Re-enable
        state.settings.debug_state.set_buggy(Some(100.0), Some(200.0));
        state.settings.debug_state.enable_debug();

        // 4. Both negative -> clears buggy and disables debug
        MoveBuggy { x: Some(-1000.0), y: Some(-1000.0), telltale: None }
            .apply(&mut state, &mut side_effects);
        assert!(!state.settings.debug_state.is_enabled());
        assert!(state.settings.debug_state.buggy.is_none());
    }

    #[test]
    fn test_move_buggy_valid_coordinates() {
        use crate::state::actions::CustomActions::MoveBuggy;
        use harry::state::StateAction;

        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );

        let mut side_effects = Vec::new();

        // 1. Valid positive coordinates
        MoveBuggy { x: Some(150.0), y: Some(250.0), telltale: None }
            .apply(&mut state, &mut side_effects);
        assert!(state.settings.debug_state.is_enabled());
        let buggy = state.settings.debug_state.buggy.as_ref().unwrap();
        assert_eq!(buggy.x(), Some(150.0));
        assert_eq!(buggy.y(), Some(250.0));

        // 2. Zero coordinates (0.0 is not < 0.0)
        MoveBuggy { x: Some(0.0), y: Some(0.0), telltale: None }
            .apply(&mut state, &mut side_effects);
        assert!(state.settings.debug_state.is_enabled());
        let buggy = state.settings.debug_state.buggy.as_ref().unwrap();
        assert_eq!(buggy.x(), Some(0.0));
        assert_eq!(buggy.y(), Some(0.0));
    }

    #[test]
    fn test_move_buggy_by_telltale_name() {
        use crate::state::actions::CustomActions::MoveBuggy;
        use crate::state::app_state::StaticUiElement;
        use harry::state::StateAction;

        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );

        state.settings.debug_state.static_ui_elements = vec![
            StaticUiElement { name: "abs".to_string(), x: 100, y: 200, width: 50, height: 60 },
            StaticUiElement {
                name: "telltale/brake".to_string(),
                x: 300,
                y: 400,
                width: 40,
                height: 40,
            },
        ];

        let mut side_effects = Vec::new();

        // 1. Match exact name "abs"
        // Expected cx = 100 + (50 - 30) / 2 = 110.0
        // Expected cy = 200 + (60 - 30) / 2 = 215.0
        MoveBuggy { x: None, y: None, telltale: Some("abs".to_string()) }
            .apply(&mut state, &mut side_effects);
        assert!(state.settings.debug_state.is_enabled());
        let buggy = state.settings.debug_state.buggy.as_ref().unwrap();
        assert_eq!(buggy.x(), Some(110.0));
        assert_eq!(buggy.y(), Some(215.0));

        // 2. Match with strip_prefix ("brake" matches "telltale/brake")
        // Expected cx = 300 + (40 - 30) / 2 = 305.0
        // Expected cy = 400 + (40 - 30) / 2 = 405.0
        MoveBuggy { x: None, y: None, telltale: Some("brake".to_string()) }
            .apply(&mut state, &mut side_effects);
        assert!(state.settings.debug_state.is_enabled());
        let buggy = state.settings.debug_state.buggy.as_ref().unwrap();
        assert_eq!(buggy.x(), Some(305.0));
        assert_eq!(buggy.y(), Some(405.0));

        // 3. Match full name "telltale/brake"
        MoveBuggy { x: None, y: None, telltale: Some("telltale/brake".to_string()) }
            .apply(&mut state, &mut side_effects);
        assert!(state.settings.debug_state.is_enabled());
        let buggy = state.settings.debug_state.buggy.as_ref().unwrap();
        assert_eq!(buggy.x(), Some(305.0));
        assert_eq!(buggy.y(), Some(405.0));

        // 4. Non-matching telltale name -> warns and does not change buggy
        state.settings.debug_state.clear_buggy();
        state.settings.debug_state.disable_debug();
        MoveBuggy { x: None, y: None, telltale: Some("nonexistent".to_string()) }
            .apply(&mut state, &mut side_effects);
        assert!(!state.settings.debug_state.is_enabled());
        assert!(state.settings.debug_state.buggy.is_none());
    }

    #[test]
    fn test_set_debug_outlines() {
        use crate::state::actions::CustomActions::SetDebugOutlines;
        use harry::state::StateAction;
        use harry_control_api::debug::{DebugStatus, SetDebugOutlinesRequest, TelltaleDebugStatus};

        let (tx, _rx) = channel();
        let mut state = State::empty_state(
            DelayedActions::new(TaskScheduler::default(), tx),
            crate::test_log::TestLog::default(),
        );

        let mut side_effects = Vec::new();
        let action = SetDebugOutlines(SetDebugOutlinesRequest {
            statuses: vec![
                TelltaleDebugStatus { node_id: "#abs".to_string(), status: DebugStatus::Match },
                TelltaleDebugStatus {
                    node_id: "#brake".to_string(),
                    status: DebugStatus::FalsePositive,
                },
            ],
        });
        action.apply(&mut state, &mut side_effects);
        assert_eq!(state.settings.debug_state.node_outlines.get("#abs"), Some(&DebugStatus::Match));
        assert_eq!(
            state.settings.debug_state.node_outlines.get("#brake"),
            Some(&DebugStatus::FalsePositive)
        );
    }
}
