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
use crate::ui::model::{HarUIStyle, HarUIWrapperVariant};
use har_audio::stream_behaviors::{AudioStreamBehaviors, StreamEffects};

#[cfg(feature = "ego-car")]
use crate::state::ego_car::EgoCarState;
use crate::test_log::TestLog;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::camera::FrameBufferEventDesc;
use har_platform_api::commlib::api::{AndroidData, CommunicationData};
use har_platform_api::i18n::locale::Locale;
use har_platform_api::looper::DisplayId;
#[cfg(feature = "ego-car")]
use har_platform_api::vehicle_data::VehicleDataType;
use harry::side_effects::SideEffects;
use harry::state::{Remember, StateAction};
use harry_control_api::driver_ui::HeartbeatSource;
use harry_control_api::vehicle_data::{
    CurrentGearTopic, Gear, PublishVehicleDataRequest, Telltale, VehicleSpeedTopic,
};
use log::{debug, info, trace, warn};
use std::time::{Duration, Instant};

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
    /// Set debug outlines.
    SetDebugOutlines(harry_control_api::debug::SetDebugOutlinesRequest),
    /// Move the buggy icon.
    MoveBuggy(f32, f32),
    /// Updates the size of the container.
    ContainerSizeChanged(DisplayId, ContainerSize),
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

    fn set_charging_failure(&mut self, value: bool) {
        self.telltales.charging_failure = value;
    }

    fn set_oil_pressure(&mut self, value: bool) {
        self.telltales.oil_pressure = value;
    }
}

impl StateAction<State, CustomSideEffects> for CommunicationData<AndroidData> {
    fn apply(&self, state: &mut State, side_effects: &mut Vec<SideEffects<CustomSideEffects>>) {
        state.guest.state = match self.connected {
            true => GuestState::Running(GuestRunningState { /* ... */ }),
            false => {
                // If this isn't set here, it will never get set to disconnected
                // Since no heartbeat means no Android Data.
                state.instrument_cluster = state.guest.clone();
                GuestState::Disconnected
            }
        };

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
                                state.instrument_cluster = state.guest.clone();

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
                                        state.camera_preview.last_update = Instant::now();
                                        state.camera_preview.guest_info.state =
                                            GuestState::Disconnected;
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
                    if let Some(app_theme) = HarryAppTheme::from_string(&update_request.theme) {
                        match &app_theme {
                            // When we get theme name as LocalMaterialTheme or LocalCustomTheme we change the variable source to match it.
                            HarryAppTheme::LocalMaterialTheme | HarryAppTheme::LocalCustomTheme => {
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
                    state.settings.ui_style = match variant_switch.variant_spec.as_str() {
                        "Retro" => HarUIStyle::Retro,
                        "Modern" => HarUIStyle::Modern,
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
                    info!("Received new container configuration. Display ID: {}, Width: {}, Height: {}, DPI: {}",
                        container_configuration.display_id,
                        container_configuration.width,
                        container_configuration.height,
                        container_configuration.dpi);
                    // Update Cluster variants depending on the size configs from DriverUI
                    state.settings.ui_style = match container_configuration.width {
                        width if width < ClusterSize::Full.width() => HarUIStyle::Compact,
                        _ => HarUIStyle::Retro, // Default full Cluster
                    };
                    state.settings.wrapper_variant = match state.settings.ui_style {
                        HarUIStyle::Thin | HarUIStyle::ThinCamera => HarUIWrapperVariant::Thin,
                        _ => HarUIWrapperVariant::Full,
                    };
                    state.container_size.insert(
                        DisplayId::new(container_configuration.display_id),
                        ContainerSize {
                            width: container_configuration.width,
                            // Temporary 140 inset offset added because HAR renders over the top system bar of IVI
                            height: container_configuration.height + 140,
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
                state.camera_preview.guest_info.state = GuestState::Disconnected;
                state.camera_preview.last_update = Instant::now();
            }
        }
    }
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

#[cfg(feature = "ego-car")]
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
                TestLog::info(
                    &"GuestStateUpdateAction".to_string(),
                    guest_state,
                    "processed successfully",
                );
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
                        match telltale {
                            1 => {
                                CustomActions::toggle_remembered(
                                    &mut state.vehicle.telltales.seatbelt_sign,
                                );
                            }
                            2 => {
                                CustomActions::toggle_remembered(
                                    &mut state.vehicle.telltales.low_tire_pressure,
                                );
                                state.vehicle.update_low_tire_pressure_alert(
                                    state.vehicle.telltales.low_tire_pressure.value(),
                                );
                            }
                            3 => CustomActions::toggle(&mut state.vehicle.telltales.airbag),
                            4 => CustomActions::toggle(&mut state.vehicle.telltales.abs),
                            5 => CustomActions::toggle(&mut state.vehicle.telltales.brake),
                            6 => CustomActions::toggle(&mut state.vehicle.telltales.traction),
                            7 => CustomActions::toggle(&mut state.vehicle.telltales.fog_lights),
                            8 => CustomActions::toggle(&mut state.vehicle.telltales.park_lights),
                            9 => CustomActions::toggle(&mut state.vehicle.telltales.hibeam),
                            0 => CustomActions::toggle(&mut state.vehicle.telltales.lowbeam),
                            _ => {}
                        };
                    }
                }
            }
            CustomActions::CancelAlert(alert_type) => {
                // Remove the alert.
                state.vehicle.update_alerts(*alert_type, false);
            }
            CustomActions::ToggleTheme => {
                state.settings.theme = match state.settings.theme {
                    HarryAppTheme::MaterialTheme => HarryAppTheme::CustomTheme,
                    HarryAppTheme::CustomTheme => HarryAppTheme::LocalMaterialTheme,
                    HarryAppTheme::LocalMaterialTheme => HarryAppTheme::LocalCustomTheme,
                    HarryAppTheme::LocalCustomTheme => HarryAppTheme::MaterialTheme,
                };
                state.settings.variable_source = match state.settings.theme {
                    HarryAppTheme::LocalMaterialTheme | HarryAppTheme::LocalCustomTheme => {
                        VariableSourceSetting::Local
                    }
                    _ => VariableSourceSetting::Remote,
                };
                debug!("Changed App Theme to {:?}", state.settings.theme);
                debug!("Changed App Variable Source to {:?}", state.settings.variable_source);
                TestLog::info(
                    &"ToggleTheme".to_string(),
                    &state.settings.theme,
                    "processed successfully",
                );
            }
            CustomActions::ToggleVariableMode => {
                state.settings.variable_mode = match state.settings.variable_mode {
                    HarryVariableMode::Default => HarryVariableMode::Light,
                    HarryVariableMode::Light => HarryVariableMode::Dark,
                    HarryVariableMode::Dark => HarryVariableMode::Default,
                };
                debug!("Changed App Variable Mode to {:?}", state.settings.variable_mode);
                TestLog::info(
                    &"ToggleVariableMode".to_string(),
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
                TestLog::info(
                    &"ToggleVariableSource".to_string(),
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
                TestLog::info(
                    &"ToggleLocale".to_string(),
                    &state.settings.locale,
                    "processed successfully",
                );
            }
            CustomActions::ToggleDebugMode => {
                state.settings.debug_state.toggle_debug();

                info!("Toggled debug mode to {:?}", state.settings.debug_state.is_enabled());
            }

            CustomActions::MoveBuggy(buggy_x, buggy_y) => {
                state.settings.debug_state.set_buggy(Some(*buggy_x), Some(*buggy_y));
                info!("Moved buggy to ({:?},{:?}", buggy_x, buggy_y);
            }

            CustomActions::SetDebugOutlines(statuses) => {
                state.settings.debug_state.set_node_outlines(statuses.statuses.clone());
                trace!("Set debug outlines for {} nodes", statuses.statuses.len());
            }

            CustomActions::ContainerSizeChanged(display_id, size) => {
                state.container_size.insert(*display_id, *size);
                TestLog::info(
                    &"ContainerSizeChanged".to_string(),
                    &(*display_id, *size),
                    "processed successfully",
                );
            }
            CustomActions::ProcessVehicleDataUpdate(data) => {
                match data {
                    PublishVehicleDataRequest::VehicleSpeed(vehicle_speed) => {
                        match vehicle_speed.topic {
                            VehicleSpeedTopic::VehicleSpeed => {
                                state.vehicle.set_speed(vehicle_speed.speed.precise_speed);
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
                            }
                        }
                    }
                    PublishVehicleDataRequest::TirePressure(tire_pressure) => {
                        warn!("TirePressure update not handled: {tire_pressure:?}")
                    }
                    PublishVehicleDataRequest::EngineRpm(engine_rpm) => {
                        state.vehicle.set_engine_rpm(engine_rpm.rpm.rpm);
                    }
                }
                TestLog::vehicle_data_processed(data);
            }
        }
    }
}

impl CustomActions {
    fn toggle(b: &mut bool) {
        *b = !*b;
    }

    fn toggle_remembered(b: &mut Remember<bool>) {
        b.update(!b.value());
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
    fn updates_vehicle_state() {
        // Given
        let (tx, _rx) = channel();
        let mut state = State::empty_state(DelayedActions::new(TaskScheduler::default(), tx));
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
        let mut state = State::empty_state(DelayedActions::new(TaskScheduler::default(), tx));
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
}
