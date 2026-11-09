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

use crate::drawable::bounds::Size;
use crate::drawable::shape::Shape;
use crate::drawable::style::Background;
use crate::drawable::style::Stroke;
use crate::transform::DecomposedMatrix2D;
use crate::view_params::SquooshViewParams;
use crate::SquooshAnimation;
use customizations::AnimationSpec;
use harry_animation::animated_value::AnimatedValue;
use harry_animation::api::Animator;
use std::time::Instant;

/// Creates a transition animation between 2 view states.
pub fn create_transition_animation(
    now: Instant,
    from_layout_params: SquooshViewParams,
    to_layout_params: SquooshViewParams,
    animation_spec: AnimationSpec,
) -> SquooshAnimation {
    let start_time = animation_spec.calculate_start_time(now);
    let mut animation = AnimatedValue::with_interpolator(from_layout_params, Default::default());
    animation.animate_to(start_time, to_layout_params, animation_spec.animation);
    animation
}

/// Parameters required to create a fade-in animation.
pub struct FadeInAnimationParams<'a> {
    /// The current time, used to calculate the animation start time.
    pub now: Instant,
    /// The specification defining how the animation should behave.
    pub animation_spec: AnimationSpec,
    /// The target opacity value for the fade-in (typically 1.0).
    pub target_opacity: f32,
    /// Optional target background(s) to apply at the end of the animation.
    pub target_background: Option<&'a Vec<Background>>,
    /// Optional target stroke style to apply at the end of the animation.
    pub target_stroke: Option<&'a Stroke>,
    /// Optional target shape to apply at the end of the animation.
    pub target_shape: Option<&'a Shape>,
    /// Optional target size to apply at the end of the animation.
    pub target_size: Option<&'a Size>,
    /// Optional target transform to apply at the end of the animation.
    pub target_transform: Option<&'a DecomposedMatrix2D>,
}

/// Creates a fade-in animation, primarily animating the opacity from 0.0 to a target value.
/// Other visual properties can also be set to their target state at the end of the animation.
pub fn create_fade_in_animation(params: FadeInAnimationParams) -> SquooshAnimation {
    // Fade in always start from zero opacity.
    let mut animation = AnimatedValue::with_interpolator(
        SquooshViewParams::new(
            None,
            None,
            None,
            Some(0f32),
            params.target_background.cloned(),
            params.target_stroke.cloned(),
            params.target_shape.cloned(),
        ),
        Default::default(),
    );
    let start_time = params.animation_spec.calculate_start_time(params.now);
    animation.animate_to(
        start_time,
        SquooshViewParams::new(
            None,
            params.target_size.cloned(),
            params.target_transform.cloned(),
            Some(params.target_opacity),
            params.target_background.cloned(),
            params.target_stroke.cloned(),
            params.target_shape.cloned(),
        ),
        params.animation_spec.animation,
    );
    animation
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_params::SquooshViewParams;
    use customizations::AnimationSpec;
    use harry_animation::animations::Animations;
    use harry_animation::api::RepeatType;
    use harry_animation::smooth_animation::{Easing, SmoothAnimation};
    use std::time::{Duration, Instant};

    #[test]
    fn test_create_transition_animation() {
        let now = Instant::now();
        let from_params = SquooshViewParams::new(None, None, None, Some(0.5), None, None, None);
        let to_params = SquooshViewParams::new(None, None, None, Some(1.0), None, None, None);

        let animation_impl = Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::NoRepeat,
            Easing::linear(),
        ));

        let spec = AnimationSpec {
            initial_delay: Some(Duration::from_millis(0)),
            animation: animation_impl,
            interrupt_type: None,
        };

        let _animation =
            create_transition_animation(now, from_params.clone(), to_params.clone(), spec);
    }

    #[test]
    fn test_create_fade_in_animation() {
        let now = Instant::now();
        let animation_impl = Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(200),
            RepeatType::NoRepeat,
            Easing::linear(),
        ));

        let spec =
            AnimationSpec { initial_delay: None, animation: animation_impl, interrupt_type: None };

        let params = FadeInAnimationParams {
            now,
            animation_spec: spec,
            target_opacity: 1.0,
            target_background: None,
            target_stroke: None,
            target_shape: None,
            target_size: None,
            target_transform: None,
        };

        let _animation = create_fade_in_animation(params);
    }
}
