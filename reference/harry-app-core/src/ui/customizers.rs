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

use std::time::Duration;

use customizations::render_customizations::{DisplayState, RenderCustomization};
use customizations::Customizer;
use customizations::CustomizerOutput;

use crate::ui::model::{GearVariant, TextContentInt};

use crate::state::app_state::{DistanceUnit, TemperatureUnit};
use customizations::ExternalImageContent;
use harry_animation::animated_value::AnimatedF32;
use harry_animation::api::{Animator, UpdateRequest};
use log::trace;
// From<CustomType> for CustomizerOutput is generally recommended to use for custom types on the model.
// Customizer implementations can be used if the customizer needs to have an internal state
// that can be modified while the Customizer::format(&mut self, ..) function is running or from the
// reducer to update settings for a converter (mph/kph), but the same can be implemented with a
// custom type that includes the units and can be updated from the reducer.

/// A customizer for the animation name.
#[derive(Clone, Debug, Default)]
pub struct AnimationNameCustomizer;

use customizations::AnimationOverride;
use har_types::animation::AnimationName;

impl Customizer<Option<String>> for AnimationNameCustomizer {
    fn format(&mut self, value: Option<String>) -> CustomizerOutput {
        if let Some(name) = value {
            CustomizerOutput::new_finished(RenderCustomization::AnimationOverride(
                AnimationOverride::PlayNamed(AnimationName::from(name)),
            ))
        } else {
            CustomizerOutput::new_finished(RenderCustomization::AnimationOverride(
                AnimationOverride::PlayNamed(AnimationName::from("")),
            ))
        }
    }
}

/// A customizer for speed.
#[derive(Clone, Debug)]
pub struct SpeedCustomizer {
    unit: DistanceUnit,
}

impl SpeedCustomizer {
    /// Sets the unit for the speed.
    pub fn set_unit(&mut self, unit: DistanceUnit) {
        self.unit = unit;
    }
}

impl Default for SpeedCustomizer {
    fn default() -> Self {
        SpeedCustomizer { unit: DistanceUnit::Imperial }
    }
}

impl Customizer<f32> for SpeedCustomizer {
    // This example assumes we have everything in mph.
    fn format(&mut self, value: f32) -> CustomizerOutput {
        let speed_converted = match self.unit {
            DistanceUnit::Metric => value * 1.609344,
            DistanceUnit::Imperial => value,
            DistanceUnit::SomethingElse => value / 2f32,
        };
        // We don't need any update, unless we want speed display smoothing.
        // So we return the
        CustomizerOutput::new_finished(RenderCustomization::TextContent(format!(
            "{:.0}",
            speed_converted
        )))
    }
}

/// A customizer for the speed meter.
#[derive(Clone, Debug)]
pub struct SpeedMeterCustomizer {
    unit: DistanceUnit,
}

impl SpeedMeterCustomizer {
    /// Sets the unit for the speed meter.
    pub fn set_unit(&mut self, unit: DistanceUnit) {
        self.unit = unit;
    }
}

impl Default for SpeedMeterCustomizer {
    fn default() -> Self {
        SpeedMeterCustomizer { unit: DistanceUnit::Imperial }
    }
}

impl Customizer<f32> for SpeedMeterCustomizer {
    fn format(&mut self, value: f32) -> CustomizerOutput {
        // Based on Current Gauge UI with maxima of 160 mph.
        // Assume the meter displays up to 160 mph (257 kph), convert the
        // value to a percent for the meter to display.
        let meter_value = match self.unit {
            DistanceUnit::Metric => value / 257.0 * 100.0,
            DistanceUnit::Imperial => value / 160.0 * 100.0,
            DistanceUnit::SomethingElse => value / 70.0 * 100.0,
        };
        CustomizerOutput::new_finished(RenderCustomization::MeterValue(
            meter_value.clamp(0.0, 100.0),
        ))
    }
}

/// A customizer for distance.
#[derive(Clone, Debug)]
pub struct DistanceCustomizer {
    unit: DistanceUnit,
}

impl DistanceCustomizer {
    /// Sets the unit for the distance.
    #[allow(dead_code)]
    pub fn set_unit(&mut self, unit: DistanceUnit) {
        self.unit = unit;
    }
}

impl Default for DistanceCustomizer {
    fn default() -> Self {
        DistanceCustomizer { unit: DistanceUnit::Imperial }
    }
}

impl Customizer<f32> for DistanceCustomizer {
    // This example assumes we have everything in mph.
    fn format(&mut self, value: f32) -> CustomizerOutput {
        let distance_converted = match self.unit {
            DistanceUnit::Metric => value * 1.609344,
            DistanceUnit::Imperial => value,
            DistanceUnit::SomethingElse => value / 2.0,
        };

        let unit_str = match self.unit {
            DistanceUnit::Metric => "KM",
            DistanceUnit::Imperial => "MI",
            _ => "MI",
        };

        CustomizerOutput::new_finished(RenderCustomization::TextContent(format!(
            "{:.0} {}",
            distance_converted, unit_str
        )))
    }
}

/// A customizer for temperature.
#[derive(Clone, Debug)]
pub struct TemperatureCustomizer {
    unit: TemperatureUnit,
}

impl TemperatureCustomizer {
    /// Sets the unit for the temperature.
    #[allow(dead_code)]
    pub fn set_unit(&mut self, unit: TemperatureUnit) {
        self.unit = unit;
    }
}

impl Default for TemperatureCustomizer {
    fn default() -> Self {
        TemperatureCustomizer { unit: TemperatureUnit::F }
    }
}

impl Customizer<f32> for TemperatureCustomizer {
    // This example assumes we have everything in Fahrenheit.
    fn format(&mut self, value: f32) -> CustomizerOutput {
        let temp_converted = match self.unit {
            TemperatureUnit::F => value,
            TemperatureUnit::C => (value - 32.0) * 5.0 / 9.0,
        };

        let temp_unit = match self.unit {
            TemperatureUnit::F => "F",
            TemperatureUnit::C => "C",
        };

        let temp_with_unit = format!("{}°{}", temp_converted.abs(), temp_unit);
        CustomizerOutput::new_finished(RenderCustomization::TextContent(temp_with_unit))
    }
}

impl From<GearVariant> for String {
    fn from(value: GearVariant) -> Self {
        match &value {
            GearVariant::P => "P",
            GearVariant::R => "R",
            GearVariant::N => "N",
            GearVariant::D => "D",
        }
        .to_string()
    }
}

// Example for new type idiom style conversion
impl From<TextContentInt> for CustomizerOutput {
    fn from(value: TextContentInt) -> Self {
        CustomizerOutput::new_finished(RenderCustomization::TextContent(format!("{}", value.0)))
    }
}

/// What the scene of the ego car needs of the frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EgoCarScene {
    /// The scene is not on a display.
    #[default]
    Hidden,
    /// The car stands: only what moves in the scene by itself (the camera after a change of the
    /// gear, a door) needs frames.
    Standing,
    /// The car drives: the road moves under it with every frame.
    Driving,
}

/// The name of the scene in the design and at its renderer.
pub const EGO_CAR_SCENE: &str = "#cluster/ego-car";

/// Customizer for applying externally rendered image data to the cluster display placeholder.
///
/// The external renderer draws a picture for each frame, so the frames asked for here are the
/// pace of the scene. While the car drives this is the pace of the display.
#[derive(Clone, Debug, Default)]
pub struct EgoCarCustomizer {}

impl Customizer<EgoCarScene> for EgoCarCustomizer {
    fn format(&mut self, scene: EgoCarScene) -> CustomizerOutput {
        let image = RenderCustomization::ExternalImage(ExternalImageContent::new(EGO_CAR_SCENE));
        match scene {
            EgoCarScene::Hidden => CustomizerOutput::new_finished(image),
            EgoCarScene::Standing => {
                CustomizerOutput::new_update_in(image, Duration::from_millis(33))
            }
            EgoCarScene::Driving => CustomizerOutput::new_update_next_frame(image),
        }
    }
}

/// Customizer to convert an AnimatedValue to opacity/visibility customizations.
///
/// This implementation changes both visibility and opacity depending on the
/// animated value.
/// When the animation is not running, a 0.0 value will make the element invisible.
/// In any other case, an opacity customization will be applied.
#[derive(Debug, Default, Copy, Clone)]
pub struct AnimatedValueToOpacity {}

impl Customizer<AnimatedF32> for AnimatedValueToOpacity {
    fn format(&mut self, animator: AnimatedF32) -> CustomizerOutput {
        let current_state = animator.get_value();
        let is_animating = animator.is_animating();
        if is_animating {
            let customization = RenderCustomization::Opacity(current_state);
            match animator.get_update_request() {
                UpdateRequest::None => {
                    trace!(
                        "Animation running. current state: {}. Not requesting an update.",
                        current_state
                    );
                    CustomizerOutput::new_finished(customization)
                }
                UpdateRequest::UpdateNextFrame => {
                    trace!(
                        "Animation running. current state: {}. Will update next frame",
                        current_state
                    );
                    // Requesting an update immediately causes too many updates. Wait a frame.
                    CustomizerOutput::new_update_in(customization, Duration::from_millis(16))
                }
                UpdateRequest::UpdateAfter(duration) => {
                    trace!(
                        "Animation running. current state: {}. Will update after: {:?}",
                        current_state,
                        &duration
                    );
                    CustomizerOutput::new_update_in(customization, duration)
                }
            }
        } else if current_state == 0.0 {
            trace!("Finished animating with visibility off");
            CustomizerOutput::new_finished(RenderCustomization::Display(DisplayState::Invisible))
        } else {
            CustomizerOutput::new_finished(RenderCustomization::Opacity(current_state))
        }
    }
}

/// A generic meter customizer that maps raw float values directly to the JNI MeterValue.
#[derive(Clone, Debug, Default)]
pub struct DefaultMeterCustomizer;

impl Customizer<f32> for DefaultMeterCustomizer {
    fn format(&mut self, value: f32) -> CustomizerOutput {
        CustomizerOutput::new_finished(RenderCustomization::MeterValue(value.clamp(0.0, 100.0)))
    }
}
