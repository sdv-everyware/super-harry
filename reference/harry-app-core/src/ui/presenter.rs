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
use crate::state::actions::CustomActions;
use crate::state::app_state::{ActiveAlert, GuestState, State};
use crate::state::side_effects::CustomSideEffects;
use crate::ui::customizers::EgoCarScene;
use crate::ui::ivi_model::{
    ButtonState, DotsSequenceVariant, HeartbeatIndicatorVariant, HeatLevelVariant,
};
use crate::ui::model::{
    AnimationControl, CarViewVariant, ErrorDisplay, GearVariant, HarUIStyle, HeartbeatVariant,
    NotificationVariant, TextContentInt, UiModel, ViewModeVariant,
};

//TODO this will only show UTC time building out of Android.
//chrono::Local is gated behind a feature with a lot of deps
#[cfg(not(soong))]
use chrono::Local;
#[cfg(soong)]
use chrono::Utc;
use customizations::render_customizations::{NodePositionOverride, NodeSizeOverride};
use customizations::ImageContentData;
use har_platform_api::audio::v2::AudioBus;
use har_types::animation::AnimationName;
use harry::presentation::Presenter;
use harry::reducer::Actions;
use harry::ui_model::HarUiModel;
use harry_animation::animations::Animations;
use harry_animation::api::{AnimationMarker, Animator, RepeatType};
use harry_animation::smooth_animation::{Easing, SmoothAnimation};
use log::{debug, info};
use std::f32;
use std::time::{Duration, Instant};

const CAMERA_HEARTBEAT_TIMEOUT: Duration = Duration::new(0, 100_000_000);
const SPEED_SLIDER_TRACK_WIDTH: f32 = 420.0;
const VEHICLE_MAX_SPEED: f32 = 220.0;

// Implement any presentation related logic here. Examples:
// - converting, combining, overriding app state values for the UI
// - setting up converters
// - setting up animations (sync blinkers).
// This method should not block.

/// A presenter for the UI model.
pub struct UiModelPresenter;

impl Presenter<State, UiModel> for UiModelPresenter {
    fn present(model: &mut UiModel, state: &State) {
        model.background_layer = match state.instrument_cluster.state {
            GuestState::Running(_) => HeartbeatVariant::True,
            _ => HeartbeatVariant::False,
        };

        model.android_on = match state.guest.state {
            GuestState::Running(_) => HeartbeatVariant::True,
            _ => HeartbeatVariant::False,
        };

        // Helper closure that resolves per-node or global animation overrides for custom
        // SDV component transitions. If a specific node has an override in
        // `animation_overrides`, we use it; otherwise, if no per-node overrides are configured,
        // we fall back to any globally requested animation name.
        let resolve_override = |node_id: &str| -> Option<AnimationName> {
            state.settings.animation_overrides.get(node_id).cloned().or_else(|| {
                if state.settings.animation_overrides.is_empty() {
                    state.settings.animation_name.clone()
                } else {
                    None
                }
            })
        };

        let gear_variant = match state.vehicle.gear.as_str() {
            "P" => GearVariant::P,
            "R" => GearVariant::R,
            "N" => GearVariant::N,
            "D" => GearVariant::D,
            _ => GearVariant::P,
        };
        model.gear =
            AnimationControl { variant: gear_variant, animation_name: resolve_override("Prnd") };

        model.carview = match state.vehicle.gear.as_str() {
            "P" => CarViewVariant::Parked,
            "R" | "D" | "N" => CarViewVariant::Driving,
            _ => CarViewVariant::Parked,
        };

        // Update some fields that need logic other than copying fields.
        model.view_mode = match state.vehicle.charging {
            true => ViewModeVariant::Charging,
            false => {
                match state.vehicle.gear.as_str() {
                    "P" => ViewModeVariant::Normal,
                    "R" => match state.camera_preview.guest_info.state {
                        GuestState::Disconnected => {
                            let elapsed = state.camera_preview.last_update.elapsed();
                            if elapsed < CAMERA_HEARTBEAT_TIMEOUT {
                                // A new heartbeat message may not arrive between two or more
                                // consecutive  updates of the app's state. To filter out this
                                // potential glitch, an updated disconnected state will become
                                // effect when it lasts at least 100 ms (heuristically chosen).
                                debug!(
                                    "Guest camera was disconnected {:?} ago.",
                                    elapsed.as_millis()
                                );
                                ViewModeVariant::Normal
                            } else {
                                ViewModeVariant::Reverse
                            }
                        }
                        _ => {
                            debug!("A rear visibility is provided by another instance.");
                            ViewModeVariant::Normal
                        }
                    },
                    _ => ViewModeVariant::Normal,
                }
            }
        };

        // Redesign Cluster uses HARVariants to update current UI
        let variant = if state.vehicle.gear == "R" {
            match state.settings.ui_style {
                HarUIStyle::Modern => HarUIStyle::ModernCamera,
                HarUIStyle::Retro => HarUIStyle::RetroCamera,
                HarUIStyle::Compact => HarUIStyle::CompactCamera,
                HarUIStyle::Medium => HarUIStyle::MediumCamera,
                HarUIStyle::Thin => HarUIStyle::ThinCamera,
                HarUIStyle::Maps => HarUIStyle::MapsCamera,
                HarUIStyle::ModernADAS => HarUIStyle::ModernADAS,
                HarUIStyle::RetroADAS => HarUIStyle::RetroADAS,
                // Default to RetroCamera as Retro is default HAR style.
                _ => HarUIStyle::RetroCamera,
            }
        } else {
            state.settings.ui_style.clone()
        };

        model.har_ui_style = AnimationControl {
            variant: variant.clone(),
            animation_name: resolve_override("#HAR-UI"),
        };

        model.ego_car = if !state.ego_car.on_screen {
            EgoCarScene::Hidden
        } else if state.vehicle.speed == 0.0 {
            EgoCarScene::Standing
        } else {
            EgoCarScene::Driving
        };

        model.har_ui_wrapper_variant = state.settings.wrapper_variant.clone();

        for (display_id, size_override) in state.container_size.iter() {
            // only override the "resize root" which affects the main display with id=0.
            match display_id.get_raw_id() {
                1 => {
                    model.resize_har_stage = Some(NodeSizeOverride::new(
                        Some(size_override.width as _),
                        Some(size_override.height as _),
                    ))
                }
                2 => {} // Ignore resize for display 2 silently to avoid log spam
                _ => {
                    debug!("Not handling resize of display {display_id:?}");
                }
            }
        }

        model.temperature = state.vehicle.temperature.abs();

        #[cfg(soong)]
        let now = Utc::now();
        #[cfg(not(soong))]
        let now = Local::now();
        model.date = now.format("%A, %b %d").to_string();

        // We render the absolute value for speed.
        model.speed = state.vehicle.speed.abs();
        model.speed_gauge = state.vehicle.speed.abs();
        model.speed_needle = state.vehicle.speed.abs();

        let engine_rpm: f32 = state.vehicle.engine_rpm as _;
        model.speed_gauge_rpm = f32::max(0.0, engine_rpm) / 100.0; // Ensure RPM is not negative
        model.rpm = f32::max(0.0, engine_rpm) / 100.0;
        model.rpm_needle = f32::max(0.0, engine_rpm) / 100.0;

        // Set units on the customizers.
        model.customizers.speed_customizer.set_unit(state.settings.units.speed.clone());
        model.customizers.speed_gauge_customizer.set_unit(state.settings.units.speed.clone());
        model.customizers.temperature_customizer.set_unit(state.settings.units.temperature.clone());
        model
            .customizers
            .remaining_range_customizer
            .set_unit(state.settings.units.distance.clone());

        // Variable collection, Variable mode and Variable source selection from app state.
        model.design_tokens_and_variables.collection_name = Some(state.settings.theme.name());
        model.design_tokens_and_variables.variable_mode =
            state.settings.variable_mode.variable_mode();
        model.design_tokens_and_variables.variable_source =
            state.settings.variable_source.to_variable_source();
        model.design_tokens_and_variables.color_tokens = state.settings.color_tokens.clone();

        model.set_locale(&state.settings.locale);

        model.max_speed_displayed = state.vehicle.telltales.max_speed_displayed;
        model.max_speed = TextContentInt(state.vehicle.telltales.max_speed);
        model.speed_limit_displayed = true;
        model.speed_limit = TextContentInt(state.vehicle.telltales.speed_limit);

        model.telltales.low_tire_pressure = state.vehicle.telltales.low_tire_pressure.value();
        model.telltales.airbag = state.vehicle.telltales.airbag;
        model.telltales.abs = state.vehicle.telltales.abs;
        model.telltales.brake = state.vehicle.telltales.brake;
        model.telltales.traction = state.vehicle.telltales.traction;
        model.telltales.fog_lights = state.vehicle.telltales.fog_lights;
        model.telltales.park_lights = state.vehicle.telltales.park_lights;
        model.telltales.hibeam = state.vehicle.telltales.hibeam;
        model.telltales.lowbeam = state.vehicle.telltales.lowbeam;
        model.telltales.open_doors = state.vehicle.telltales.open_doors;
        model.telltales.open_trunk = state.vehicle.telltales.open_trunk;

        model.remaining_range = state.vehicle.ev_battery_level.remaining_range;
        model.battery_level = TextContentInt(state.vehicle.ev_battery_level.percentage);

        model.buggy = match state.settings.debug_state.is_enabled() {
            false => None,
            true => state
                .settings
                .debug_state
                .buggy
                .map(|buggy| NodePositionOverride::new(buggy.x(), buggy.y())),
        };
        model.buggy_visible =
            state.settings.debug_state.is_enabled() && state.settings.debug_state.buggy.is_some();

        model.debug_outlines =
            if state.settings.debug_state.is_enabled() && state.settings.show_sm_outlines {
                state.settings.debug_state.node_outlines.clone()
            } else {
                std::collections::HashMap::new()
            };

        if let Some(ref err_msg) = state.display_error {
            model.error_message_visible = ErrorDisplay::ErrorDisplayed;
            model.error_message = err_msg.clone();
        } else {
            model.error_message_visible = ErrorDisplay::ErrorNotDisplayed;
            model.error_message = String::new();
        }

        let now = Instant::now();
        if state.vehicle.telltales.emergency_light
            || (state.vehicle.telltales.turn_signal_left
                && state.vehicle.telltales.turn_signal_right)
        {
            // Only enable chimes for one of the blinkers to avoid duplicated playback
            UiModel::update_blinker_animation(
                now,
                state.vehicle.telltales.turn_signal_left,
                &mut model.telltales.turn_signal_left,
                &model.side_effects,
                /*play_chime:*/ true,
            );
            UiModel::update_blinker_animation(
                now,
                state.vehicle.telltales.turn_signal_right,
                &mut model.telltales.turn_signal_right,
                &model.side_effects,
                /*play_chime:*/ false,
            );
        } else {
            UiModel::update_blinker_animation(
                now,
                state.vehicle.telltales.turn_signal_left,
                &mut model.telltales.turn_signal_left,
                &model.side_effects,
                /*play_chime:*/ true,
            );
            UiModel::update_blinker_animation(
                now,
                state.vehicle.telltales.turn_signal_right,
                &mut model.telltales.turn_signal_right,
                &model.side_effects,
                /*play_chime:*/ true,
            );
        }

        if let GuestState::Disconnected = state.camera_preview.guest_info.state {
            if let Some(ref desc) = state.camera_preview.framebuffer {
                model.camera_preview_visible = true;
                model.camera_preview = ImageContentData {
                    id: desc.resource_token,
                    width: desc.width as u32,
                    height: desc.height as u32,
                }
            } else {
                model.camera_preview_visible = true;
            }
        } else {
            // Do not show the camera if IVI is connected, because it will show the camera.
            model.camera_preview_visible = false;
        };

        state.vehicle.telltales.seatbelt_sign.on_change(|seatbelt_on| {
            if state.vehicle.gear == "P" || !state.vehicle.telltales.seatbelt_sign.value() {
                // Start/stop animation
                let animate_to_value = if seatbelt_on { 1f32 } else { 0f32 };

                model.telltales.seatbelt_sign.animate_to(
                    now,
                    animate_to_value,
                    Animations::Smooth(SmoothAnimation::new(
                        Duration::from_millis(1900),
                        RepeatType::NoRepeat,
                        Easing::linear(),
                    )),
                );
            } else {
                Self::start_seatbelt_warning(model, now);
            }
        });

        model.telltales.seatbelt_sign.update(now).on_animation_marker(|marker| {
            if state.vehicle.gear != "P" {
                if let AnimationMarker::Repeat(num_repeat) = marker {
                    // Only play chime after the 1st fade to make it less annoying.
                    if num_repeat > 0 {
                        if let Err(err) = model.side_effects.send(CustomSideEffects::Chime(
                            AudioBus::Default,
                            AppAudioAsset::SeatbeltAlert,
                        )) {
                            debug!("Error playing seat belt chime: {:?}", err);
                        }
                    }
                }
            }
        });
        // TODO: b/340337539 Create node id for text, icon in figma and map it in the ui model.
        // TODO: b/340337539 Update the icon and set text on alerts.
        // TODO: b/340337539 Implement alerts for tire pressure, temperature..
        // TODO: b/340337539 Add fade in/out animation when the notification comes up/fades out.
        state.vehicle.current_alert.on_change(|active_alert| {
            if let Some(active_alert) = active_alert {
                // Find the right variant for this alert.
                model.notification.variant = if model.har_ui_style.variant == HarUIStyle::Thin
                    || model.har_ui_style.variant == HarUIStyle::ThinCamera
                {
                    NotificationVariant::None
                } else {
                    match active_alert {
                        ActiveAlert::LowTirePressure => NotificationVariant::Warning,
                    }
                };

                // Request to cancel it after a while.
                let alert_timeout_guard = state.timer.send_action_delayed(
                    || {
                        Actions::CustomAction(CustomActions::CancelAlert(
                            ActiveAlert::LowTirePressure,
                        ))
                    },
                    Duration::from_secs(5),
                );

                // Save the new guard so the request is not canceled immediately.
                // The old guard will go out of scope after returning from this block,
                // canceling any pending requests.
                let _previous_guard =
                    model.notification.pending_request.replace(alert_timeout_guard);
            } else {
                model.notification.variant = NotificationVariant::None;
            };
            info!("Updated notification. Variant={:?}", model.notification.variant);
        });

        // Update the IVI display
        let heartbeat_active = matches!(
            state.instrument_cluster.state,
            crate::state::app_state::GuestState::Running(_)
        );
        let debug_visible = state.settings.debug_menu_visible;

        use crate::ui::ivi_model::IviWelcomeUiVariant;
        model.ivi.stage.welcome_ui = match (heartbeat_active, debug_visible) {
            (true, true) => IviWelcomeUiVariant::AllActive,
            (true, false) => IviWelcomeUiVariant::HeartbeatOnly,
            (false, true) => IviWelcomeUiVariant::DebugOnly,
            (false, false) => IviWelcomeUiVariant::Default,
        };

        // Update on-screen debug menu buttons selections states (Radio Groups)
        use crate::state::app_state::DebugPanelTabSetting;
        use crate::state::app_state::HarryVariableMode;
        use crate::ui::ivi_model::DebugPanelTab;
        use crate::ui::ivi_model::ToggleButtonState;

        model.ivi.stage.debug_panel_tab = match state.settings.debug_panel_tab {
            DebugPanelTabSetting::Theme => DebugPanelTab::Theme,
            DebugPanelTabSetting::SafetyMonitor => DebugPanelTab::SafetyMonitor,
        };

        model.ivi.stage.debug_tab_theme_btn.state = match state.settings.debug_panel_tab {
            DebugPanelTabSetting::Theme => ToggleButtonState::OnDefault,
            _ => ToggleButtonState::OffDefault,
        };
        model.ivi.stage.debug_tab_sm_btn.state = match state.settings.debug_panel_tab {
            DebugPanelTabSetting::SafetyMonitor => ToggleButtonState::OnDefault,
            _ => ToggleButtonState::OffDefault,
        };

        model.ivi.stage.debug_enable_debug_mode_btn.state =
            if state.settings.debug_state.is_enabled() {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };

        model.ivi.stage.debug_telltales_temp_btn.state = if state.vehicle.telltales.engine_temp {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_doors_btn.state = if state.vehicle.telltales.open_doors {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_lowbeam_btn.state = if state.vehicle.telltales.lowbeam {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_hibeam_btn.state = if state.vehicle.telltales.hibeam {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_fog_lights_btn.state = if state.vehicle.telltales.fog_lights
        {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_park_lights_btn.state =
            if state.vehicle.telltales.park_lights {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.debug_telltales_traction_btn.state = if state.vehicle.telltales.traction {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_left_blinker_btn.state =
            if state.vehicle.telltales.turn_signal_left {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.debug_telltales_right_blinker_btn.state =
            if state.vehicle.telltales.turn_signal_right {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.debug_telltales_brake_btn.state = if state.vehicle.telltales.brake {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_abs_btn.state = if state.vehicle.telltales.abs {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_low_pressure_btn.state =
            if state.vehicle.telltales.low_tire_pressure.value() {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.debug_telltales_airbag_btn.state = if state.vehicle.telltales.airbag {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_trunk_btn.state = if state.vehicle.telltales.open_trunk {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_telltales_no_seatbelt_btn.state =
            if state.vehicle.telltales.seatbelt_sign.value() {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.debug_telltales_battery_btn.state =
            if state.vehicle.telltales.charging_failure {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.debug_telltales_range_btn.state = if state.vehicle.telltales.adas {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };

        model.ivi.stage.heartbeat_text = "Enable Heartbeat".to_string();
        model.ivi.stage.always_heartbeat_btn.state = if state.settings.always_heartbeat_enabled {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };

        model.ivi.stage.ignore_vehicle_data_btn.state = if state.settings.ignore_vehicle_data {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.debug_ignore_show_sm_outlines_btn.state =
            if !state.settings.show_sm_outlines {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.theme_light_btn.state = match state.settings.variable_mode {
            HarryVariableMode::Light => ToggleButtonState::OnDefault,
            _ => ToggleButtonState::OffDefault,
        };
        model.ivi.stage.theme_dark_btn.state = match state.settings.variable_mode {
            HarryVariableMode::Dark => ToggleButtonState::OnDefault,
            _ => ToggleButtonState::OffDefault,
        };

        model.ivi.stage.var_compact_btn.state = if state.settings.ui_style == HarUIStyle::Compact {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.var_thin_btn.state = if state.settings.ui_style == HarUIStyle::Thin {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.var_modern_btn.state = if state.settings.ui_style == HarUIStyle::Modern {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.var_retro_btn.state = if state.settings.ui_style == HarUIStyle::Retro {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.var_retroadas_btn.state =
            if state.settings.ui_style == HarUIStyle::RetroADAS {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.var_modernadas_btn.state =
            if state.settings.ui_style == HarUIStyle::ModernADAS {
                ToggleButtonState::OnDefault
            } else {
                ToggleButtonState::OffDefault
            };
        model.ivi.stage.prnd_p_btn.state = if state.vehicle.gear == "P" {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.prnd_r_btn.state = if state.vehicle.gear == "R" {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.prnd_n_btn.state = if state.vehicle.gear == "N" {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        model.ivi.stage.prnd_d_btn.state = if state.vehicle.gear == "D" {
            ToggleButtonState::OnDefault
        } else {
            ToggleButtonState::OffDefault
        };
        let speed_val = if state.vehicle.speed < 0.05 { 0.0 } else { state.vehicle.speed };
        model.ivi.stage.debug_controls_speed_value = format!("{:.0} mph", speed_val);

        let active_ratio = state.vehicle.speed / VEHICLE_MAX_SPEED;
        let target_x = active_ratio * SPEED_SLIDER_TRACK_WIDTH;

        model.ivi.stage.debug_controls_speed_knob =
            Some(NodePositionOverride::new(Some(target_x), None));

        model.ivi.stage.debug_controls_speed_progress = active_ratio * 100.0;

        if !heartbeat_active {
            model.ivi.stage.dots_sequence = match (state.welcome_animation_step / 4) % 3 {
                0 => DotsSequenceVariant::State1,
                1 => DotsSequenceVariant::State2,
                _ => DotsSequenceVariant::State3,
            };
            model.ivi.stage.heartbeat_indicator = HeartbeatIndicatorVariant::Off;
        } else {
            // Heartbeat is On.
            // It loops between On and Received variants based on animation step.
            model.ivi.stage.heartbeat_indicator = match state.welcome_animation_step % 2 {
                0 => HeartbeatIndicatorVariant::On,
                _ => HeartbeatIndicatorVariant::Received,
            };
        }

        if let Some(ref _err_msg) = state.display_error {
            model.ivi.stage.error_display = ErrorDisplay::ErrorDisplayed;
        } else {
            model.ivi.stage.error_display = ErrorDisplay::ErrorNotDisplayed;
        }

        model.ivi.stage.hvac_control.ac_button.state =
            match (state.vehicle.hvac.ac_on, state.vehicle.hvac.ac_pressed) {
                (true, true) => ToggleButtonState::OnPressed,
                (true, false) => ToggleButtonState::OnDefault,
                (false, true) => ToggleButtonState::OffPressed,
                (false, false) => ToggleButtonState::OffDefault,
            };

        model.ivi.stage.hvac_control.fan_button.state =
            match (state.vehicle.hvac.fan_on, state.vehicle.hvac.fan_pressed) {
                (true, true) => ToggleButtonState::OnPressed,
                (true, false) => ToggleButtonState::OnDefault,
                (false, true) => ToggleButtonState::OffPressed,
                (false, false) => ToggleButtonState::OffDefault,
            };

        model.ivi.stage.hvac_control.vent_defrost_button.state =
            match (state.vehicle.hvac.vent_defrost_on, state.vehicle.hvac.vent_defrost_pressed) {
                (true, true) => ToggleButtonState::OnPressed,
                (true, false) => ToggleButtonState::OnDefault,
                (false, true) => ToggleButtonState::OffPressed,
                (false, false) => ToggleButtonState::OffDefault,
            };

        model.ivi.stage.hvac_control.vent_face_button.state =
            match (state.vehicle.hvac.vent_face_on, state.vehicle.hvac.vent_face_pressed) {
                (true, true) => ToggleButtonState::OnPressed,
                (true, false) => ToggleButtonState::OnDefault,
                (false, true) => ToggleButtonState::OffPressed,
                (false, false) => ToggleButtonState::OffDefault,
            };

        model.ivi.stage.hvac_control.vent_feet_button.state =
            match (state.vehicle.hvac.vent_feet_on, state.vehicle.hvac.vent_feet_pressed) {
                (true, true) => ToggleButtonState::OnPressed,
                (true, false) => ToggleButtonState::OnDefault,
                (false, true) => ToggleButtonState::OffPressed,
                (false, false) => ToggleButtonState::OffDefault,
            };

        let left_seat_heat_on = state.vehicle.hvac.left_seat_heat_level > 0;
        model.ivi.stage.hvac_control.left_seat_heat_button.state =
            match (left_seat_heat_on, state.vehicle.hvac.left_seat_heat_pressed) {
                (true, true) => ToggleButtonState::OnPressed,
                (true, false) => ToggleButtonState::OnDefault,
                (false, true) => ToggleButtonState::OffPressed,
                (false, false) => ToggleButtonState::OffDefault,
            };

        let right_seat_heat_on = state.vehicle.hvac.right_seat_heat_level > 0;
        model.ivi.stage.hvac_control.right_seat_heat_button.state =
            match (right_seat_heat_on, state.vehicle.hvac.right_seat_heat_pressed) {
                (true, true) => ToggleButtonState::OnPressed,
                (true, false) => ToggleButtonState::OnDefault,
                (false, true) => ToggleButtonState::OffPressed,
                (false, false) => ToggleButtonState::OffDefault,
            };

        model.ivi.stage.hvac_control.left_seat_heat_level =
            match state.vehicle.hvac.left_seat_heat_level {
                1 => HeatLevelVariant::Level1,
                2 => HeatLevelVariant::Level2,
                3 => HeatLevelVariant::Level3,
                _ => HeatLevelVariant::Level0,
            };

        model.ivi.stage.hvac_control.decrease_left_temp.state =
            if state.vehicle.hvac.left_temp_minus_pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Default
            };
        model.ivi.stage.hvac_control.increase_left_temp.state =
            if state.vehicle.hvac.left_temp_plus_pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Default
            };
        model.ivi.stage.hvac_control.decrease_right_temp.state =
            if state.vehicle.hvac.right_temp_minus_pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Default
            };
        model.ivi.stage.hvac_control.increase_right_temp.state =
            if state.vehicle.hvac.right_temp_plus_pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Default
            };

        model.ivi.stage.hvac_control.left_temp_value = format!("{}", state.vehicle.hvac.left_temp);
        model.ivi.stage.hvac_control.right_temp_value =
            format!("{}", state.vehicle.hvac.right_temp);

        model.ivi.stage.hvac_control.right_seat_heat_level =
            match state.vehicle.hvac.right_seat_heat_level {
                1 => HeatLevelVariant::Level1,
                2 => HeatLevelVariant::Level2,
                3 => HeatLevelVariant::Level3,
                _ => HeatLevelVariant::Level0,
            };
    }
}

impl UiModelPresenter {
    fn start_seatbelt_warning(model: &mut UiModel, now: Instant) {
        model.telltales.seatbelt_sign.set_value(1f32);
        model.telltales.seatbelt_sign.animate_to(
            now,
            0f32,
            Animations::Smooth(SmoothAnimation::new(
                Duration::from_millis(800),
                RepeatType::LoopForever,
                Easing::linear(),
            )),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state::State;
    use crate::ui::model::UiModel;
    use customizations::ImageContentData;
    use har_types::animation::AnimationName;
    use harry_app_i18n::localized_content_provider::HarryLocalizedContentProvider;
    use std::collections::HashMap;
    use std::sync::{mpsc, Arc, Mutex};

    fn make_anim_name(s: &str) -> AnimationName {
        AnimationName::from(s)
    }

    #[test]
    fn the_scene_of_the_ego_car_asks_for_the_frames_it_needs() {
        use customizations::{Customizer, UpdatePolicy};

        let (tx_actions, _rx_actions) = mpsc::channel();
        let (tx_side_effects, _rx_side_effects) = mpsc::channel();
        let mut state = State::empty_state(
            crate::state::timer::DelayedActions::new(
                task_scheduler::TaskScheduler::default(),
                tx_actions,
            ),
            crate::test_log::TestLog::default(),
        );
        let mut model = UiModel::new(
            HashMap::new(),
            tx_side_effects,
            Arc::new(Mutex::new(HarryLocalizedContentProvider::default())),
            None,
            ImageContentData {
                id: har_types::resources::ResourceToken::new(1, 3),
                width: 10,
                height: 10,
            },
        );
        let mut policy = |on_screen: bool, speed: f32| {
            harry::reducer::reducer(&mut state, CustomActions::EgoCarOnScreen(on_screen));
            state.vehicle.speed = speed;
            UiModelPresenter::present(&mut model, &state);
            crate::ui::customizers::EgoCarCustomizer::default().format(model.ego_car).update_policy
        };

        assert_eq!(policy(true, 0.0), UpdatePolicy::UpdateInMillis(Duration::from_millis(33)));
        assert_eq!(policy(true, 30.0), UpdatePolicy::NextFrame);
        assert_eq!(policy(true, -3.0), UpdatePolicy::NextFrame);
        assert_eq!(policy(false, 0.0), UpdatePolicy::Finished);
        assert_eq!(policy(false, 30.0), UpdatePolicy::Finished);
    }

    #[test]
    fn test_cross_component_animation_override_no_contamination() {
        let (tx_actions, _rx_actions) = mpsc::channel();
        let (tx_side_effects, _rx_side_effects) = mpsc::channel();
        let mut state = State::empty_state(
            crate::state::timer::DelayedActions::new(
                task_scheduler::TaskScheduler::default(),
                tx_actions,
            ),
            crate::test_log::TestLog::default(),
        );
        let mut model = UiModel::new(
            HashMap::new(),
            tx_side_effects,
            Arc::new(Mutex::new(HarryLocalizedContentProvider::default())),
            None,
            ImageContentData {
                id: har_types::resources::ResourceToken::new(1, 3),
                width: 10,
                height: 10,
            },
        );

        // Simulate animation override intended for "Prnd"
        state
            .settings
            .animation_overrides
            .insert("Prnd".to_string(), make_anim_name("GearShiftAnim"));

        UiModelPresenter::present(&mut model, &state);

        assert_eq!(
            model.gear.animation_name,
            Some(make_anim_name("GearShiftAnim")),
            "Prnd node should receive intended animation override"
        );
        assert_eq!(
            model.har_ui_style.animation_name, None,
            "#HAR-UI node should NOT be contaminated by Prnd animation override (R4.4)"
        );

        // Simulate animation override intended for "#HAR-UI"
        state.settings.animation_overrides.clear();
        state
            .settings
            .animation_overrides
            .insert("#HAR-UI".to_string(), make_anim_name("ThemeTransitionAnim"));

        UiModelPresenter::present(&mut model, &state);

        assert_eq!(
            model.har_ui_style.animation_name,
            Some(make_anim_name("ThemeTransitionAnim")),
            "#HAR-UI node should receive intended animation override"
        );
        assert_eq!(
            model.gear.animation_name, None,
            "Prnd node should NOT be contaminated by #HAR-UI animation override (R4.4)"
        );
    }
}
