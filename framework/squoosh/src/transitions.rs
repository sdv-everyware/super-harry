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

use crate::drawable::bounds::{Rect, Size};
use crate::drawable::shape::Shape;
use crate::drawable::style::Background;
use crate::drawable::style::Stroke;
use crate::interpolator::view_params_interpolator::ViewParamsInterpolator;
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
    node_name: String,
) -> SquooshAnimation {
    let start_time = animation_spec.calculate_start_time(now);

    let mut interpolator = ViewParamsInterpolator::default();
    if let Some(lookup) = &animation_spec.custom_timeline {
        interpolator.node_timelines = lookup.get_for_node(&node_name);
    }

    let mut animation = AnimatedValue::with_interpolator(from_layout_params, interpolator);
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
    /// Optional target bounds to apply at the end of the animation.
    pub target_bounds: Option<Rect>,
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

    /// The name of the node this animation applies to.
    pub node_name: String,
}

/// Creates a fade-in animation for a view, starting from 0 opacity.
pub fn create_fade_in_animation(params: FadeInAnimationParams) -> SquooshAnimation {
    let mut interpolator = ViewParamsInterpolator::default();
    let mut start_opacity = 0f32;
    let mut has_bounds_timeline = false;
    if let Some(lookup) = &params.animation_spec.custom_timeline {
        let node_tl = lookup.get_for_node(&params.node_name);
        if let Some(ref tl) = node_tl {
            if tl.get(&dc_squoosh_animation::AnimatableProperty::Opacity).is_none() {
                start_opacity = params.target_opacity;
            }
            has_bounds_timeline = tl.get(&dc_squoosh_animation::AnimatableProperty::X).is_some()
                || tl.get(&dc_squoosh_animation::AnimatableProperty::Y).is_some()
                || tl.get(&dc_squoosh_animation::AnimatableProperty::Width).is_some()
                || tl.get(&dc_squoosh_animation::AnimatableProperty::Height).is_some();
        }
        interpolator.node_timelines = node_tl;
    }

    let bounds_param = if has_bounds_timeline { params.target_bounds } else { None };

    let mut animation = AnimatedValue::with_interpolator(
        SquooshViewParams::new(
            bounds_param,
            params.target_size.cloned(),
            params.target_transform.cloned(),
            Some(start_opacity),
            params.target_background.cloned(),
            params.target_stroke.cloned(),
            params.target_shape.cloned(),
        ),
        interpolator,
    );
    let start_time = params.animation_spec.calculate_start_time(params.now);
    animation.animate_to(
        start_time,
        SquooshViewParams::new(
            bounds_param,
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
    use harry_animation::api::{Animator, RepeatType};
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
            custom_timeline: None,
        };

        let _animation = create_transition_animation(
            now,
            from_params.clone(),
            to_params.clone(),
            spec,
            "test_node".to_string(),
        );
    }

    #[test]
    fn test_create_fade_in_animation() {
        let now = Instant::now();
        let animation_impl = Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(200),
            RepeatType::NoRepeat,
            Easing::linear(),
        ));

        let spec = AnimationSpec {
            initial_delay: None,
            animation: animation_impl,
            interrupt_type: None,
            custom_timeline: None,
        };

        let params = FadeInAnimationParams {
            now,
            animation_spec: spec,
            target_opacity: 1.0,
            target_bounds: None,
            target_background: None,
            target_stroke: None,
            target_shape: None,
            target_size: None,
            target_transform: None,

            node_name: "test_node".to_string(),
        };

        let _animation = create_fade_in_animation(params);
    }

    #[test]
    fn test_create_fade_in_animation_bounds() {
        let now = Instant::now();
        let animation_impl = Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(200),
            RepeatType::NoRepeat,
            Easing::linear(),
        ));

        let spec = AnimationSpec {
            initial_delay: None,
            animation: animation_impl,
            interrupt_type: None,
            custom_timeline: None,
        };

        let params = FadeInAnimationParams {
            now,
            animation_spec: spec,
            target_opacity: 1.0,
            target_bounds: Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
            target_background: None,
            target_stroke: None,
            target_shape: None,
            target_size: None,
            target_transform: None,
            node_name: "test_node".to_string(),
        };

        let mut animation = create_fade_in_animation(params);
        assert!(
            animation.get_value().bounds().is_none(),
            "Without custom bounds timeline, start bounds should not be frozen"
        );
        animation.stop_animation(harry_animation::api::StopType::Complete);
        assert!(
            animation.get_value().bounds().is_none(),
            "Without custom bounds timeline, end bounds should not be frozen"
        );
    }
}
