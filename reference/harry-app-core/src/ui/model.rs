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

#![allow(missing_docs)]

use crate::state::app_state::HarryAppTheme;
use customizations::render_customizations::{
    DisplayState, NodePositionOverride, NodeSizeOverride, RenderCustomization,
};
use derive_customizations::DesignDocument;
use derive_customizations::IntoVariantCustomizer;
use har_audio::stream_behaviors::AudioStreamBehaviors;
use har_audio::stream_behaviors::StreamEffects;
use har_platform_api::looper::DisplayId;
use har_platform_api::user_input::UserInputEvent;
use harry::design_tokens_and_variables::DesignTokensAndVariables;
use harry::design_tokens_and_variables::DesignTokensAndVariablesProvider;
use harry::ui_model::HarUiModel;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::sync::Mutex;

use crate::audio::assets::AppAudioAsset;
use crate::ui::customizers::AnimatedValueToOpacity;
use crate::ui::ivi_model::UserInputHandler;
use customizations::{DesignDocumentRoot, ImageContentData};
use har_platform_api::audio::v2::AudioBus;
use harry_animation::animated_value::AnimatedF32;
use harry_animation::animations::Animations;
use harry_animation::api::{AnimationMarker, Animator, RepeatType, StopType};
use harry_animation::key_frame_animation::{KeyFrame, KeyFrameAnimation};
use log::debug;
use std::time::{Duration, Instant};

use crate::state::side_effects::CustomSideEffects;
use crate::state::timer::DelayedActionRequest;
use crate::ui::customizers::*;
use har_platform_api::i18n::api::LocalizedContentProvider;
use har_platform_api::i18n::locale::Locale;
use harry_app_i18n::localized_content_provider::HarryLocalizedContentProvider;

use crate::ui::approx::{Approx, FollowCustomizer};

use crate::state::themes;
use harry::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use harry::design_tokens_and_variables::VariableSource;
use harry_control_api::debug::DebugStatus;

// An example for a custom type that has a customizer or implements Into<CustomizerOutput>.
#[derive(Clone, Debug, Default)]
pub struct TextContentInt(pub i32);

pub use customizations::{AnimationControl, AnimationControlCustomizer};

/// UI Model that represents a figma document.
#[derive(DesignDocument, Debug)]
#[DesignDocument(root)]
pub struct UiModel {
    /// The customizers for the UI model.
    pub customizers: UiModelCustomizers,
    /// The root provider for the UI model.
    pub root_provider: HashMap<DisplayId, String>,
    /// The side effects sender for the UI model.
    pub side_effects: Sender<CustomSideEffects>,
    /// The localized content provider for the UI model.
    pub localized_content_provider: Arc<Mutex<HarryLocalizedContentProvider>>,

    /// Design tokens and variables active for the current session.
    /// If no overrides are defined, defaults will be pulled from Figma design.
    pub design_tokens_and_variables: DesignTokensAndVariables,

    /// The node size override for the HAR stage.
    #[Design(node = "#HAR-stage", customizer = "DefaultSizeOverrideCustomizer")]
    pub resize_har_stage: Option<NodeSizeOverride>,

    /// The background layer.
    #[Design(node = "BackgroundLayer")]
    pub background_layer: HeartbeatVariant,

    /// Whether Android is on.
    #[Design(node = "#android")]
    pub android_on: HeartbeatVariant,

    /// The view mode.
    #[Design(node = "ViewModeHar")]
    pub view_mode: ViewModeVariant,

    /// The first panel.
    #[Design(node = "HarPanel1")]
    pub panel1: Panel1Variant,

    /// The second panel.
    #[Design(node = "HarPanel2")]
    pub panel2: Panel2Variant,

    /// The third panel.
    #[Design(node = "HarPanel3")]
    pub panel3: Panel3Variant,

    // New Cluster Redesign uses HARVariants to switch UI.
    /// The HAR UI style.
    #[Design(node = "#HAR-UI", customizer = "AnimationControlCustomizer")]
    pub har_ui_style: AnimationControl<HarUIStyle>,

    /// The HAR UI wrapper variant.
    #[Design(node = "#HAR-UI-Wrapper")]
    pub har_ui_wrapper_variant: HarUIWrapperVariant,

    /// The car view.
    #[Design(node = "CarView")]
    pub carview: CarViewVariant,

    /// The notification.
    #[Design(nested = true)]
    pub notification: Notification,

    /// The telltales.
    #[Design(nested = true)]
    pub telltales: UiTelltales,

    /// The gear.
    #[Design(node = "Prnd", customizer = "AnimationControlCustomizer")]
    pub gear: AnimationControl<GearVariant>,

    /// The speed.
    #[Design(node = "#driving/speed", customizer = "SpeedCustomizer")]
    pub speed: f32,
    /// The speed gauge.
    #[Design(node = "#driving/speedo-gauge", customizer = "SpeedMeterCustomizer", interactive)]
    pub speed_gauge: f32,
    /// The speed needle.
    #[Design(node = "#driving/needle", customizer = "SpeedMeterCustomizer")]
    pub speed_needle: f32,
    #[Design(node = "#driving/rpm", customizer = "SpeedCustomizer")]
    pub rpm: f32,
    /// The speed gauge RPM.
    #[Design(node = "#driving/speedo-gauge/rpm", customizer = "RpmApproximatorCustomizer")]
    pub speed_gauge_rpm: f32,
    /// The RPM needle.
    #[Design(node = "#driving/rpm-needle", customizer = "RpmApproximatorCustomizer")]
    pub rpm_needle: f32,
    /// Whether the speed limit is displayed.
    #[Design(node = "#driving/speed-limit-container")]
    pub speed_limit_displayed: bool,
    /// The speed limit.
    #[Design(node = "#driving/speed-limit")]
    pub speed_limit: TextContentInt,
    /// Whether the max speed is displayed.
    #[Design(node = "#driving/max-speed")]
    pub max_speed_displayed: bool,
    /// The max speed.
    #[Design(node = "#driving/max-speed/speed")]
    pub max_speed: TextContentInt,
    /// The temperature.
    #[Design(node = "#weather/temp", customizer = "TemperatureCustomizer")]
    pub temperature: f32,
    /// The date.
    #[Design(node = "#driving/date")]
    pub date: String,
    /// The camera preview image.
    #[Design(node = "#driving/camera")]
    pub camera_preview: ImageContentData,
    /// The camera preview.
    #[Design(node = "#driving/camera")]
    pub camera_preview_visible: bool,
    /// The remaining range.
    #[Design(node = "#range-remaining", customizer = "DistanceCustomizer")]
    pub remaining_range: f32,
    /// The battery level.
    #[Design(node = "#driving/battery-gauge")]
    pub battery_level: TextContentInt,
    /// The ego car.
    #[Design(node = "#cluster/ego-car", customizer = "EgoCarCustomizer")]
    pub ego_car: EgoCarScene,

    /// Parked placeholder visibility
    #[Design(node = "#cluster/Parked")]
    pub parked_placeholder_visible: bool,

    /// Driving placeholder visibility
    #[Design(node = "#cluster/Driving")]
    pub driving_placeholder_visible: bool,

    /// Whether the mode is visible.
    #[Design(node = "#Mode", interactive)]
    pub _mode_visible: (),
    #[Design(node = "#buggy", customizer = "DefaultPositionOverrideCustomizer")]
    pub buggy: Option<NodePositionOverride>,
    #[Design(node = "#buggy")]
    pub buggy_visible: bool,

    #[Design(node = "ErrorDisplay", interactive)]
    pub error_message_visible: ErrorDisplay,

    #[Design(node = "ErrorMessage")]
    pub error_message: String,

    #[Design(nested = true)]
    pub ivi: crate::ui::ivi_model::IviUiModel,

    /// The debug outlines.
    pub debug_outlines: HashMap<String, DebugStatus>,
}

/// A customizer for the RPM approximator.
pub type RpmApproximatorCustomizer = FollowCustomizer<f32, RpmApproximator, SpeedMeterCustomizer>;

/// Encapsulates all details we know about a notification.
#[derive(DesignDocument, Debug, Default)]
pub struct Notification {
    /// The customizers for the notification.
    pub customizers: NotificationCustomizers,
    /// The variant of the notification.
    #[Design(node = "Notification")]
    pub variant: NotificationVariant,
    /// Stores the token for a delayed request for this notification (timeout request).
    /// If the DelayedActionRequest object is dropped (explicitly or replaced), the pending request
    /// will be canceled.
    pub pending_request: Option<DelayedActionRequest>,
}

impl UiModel {
    /// Processes a user input event.
    pub fn process_user_input_event(
        &mut self,
        display_id: u32,
        event: UserInputEvent,
    ) -> Option<crate::state::actions::CustomActions> {
        if display_id == 1 {
            self.ivi.stage.hvac_control.process_user_input_event(event)
        } else {
            None
        }
    }

    /// Creates a new UI model.
    #[allow(dead_code)]
    pub fn new(
        display_root_map: HashMap<DisplayId, String>,
        side_effects: Sender<CustomSideEffects>,
        localized_content_provider: Arc<Mutex<HarryLocalizedContentProvider>>,
        root_size: Option<NodeSizeOverride>,
        camera_preview: ImageContentData,
    ) -> Self {
        UiModel {
            resize_har_stage: root_size,
            customizers: Default::default(),
            design_tokens_and_variables: DesignTokensAndVariables::default(),
            root_provider: display_root_map,
            background_layer: Default::default(),
            android_on: Default::default(),
            view_mode: Default::default(),
            panel1: Default::default(),
            panel2: Default::default(),
            panel3: Default::default(),
            har_ui_style: Default::default(),
            har_ui_wrapper_variant: Default::default(),
            carview: Default::default(),
            notification: Default::default(),
            temperature: Default::default(),
            date: Default::default(),
            telltales: UiTelltales::new(),
            gear: Default::default(),
            speed: Default::default(),
            speed_gauge: Default::default(),
            speed_needle: Default::default(),
            rpm: Default::default(),
            speed_gauge_rpm: Default::default(),
            rpm_needle: Default::default(),
            speed_limit_displayed: Default::default(),
            speed_limit: Default::default(),
            max_speed_displayed: Default::default(),
            max_speed: Default::default(),
            camera_preview,
            camera_preview_visible: false,
            remaining_range: Default::default(),
            battery_level: Default::default(),
            ego_car: EgoCarScene::Hidden,
            parked_placeholder_visible: false,
            driving_placeholder_visible: false,
            side_effects,
            localized_content_provider,
            _mode_visible: (),
            buggy: None,
            buggy_visible: false,
            debug_outlines: HashMap::new(),
            error_message_visible: ErrorDisplay::ErrorNotDisplayed,
            error_message: String::new(),
            ivi: Default::default(),
        }
    }

    /// Updates the blinker animation.
    pub fn update_blinker_animation(
        now: Instant,
        blinker_state: bool,
        animator: &mut AnimatedF32,
        side_effects: &Sender<CustomSideEffects>,
        play_chimes: bool,
    ) {
        animator
            .update(now)
            .on_complete(|| {
                debug!("Animation completed");
            })
            .on_nothing_running(|| {
                if blinker_state {
                    debug!("Starting new animation for blinker.");
                    let steps = vec![
                        KeyFrame::new(1f32, Duration::from_millis(400)),
                        KeyFrame::new(0f32, Duration::from_millis(400)),
                    ];
                    // Start blinking.
                    animator.animate_between(
                        now,
                        0f32,
                        1f32,
                        Animations::KeyFrame(KeyFrameAnimation::new(
                            steps,
                            RepeatType::LoopForever,
                        )),
                    );
                }
            })
            .on_animation_in_progress(|_| {
                if !blinker_state {
                    debug!("Stopping animation for blinker.");
                    animator.stop_animation(StopType::CompleteWithProgress(0f32));
                }
            })
            .on_animation_marker(|marker| {
                debug!("Running animation produced a marker: {:?}.", marker);
                let audio_asset = match marker {
                    AnimationMarker::Repeat(_num_repeat) => AppAudioAsset::TurnSignalOn,
                    AnimationMarker::KeyFrame(num_step) => {
                        if num_step % 2 == 0 {
                            AppAudioAsset::TurnSignalOn
                        } else {
                            AppAudioAsset::TurnSignalOff
                        }
                    }
                };

                if play_chimes {
                    let _ = side_effects.send(CustomSideEffects::ChimeWithBehaviors(
                        AudioBus::Default,
                        audio_asset,
                        AudioStreamBehaviors {
                            effects: StreamEffects {
                                fade_in: Some(Duration::from_millis(50)),
                                fade_out: Some(Duration::from_millis(50)),
                                ..StreamEffects::default()
                            },
                            ..AudioStreamBehaviors::default()
                        },
                    ));
                }
            });
    }
}

impl HarUiModel for UiModel {
    fn set_locale(&mut self, locale: &Locale) {
        let mut provider = self
            .localized_content_provider
            .lock()
            .expect("Failed to access localized content provider");
        provider.set_locale(locale);
    }

    fn get_localized_content_provider(&self) -> Arc<Mutex<dyn LocalizedContentProvider + Send>> {
        self.localized_content_provider.clone()
    }

    fn get_local_variable_collection(&self) -> Option<LocalVariableCollection> {
        if let VariableSource::Local = self.design_tokens_and_variables.variable_source {
            let mode_name = self.design_tokens_and_variables.variable_mode.name();
            let collection_name =
                self.design_tokens_and_variables.collection_name.as_deref().unwrap_or("");

            let mut local_collection = if mode_name == "Dark" {
                if collection_name == HarryAppTheme::LocalCustomTheme.name() {
                    themes::dark_theme_custom()
                } else {
                    themes::dark_theme()
                }
            } else if collection_name == HarryAppTheme::LocalCustomTheme.name() {
                themes::light_theme_custom()
            } else {
                themes::light_theme()
            };

            local_collection.update_from_map(&self.design_tokens_and_variables.color_tokens);
            Some(local_collection)
        } else {
            None
        }
    }

    fn apply_debug_outlines(&self, customizations: &mut RenderCustomizations) {
        use har_graphics_types::Color;

        for (node_id, status) in &self.debug_outlines {
            let color = match status {
                DebugStatus::Match => Some(Color::GREEN),          // Green
                DebugStatus::FalsePositive => Some(Color::YELLOW), // Yellow
                DebugStatus::Missing => Some(Color::RED),          // Red
                DebugStatus::Normal => None,
            };

            if let Some(color) = color {
                customizations.set_debug_outline(node_id.clone(), color);
            }
        }
    }
}

impl DesignDocumentRoot for UiModel {
    fn get_root_node(&self, display_id: u32) -> Option<String> {
        self.root_provider.get(&DisplayId::new(display_id)).cloned()
    }
}

impl DesignTokensAndVariablesProvider for UiModel {
    fn get_design_tokens_and_variables(&self) -> Option<&DesignTokensAndVariables> {
        Some(&self.design_tokens_and_variables)
    }
}

/// Represents the UI telltales.
#[derive(DesignDocument, Debug)]
pub struct UiTelltales {
    /// The customizers for the telltales.
    pub customizers: UiTelltalesCustomizers,

    /// The seatbelt sign.
    #[Design(node = "#telltale/no-seatbelt", customizer = "AnimatedValueToOpacity")]
    pub seatbelt_sign: AnimatedF32,
    /// The low tire pressure telltale.
    #[Design(node = "#telltale/low-tire-pressure")]
    pub low_tire_pressure: bool,
    /// The airbag telltale.
    #[Design(node = "#telltale/airbag")]
    pub airbag: bool,
    /// The ABS telltale.
    #[Design(node = "#telltale/abs")]
    pub abs: bool,
    /// The brake telltale.
    #[Design(node = "#telltale/brake")]
    pub brake: bool,
    /// The traction control telltale.
    #[Design(node = "#telltale/traction")]
    pub traction: bool,
    /// The fog lights telltale.
    #[Design(node = "#telltale/fog-lights")]
    pub fog_lights: bool,
    /// The park lights telltale.
    #[Design(node = "#telltale/park-lights")]
    pub park_lights: bool,
    /// The high beam telltale.
    #[Design(node = "#telltale/hi-beam")]
    pub hibeam: bool,
    /// The low beam telltale.
    #[Design(node = "#telltale/low-beam")]
    pub lowbeam: bool,
    /// The left turn signal.
    #[Design(node = "#telltale/left-blinker", customizer = "AnimatedValueToOpacity")]
    pub turn_signal_left: AnimatedF32,
    /// The right turn signal.
    #[Design(node = "#telltale/right-blinker", customizer = "AnimatedValueToOpacity")]
    pub turn_signal_right: AnimatedF32,
    /// The open doors telltale.
    #[Design(node = "#telltale/open-doors")]
    pub open_doors: bool,
    /// The open trunk telltale.
    #[Design(node = "#telltale/open-trunk")]
    pub open_trunk: bool,
}

impl Default for UiTelltales {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTelltales {
    /// Creates a new `UiTelltales`.
    pub fn new() -> Self {
        UiTelltales {
            customizers: Default::default(),
            seatbelt_sign: AnimatedF32::new(0f32),
            low_tire_pressure: Default::default(),
            airbag: Default::default(),
            abs: Default::default(),
            brake: Default::default(),
            traction: Default::default(),
            fog_lights: Default::default(),
            park_lights: Default::default(),
            hibeam: Default::default(),
            lowbeam: Default::default(),
            turn_signal_left: AnimatedF32::new(0f32),
            turn_signal_right: AnimatedF32::new(0f32),
            open_doors: Default::default(),
            open_trunk: Default::default(),
        }
    }
}

// The next 2 enums show how to map enum variants to customization variants.
/// Represents the gear variant.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum GearVariant {
    /// Park.
    #[default]
    #[DesignVariant(variant = "#driving/shift-state=P")]
    P,
    /// Reverse.
    #[DesignVariant(variant = "#driving/shift-state=R")]
    R,
    /// Neutral.
    #[DesignVariant(variant = "#driving/shift-state=N")]
    N,
    /// Drive.
    #[DesignVariant(variant = "#driving/shift-state=D")]
    D,
}

/// Represents the view mode variant.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum ViewModeVariant {
    /// Normal view mode.
    #[default]
    #[DesignVariant(variant = "#view-mode=normal")]
    Normal,
    /// Charging view mode.
    #[DesignVariant(variant = "#view-mode=charging")]
    Charging,
    /// Reverse view mode.
    #[DesignVariant(variant = "#view-mode=reverse")]
    Reverse,
    /// Sport view mode.
    #[DesignVariant(variant = "#view-mode=sport")]
    Sport,
}

/// Represents the car view variant.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum CarViewVariant {
    /// Parked car view.
    #[default]
    #[DesignVariant(variant = "#car-view=parked")]
    Parked,
    /// Driving car view.
    #[DesignVariant(variant = "#car-view=driving")]
    Driving,
}

/// Represents the variant for the first panel.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum Panel1Variant {
    /// The speedometer.
    #[default]
    #[DesignVariant(variant = "#panel-1=speedo, #heartbeat=*")]
    Speedo,
    /// The welcome screen.
    #[DesignVariant(variant = "#panel-1=welcome, #heartbeat=off")]
    Welcome,
    /// The navigation screen.
    #[DesignVariant(variant = "#panel-1=nav, #heartbeat=off")]
    Navigation,
    /// No panel.
    #[DesignVariant(variant = "#panel-1=*, #heartbeat=*")]
    None,
}

/// Represents the variant for the second panel.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum Panel2Variant {
    /// The navigation holder.
    #[DesignVariant(variant = "#panel-2=startroute, #heartbeat=off")]
    NavigationHolder,
    /// The power gauge.
    #[DesignVariant(variant = "#panel-2=power, #heartbeat=*")]
    PowerGauge,
    /// The media loading screen.
    #[DesignVariant(variant = "#panel-2=media, #heartbeat=off")]
    MediaLoading,
    /// No panel.
    #[default]
    #[DesignVariant(variant = "#panel-2=*, #heartbeat=*")]
    None,
}

/// Represents the variant for the third panel.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum Panel3Variant {
    /// The compass.
    #[default]
    #[DesignVariant(variant = "#panel-3=compass")]
    Compass,
    /// The speedometer.
    #[DesignVariant(variant = "#panel-3=speedo")]
    Speedo,
    /// No panel.
    #[DesignVariant(variant = "#panel-3=*")]
    None,
}

/// Represents the variant for a notification.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum NotificationVariant {
    /// No notification.
    #[default]
    #[DesignVariant(variant = "#driving/notification=none")]
    None,
    /// Wiper notification.
    #[DesignVariant(variant = "#driving/notification=wiper")]
    Wiper,
    /// Warning notification.
    #[DesignVariant(variant = "#driving/notification=warning")]
    Warning,
    /// Emergency notification.
    #[DesignVariant(variant = "#driving/notification=emergency")]
    Emergency,
    /// Autopilot notification.
    #[DesignVariant(variant = "#driving/notification=autopilot")]
    Autopilot,
}

/// Represents the heartbeat state.
#[derive(Clone, Debug, Default)]
pub enum HeartBeat {
    /// Disconnected.
    #[default]
    Disconnected,
    /// Connected.
    Connected,
}

/// Represents the heartbeat variant.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum HeartbeatVariant {
    /// On.
    #[default]
    #[DesignVariant(variant = "#heartbeat=on")]
    True,
    /// Off.
    #[DesignVariant(variant = "#heartbeat=off")]
    False,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum ErrorDisplay {
    #[DesignVariant(variant = "ErrorDisplayed=true")]
    ErrorDisplayed,
    #[default]
    #[DesignVariant(variant = "ErrorDisplayed=false")]
    ErrorNotDisplayed,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
#[allow(dead_code)]
enum PanelSize {
    #[default]
    #[DesignVariant(variant = "Size=Small")]
    Small,
    #[DesignVariant(variant = "Size=Medium")]
    Medium,
    #[DesignVariant(variant = "Size=Large")]
    Large,
    #[DesignVariant(variant = "Size=All")]
    All,
}

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
struct Panel<T> {
    size: PanelSize,
    content_variant: T,
}

#[derive(Debug, Default, Copy, Clone)]
#[allow(dead_code)]
struct PanelCustomizer;
impl<T: Into<CustomizerOutput>> Customizer<Panel<Option<T>>> for PanelCustomizer {
    fn format(&mut self, value: Panel<Option<T>>) -> CustomizerOutput {
        let size_output: CustomizerOutput = value.size.into();
        let customization = if let RenderCustomization::Variant(size_variant_string) =
            size_output.result
        {
            if let Some(content_variant) = value.content_variant {
                let content_output: CustomizerOutput = content_variant.into();
                if let RenderCustomization::Variant(content_variant_string) = content_output.result
                {
                    Some(CustomizerOutput::new_finished(RenderCustomization::Variant(format!(
                        "{}, {}",
                        content_variant_string, size_variant_string
                    ))))
                } else {
                    Some(CustomizerOutput::new_finished(RenderCustomization::Display(
                        DisplayState::Invisible,
                    )))
                }
            } else {
                Some(CustomizerOutput::new_finished(RenderCustomization::Display(
                    DisplayState::Invisible,
                )))
            }
        } else {
            None
        };
        customization.unwrap_or_else(|| {
            log::warn!("Cannot create variant string for panel.");
            CustomizerOutput::new_finished(RenderCustomization::Display(DisplayState::Invisible))
        })
    }
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
#[allow(dead_code)]
enum PanelVariant {
    #[default]
    #[DesignVariant(variant = "Type=Gauge")]
    Gauge,
    #[DesignVariant(variant = "Type=Media")]
    Media,
    #[DesignVariant(variant = "Type=Alert")]
    Alert,
    #[DesignVariant(variant = "Type=Camera")]
    Camera,
    #[DesignVariant(variant = "Type=ADAS")]
    ADAS,
    #[DesignVariant(variant = "Type=Bootup")]
    Bootup,
}

/// Represents the HAR UI wrapper variant.
#[derive(Clone, Debug, Default, PartialEq, Eq, IntoVariantCustomizer)]
pub enum HarUIWrapperVariant {
    /// Full variant.
    #[default]
    #[DesignVariant(variant = "#wrapper-variant=Full")]
    Full,
    /// Thin variant.
    #[DesignVariant(variant = "#wrapper-variant=Thin")]
    Thin,
}

/// Represents the HAR UI style.
#[derive(Clone, Debug, Default, PartialEq, Eq, IntoVariantCustomizer)]
pub enum HarUIStyle {
    /// Modern style.
    #[default]
    #[DesignVariant(variant = "#har-variant=Modern")]
    Modern,
    /// Modern camera style.
    #[DesignVariant(variant = "#har-variant=ModernCamera")]
    ModernCamera,
    /// Modern ADAS style.
    #[DesignVariant(variant = "#har-variant=ModernADAS")]
    ModernADAS,
    /// Retro style.
    #[DesignVariant(variant = "#har-variant=Retro")]
    Retro,
    /// Retro camera style.
    #[DesignVariant(variant = "#har-variant=RetroCamera")]
    RetroCamera,
    /// Retro ADAS style.
    #[DesignVariant(variant = "#har-variant=RetroADAS")]
    RetroADAS,
    /// Compact style.
    #[DesignVariant(variant = "#har-variant=Compact")]
    Compact,
    /// Compact camera style.
    #[DesignVariant(variant = "#har-variant=CompactCamera")]
    CompactCamera,
    /// Thin style.
    #[DesignVariant(variant = "#har-variant=Thin")]
    Thin,
    /// Thin camera style.
    #[DesignVariant(variant = "#har-variant=ThinCamera")]
    ThinCamera,
    /// Medium style.
    #[DesignVariant(variant = "#har-variant=Medium")]
    Medium,
    /// Medium camera style.
    #[DesignVariant(variant = "#har-variant=MediumCamera")]
    MediumCamera,
    /// FullSize Map variant for HAR
    #[DesignVariant(variant = "#har-variant=Maps")]
    Maps,
    /// Full Size Map with Camera variant for HAR
    #[DesignVariant(variant = "#har-variant=MapsCamera")]
    MapsCamera,
}

/// A specific approximation strategy for `f32` values, tailored for RPM display.
///
/// This struct implements the `Approx<f32>` trait to provide a smoothing algorithm
/// for RPM values, making gauge needles or digital readouts appear less jerky.
#[derive(Debug, Clone)]
pub struct RpmApproximator;

impl RpmApproximator {
    /// The decay constant determines how quickly the displayed value approaches the target value.
    const DECAY_CONSTANT: f32 = 2.9;
}

impl Approx<f32> for RpmApproximator {
    fn approximate(current: &f32, new: &f32, delta_time: Duration) -> f32 {
        let dt = delta_time.as_secs_f32();
        if dt <= 0.0 {
            return *current;
        }
        // Formula for exponential decay:
        // new_value = old_value + (target - old_value) * (1 - exp(-K * dt))
        // This makes the value approach the target asymptotically.
        current + (new - current) * (1.0 - (-Self::DECAY_CONSTANT * dt).exp())
    }

    fn eq(a: &f32, b: &f32) -> bool {
        (a - b).abs() < 0.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_types::resources::ResourceToken;

    const EPSILON: f32 = 0.0001;

    #[test]
    fn test_rpm_eq() {
        assert!(RpmApproximator::eq(&100.0, &100.05));
        assert!(!RpmApproximator::eq(&100.0, &100.15));
        assert!(RpmApproximator::eq(&100.0, &99.95));
        assert!(!RpmApproximator::eq(&100.0, &99.85));
    }

    #[test]
    fn test_rpm_approximate_zero_delta() {
        assert!(
            (RpmApproximator::approximate(&100.0, &200.0, Duration::ZERO) - 100.0).abs() < EPSILON
        );
    }

    #[test]
    fn test_rpm_approximate_moves_towards_target() {
        let current = 100.0;
        let target = 200.0;
        let dt = Duration::from_secs_f32(1.0 / 60.0);
        let approximated = RpmApproximator::approximate(&current, &target, dt);
        // With K = 2.9, dt = 1/60, factor = 1 - exp(-2.9/60) approx 0.047170
        // approximated = 100.0 + (200.0 - 100.0) * 0.047170 = 100.0 + 4.7170 = 104.7170
        assert!((approximated - 104.71838).abs() < EPSILON, "Value was {}", approximated);
        assert!(approximated > current && approximated < target);
    }

    #[test]
    fn test_rpm_approximate_at_target() {
        let val = 200.0;
        let dt = Duration::from_secs_f32(1.0 / 60.0);
        assert!((RpmApproximator::approximate(&val, &val, dt) - val).abs() < EPSILON);
    }

    #[test]
    fn test_get_local_variable_collection() {
        let mut model = UiModel::new(
            HashMap::new(),
            std::sync::mpsc::channel().0,
            Arc::new(Mutex::new(HarryLocalizedContentProvider::default())),
            None,
            ImageContentData { id: ResourceToken::new(1, 3), width: 10, height: 10 },
        );

        // Test case 1: VariableSource is Remote, should return None.
        model.design_tokens_and_variables.variable_source = VariableSource::Remote;
        assert!(model.get_local_variable_collection().is_none());

        // Test case 2: VariableSource is Local, mode is "Dark", collection is "custom-theme".
        model.design_tokens_and_variables.variable_source = VariableSource::Local;
        model.design_tokens_and_variables.variable_mode =
            harry::design_tokens_and_variables::VariableMode::named("Dark");
        model.design_tokens_and_variables.collection_name =
            Some(HarryAppTheme::LocalCustomTheme.name().to_string());
        assert_eq!(model.get_local_variable_collection(), Some(themes::dark_theme_custom()));

        // Test case 3: VariableSource is Local, mode is "Dark", collection is not "custom-theme".
        model.design_tokens_and_variables.collection_name = Some("other-theme".to_string());
        assert_eq!(model.get_local_variable_collection(), Some(themes::dark_theme()));

        // Test case 4: VariableSource is Local, mode is not "Dark", collection is "custom-theme".
        model.design_tokens_and_variables.variable_mode =
            harry::design_tokens_and_variables::VariableMode::named("Light");
        model.design_tokens_and_variables.collection_name =
            Some(HarryAppTheme::LocalCustomTheme.name().to_string());
        assert_eq!(model.get_local_variable_collection(), Some(themes::light_theme_custom()));

        // Test case 5: VariableSource is Local, mode is not "Dark", collection is not "custom-theme".
        model.design_tokens_and_variables.collection_name = Some("other-theme".to_string());
        assert_eq!(model.get_local_variable_collection(), Some(themes::light_theme()));
    }
}
