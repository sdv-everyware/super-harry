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
use crate::ui::model::{
    CarViewVariant, GearVariant, HarUIStyle, HeartbeatVariant, NotificationVariant, TextContentInt,
    UiModel, ViewModeVariant,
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
use harry::presentation::Presenter;
use harry::reducer::Actions;
use harry::ui_model::HarUiModel;
use harry_animation::animations::Animations;
use harry_animation::api::{AnimationMarker, Animator, RepeatType};
use harry_animation::smooth_animation::{Easing, SmoothAnimation};
use log::{debug, info, warn};
use std::f32;
use std::time::{Duration, Instant};

const CAMERA_HEARTBEAT_TIMEOUT: Duration = Duration::new(0, 100_000_000);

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

        model.gear = match state.vehicle.gear.as_str() {
            "P" => GearVariant::P,
            "R" => GearVariant::R,
            "N" => GearVariant::N,
            "D" => GearVariant::D,
            _ => GearVariant::P,
        };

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
        model.har_ui_style = if state.vehicle.gear == "R" {
            match state.settings.ui_style {
                HarUIStyle::Modern => HarUIStyle::ModernCamera,
                HarUIStyle::Retro => HarUIStyle::RetroCamera,
                HarUIStyle::Compact => HarUIStyle::CompactCamera,
                HarUIStyle::Medium => HarUIStyle::MediumCamera,
                HarUIStyle::Thin => HarUIStyle::ThinCamera,
                HarUIStyle::Maps => HarUIStyle::MapsCamera,
                // Default to RetroCamera as Retro is default HAR style.
                _ => HarUIStyle::RetroCamera,
            }
        } else {
            #[cfg(feature = "ego-car")]
            {
                match state.settings.ui_style {
                    HarUIStyle::Modern => HarUIStyle::ModernADAS,
                    HarUIStyle::Retro => HarUIStyle::RetroADAS,
                    _ => state.settings.ui_style.clone(),
                }
            }
            #[cfg(not(feature = "ego-car"))]
            {
                state.settings.ui_style.clone()
            }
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
                _ => {
                    warn!("Not handling resize of display {display_id:?}");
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

        model.set_locale(&state.settings.locale);

        model.max_speed_displayed = state.vehicle.telltales.max_speed_displayed;
        model.max_speed = TextContentInt(state.vehicle.telltales.max_speed);
        model.speed_limit_displayed = state.vehicle.telltales.speed_limit_displayed;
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

        model.debug_outlines = if state.settings.debug_state.is_enabled() {
            state.settings.debug_state.node_outlines.clone()
        } else {
            std::collections::HashMap::new()
        };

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
                            warn!("Error playing seat belt chime: {:?}", err);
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
                model.notification.variant = if model.har_ui_style == HarUIStyle::Thin
                    || model.har_ui_style == HarUIStyle::ThinCamera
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
