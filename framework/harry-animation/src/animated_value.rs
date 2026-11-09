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

use crate::animations::Animations;
use crate::api::{
    Animation, AnimationResult, Animator, Interpolator, RunningAnimationStatus, StopType,
    UpdateRequest, UpdateResult,
};
use log::trace;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::ops::{Add, Mul, Sub};
use std::time::{Duration, Instant};

/// A value that can be animated.
/// This struct holds the actual value displayed and can be animated.
/// - `ValueType`: The type of the animated value.
/// - `InterpolatorType`: The type of the interpolator used to interpolate between values.
#[derive(Debug, Clone)]
pub struct AnimatedValue<ValueType, InterpolatorType: Interpolator<ValueType> + Clone> {
    /// The current value displayed
    current_value: ValueType,
    /// The interpolator associated with this value/type
    interpolator: InterpolatorType,
    /// The currently running animation internal state, if any.
    current_animation_data: Option<AnimatedValueData<ValueType, InterpolatorType>>,
}

/// An animated f32.
pub type AnimatedF32 = AnimatedNumber<f32>;

/// Animated number.
/// Supports any number type which supports subtraction and multiplying by an f32.
pub type AnimatedNumber<T> = AnimatedValue<T, NumberInterpolator<T>>;

impl<ValueType, InterpolatorType> AnimatedValue<ValueType, InterpolatorType>
where
    ValueType: Debug + Clone,
    InterpolatorType: Interpolator<ValueType> + Debug + Clone,
{
    /// Create a new animated value
    /// - `current_value`: The current value.
    pub fn with_interpolator(current_value: ValueType, interpolator: InterpolatorType) -> Self {
        Self { current_value, interpolator, current_animation_data: None }
    }

    /// Updates the current value
    /// - `value`: The new value.
    pub fn set_value(&mut self, value: ValueType) {
        self.current_value = value;
    }

    /// Returns the start time of the currently running animation, if any.
    /// Internal use only, for testing.
    pub fn get_start_time(&self) -> Option<Instant> {
        self.current_animation_data.as_ref().map(|data| data.start_time)
    }
}

/// An internal struct for ValueAnimations that hold the actual running animation's shared internal state.
#[derive(Debug, Clone)]
pub(crate) struct AnimatedValueData<ValueType, InterpolatorType: Interpolator<ValueType>> {
    animation: Animations,
    start_time: Instant,
    elapsed_duration: Duration,
    update_request: UpdateRequest,
    value_mapper: ProgressMapper<ValueType, InterpolatorType>,
    running_animation_status: RunningAnimationStatus,
}

impl<ValueType, InterpolatorType> AnimatedValueData<ValueType, InterpolatorType>
where
    ValueType: Debug + Clone,
    InterpolatorType: Interpolator<ValueType> + Debug + Clone,
{
    /// Create a new animated value data.
    ///
    /// - `animation`: The animation to run.
    /// - `start_time`: The time when the animation starts.
    /// - `duration_since_start`: The duration since the animation started.
    /// - `value_mapper`: A mapper that converts the animation progress to the animated value.
    /// - `running_animation_status`: The current/starting status of the running animation.
    pub fn new(
        animation: Animations,
        start_time: Instant,
        duration_since_start: Duration,
        value_mapper: ProgressMapper<ValueType, InterpolatorType>,
        running_animation_status: RunningAnimationStatus,
    ) -> Self {
        Self {
            animation,
            start_time,
            elapsed_duration: duration_since_start,
            value_mapper,
            update_request: UpdateRequest::None,
            running_animation_status,
        }
    }
}

impl AnimatedF32 {
    /// Create a new animated value using a number interpolator.
    /// - `current_value`: The current value.
    pub fn new(current_value: f32) -> Self {
        Self::with_interpolator(current_value, NumberInterpolator::default())
    }
}

impl<ValueType, InterpolatorType> Animator<ValueType, InterpolatorType>
    for AnimatedValue<ValueType, InterpolatorType>
where
    ValueType: Debug + Clone,
    InterpolatorType: Interpolator<ValueType> + Debug + Clone,
{
    fn get_value(&self) -> ValueType {
        self.current_value.clone()
    }

    fn animate_between(
        &mut self,
        start_time: Instant,
        from: ValueType,
        to: ValueType,
        animation: Animations,
    ) {
        self.current_animation_data = Some(AnimatedValueData::new(
            animation,
            start_time,
            Duration::from_millis(0),
            ProgressMapper::new(from.clone(), to, self.interpolator.clone()),
            RunningAnimationStatus::new(),
        ));
        // For repeated animations, we start from the initial value.
        self.current_value = from;
    }

    fn stop_animation(&mut self, stop_type: StopType) {
        match stop_type {
            StopType::ResetToStart => {
                if let Some(data) = &self.current_animation_data {
                    self.current_value = data.value_mapper.map(0f32);
                }
            }
            StopType::Complete => {
                if let Some(data) = &self.current_animation_data {
                    self.current_value = data.value_mapper.map(1f32);
                }
            }
            StopType::Stop => {
                // no-op
            }
            StopType::CompleteWithProgress(value) => {
                if let Some(data) = &self.current_animation_data {
                    self.current_value = data.value_mapper.map(value);
                }
            }
        }
        self.current_animation_data = None;
    }

    fn is_animating(&self) -> bool {
        match &self.current_animation_data {
            None => false,
            Some(data) => !data.animation.is_complete(data.elapsed_duration),
        }
    }

    fn update(&mut self, now: Instant) -> UpdateResult {
        let mut status = match &mut self.current_animation_data {
            None => UpdateResult::None,
            Some(data) => {
                let duration_since_start =
                    now.checked_duration_since(data.start_time).unwrap_or_default();
                let AnimationResult(animation_progress, update_request, animation_status) =
                    data.animation.calculate(duration_since_start);

                self.current_value = data.value_mapper.map(animation_progress);
                data.update_request = update_request;
                data.elapsed_duration = duration_since_start;
                trace!(
                    "Updated animation. Progres: {}% at {:?}ms, {:?}. Animation: {:?}",
                    animation_progress,
                    duration_since_start.as_millis(),
                    &self.current_value.clone(),
                    &data.animation
                );

                let marker = animation_status
                    .and_then(|status| data.running_animation_status.update(status));
                UpdateResult::Running(marker)
            }
        };

        if let UpdateResult::Running(_marker) = status {
            if !self.is_animating() {
                trace!(
                    "Animation finished after {:?}ms, cleaning up.",
                    self.current_animation_data
                        .as_ref()
                        .map(|data| data.elapsed_duration.as_millis())
                        .unwrap_or(0)
                );
                self.current_animation_data = None;
                status = UpdateResult::Stopped
            }
        }

        status
    }

    fn get_update_request(&self) -> UpdateRequest {
        match &self.current_animation_data {
            None => UpdateRequest::None,
            Some(data) => data.update_request,
        }
    }
}

/// Linear map from a progress [0f-1f] to a `T` value in the [from-to] range.
#[derive(Debug, Clone)]
pub(crate) struct ProgressMapper<T, U: Interpolator<T> + Clone> {
    from: T,
    to: T,
    interpolator: U,
}

impl<ValueType, InterpolatorType> ProgressMapper<ValueType, InterpolatorType>
where
    ValueType: Clone,
    InterpolatorType: Interpolator<ValueType>,
{
    pub fn new(from: ValueType, to: ValueType, interpolator: InterpolatorType) -> Self {
        Self { from, to, interpolator }
    }

    /// map a 0f-1f interval to from-to
    pub fn map(&self, progress: f32) -> ValueType {
        self.interpolator.interpolate(&self.from, &self.to, progress)
    }
}

/// A linear interpolator for numbers.
#[derive(Clone, Debug, Default)]
pub struct NumberInterpolator<T> {
    _t: PhantomData<T>,
}

impl<T: Clone + Add<Output = T> + Sub<T, Output = T> + Mul<f32, Output = T>> Interpolator<T>
    for NumberInterpolator<T>
{
    #[inline]
    fn interpolate(&self, from: &T, to: &T, progress: f32) -> T {
        from.clone().add((to.clone().sub(from.clone()) as T).mul(progress))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{AnimationMarker, RepeatType};
    use crate::smooth_animation::{Easing, SmoothAnimation};
    use std::ops::Add;

    #[test]
    fn test_stop_animation() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        animated_value.stop_animation(StopType::ResetToStart);
        assert_eq!(animated_value.get_value(), 2.0);
        assert!(!animated_value.is_animating());

        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        animated_value.stop_animation(StopType::Complete);
        assert_eq!(animated_value.get_value(), 3.0);
        assert!(!animated_value.is_animating());
    }

    #[test]
    fn test_is_animating() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        assert!(!animated_value.is_animating());

        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        assert!(animated_value.is_animating());
        animated_value.update(now + duration);
        assert!(!animated_value.is_animating());
    }

    #[test]
    fn test_update_return_values() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let duration = Duration::from_millis(100);

        assert!(matches!(animated_value.update(now), UpdateResult::None));

        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        assert!(matches!(animated_value.update(now + duration / 2), UpdateResult::Running(_)));
        assert!(matches!(animated_value.update(now + duration), UpdateResult::Stopped));
    }

    #[test]
    fn animated_value_start_between() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        assert_eq!(animated_value.get_value(), 2.0);
        let end_time = now.add(duration);
        let update_result = animated_value.update(end_time);
        if let UpdateResult::Stopped = update_result {
            // OK
        } else {
            panic!("Animation must be completed now.");
        }
        assert_eq!(animated_value.get_value(), 3.0)
    }

    #[test]
    fn test_set_value() {
        let mut animated_value = AnimatedValue::new(1.0);
        animated_value.set_value(5.0);
        assert_eq!(animated_value.get_value(), 5.0);
    }

    #[test]
    fn test_stop_animation_stop() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        animated_value.update(now + duration / 2);
        assert_eq!(animated_value.get_value(), 2.5);

        animated_value.stop_animation(StopType::Stop);
        assert_eq!(animated_value.get_value(), 2.5);
        assert!(!animated_value.is_animating());
    }

    #[test]
    fn test_animate_to() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_to(
            now,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );
        assert_eq!(animated_value.get_value(), 1.0);
        let end_time = now.add(duration);
        let update_result = animated_value.update(end_time);
        if let UpdateResult::Stopped = update_result {
            // OK
        } else {
            panic!("Animation must be completed now.");
        }
        assert_eq!(animated_value.get_value(), 3.0)
    }

    #[test]
    fn test_stop_animation_complete_with_progress() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        animated_value.stop_animation(StopType::CompleteWithProgress(0.5));
        assert_eq!(animated_value.get_value(), 2.5);
        assert!(!animated_value.is_animating());
    }

    #[test]
    fn test_get_update_request() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        assert_eq!(animated_value.get_update_request(), UpdateRequest::None);

        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        animated_value.update(now);
        assert_eq!(animated_value.get_update_request(), UpdateRequest::UpdateNextFrame);
    }

    #[test]
    fn test_stop_animation_no_animation() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let initial_value = animated_value.get_value();

        animated_value.stop_animation(StopType::ResetToStart);
        assert_eq!(animated_value.get_value(), initial_value);

        animated_value.stop_animation(StopType::Complete);
        assert_eq!(animated_value.get_value(), initial_value);

        animated_value.stop_animation(StopType::Stop);
        assert_eq!(animated_value.get_value(), initial_value);

        animated_value.stop_animation(StopType::CompleteWithProgress(0.5));
        assert_eq!(animated_value.get_value(), initial_value);
    }

    #[test]
    fn test_update_with_repeat_marker() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let duration = Duration::from_millis(100);
        animated_value.animate_between(
            now,
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::Repeat(2),
                Easing::linear(),
            )),
        );

        let result = animated_value.update(now + duration);
        assert!(matches!(result, UpdateResult::Running(Some(AnimationMarker::Repeat(1)))));
    }

    #[test]
    fn test_animation_delay_no_panic() {
        let mut animated_value =
            AnimatedValue::with_interpolator(1.0, NumberInterpolator::default());
        let now = Instant::now();
        let delay = Duration::from_millis(500);
        let duration = Duration::from_millis(100);

        animated_value.animate_between(
            now + delay, // Start in the future
            2.0,
            3.0,
            Animations::Smooth(SmoothAnimation::new(
                duration,
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
        );

        // This should not panic even though now < start_time
        let result = animated_value.update(now);
        assert!(matches!(result, UpdateResult::Running(_)));
        assert_eq!(animated_value.get_value(), 2.0); // Should still be at 'from' value

        // Advance to mid-delay
        let result = animated_value.update(now + delay / 2);
        assert!(matches!(result, UpdateResult::Running(_)));
        assert_eq!(animated_value.get_value(), 2.0);

        // Advance to start of animation
        let result = animated_value.update(now + delay);
        assert!(matches!(result, UpdateResult::Running(_)));
        assert_eq!(animated_value.get_value(), 2.0);

        // Advance to completion
        let result = animated_value.update(now + delay + duration);
        assert!(matches!(result, UpdateResult::Stopped));
        assert_eq!(animated_value.get_value(), 3.0);
    }
}
