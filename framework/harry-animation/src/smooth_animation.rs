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

use crate::api::{Animation, AnimationResult, RepeatType, RunningAnimationStatus, UpdateRequest};
use std::fmt::{Debug, Formatter};
use std::ops::{Add, Mul};
use std::sync::Arc;
use std::time::Duration;

/// An animation that transitions between values in a smooth fashion.
#[derive(Debug, Clone, PartialEq)]
pub struct SmoothAnimation {
    duration: Duration,
    repeat_type: RepeatType,
    easing: Easing,
}

/// An easing function for smooth animations.
trait EasingFunction {
    /// Maps the input number to an output number.
    fn calculate(&self, current_value: f32) -> f32;
}

impl SmoothAnimation {
    /// Creates a new smooth animation.
    pub fn new(duration: Duration, repeat_type: RepeatType, easing: Easing) -> Self {
        Self { duration, repeat_type, easing }
    }

    /// Easing maps 0-1f into a loose 0-1f interval (can be more or less for overshoot).
    fn apply_easing(&self, current_value: f32) -> f32 {
        self.easing.calculate(current_value)
    }

    /// Calculates the progress of the animation within a single iteration, taking the repeat
    /// type into account. The progress is represented as a value from 0.0 to 1.0.
    fn apply_repeat(&self, running_duration: Duration) -> f32 {
        match &self.repeat_type {
            RepeatType::NoRepeat => {
                if running_duration.ge(&self.duration) {
                    // The animation ended.
                    1f32
                } else {
                    running_duration.as_secs_f32() / self.duration.as_secs_f32()
                }
            }

            RepeatType::Repeat(times) => {
                let complete_duration = self.duration.mul(*times);
                if running_duration.ge(&complete_duration) {
                    // The animation ended.
                    1f32
                } else {
                    (running_duration.as_secs_f32() % self.duration.as_secs_f32())
                        / self.duration.as_secs_f32()
                }
            }
            RepeatType::LoopForever => {
                (running_duration.as_secs_f32() % self.duration.as_secs_f32())
                    / self.duration.as_secs_f32()
            }
        }
    }
}

impl Animation<f32> for SmoothAnimation {
    /// Converts duration to 0-1f interval. It takes duration, repeat into account.
    fn calculate(&self, running_duration: Duration) -> AnimationResult<f32> {
        // The animation has started, calculate where it is.
        let (current_progress, update_request) = if self.is_complete(running_duration) {
            (1f32, UpdateRequest::None)
        } else {
            (self.apply_repeat(running_duration), UpdateRequest::UpdateNextFrame)
        };

        let status = RunningAnimationStatus {
            repeat_count: (running_duration.as_millis() / self.duration.as_millis()) as _,
            step: 0,
        };

        AnimationResult(self.apply_easing(current_progress), update_request, Some(status))
    }

    /// Returns true if the animation is complete.
    fn is_complete(&self, running_duration: Duration) -> bool {
        let mut complete_duration = Duration::from_millis(0);
        complete_duration = complete_duration.add(self.repeat_type.total_duration(self.duration));
        running_duration.ge(&complete_duration)
    }
}

/// Animation easing using a cubic bezier curve function.
#[derive(Debug, Clone, PartialEq)]
pub struct BezierCurve {
    p0: f32,
    p1: f32,
    p2: f32,
    p3: f32,
}

impl BezierCurve {
    /// Creates a new curve with the given parameters.
    /// - `p0`: The first control point. Usually 0.0, so the animation will start from 0%.
    /// - `p1`: The second control point. 0.5 will start linearly, 0.0 starts slow.
    /// - `p2`: The third control point. 0.5 will end linearly, 1.0 ends slow.
    /// - `p3`: The fourth control point. Usually 1.0, so the animation will end at 100%.
    pub fn new(p0: f32, p1: f32, p2: f32, p3: f32) -> Self {
        Self { p0, p1, p2, p3 }
    }
}

#[derive(Debug, Clone, PartialEq)]
/// The type of easing for a smooth animation.
pub enum Easing {
    /// Linear easing.
    Linear,

    /// Bezier curve easing.
    Bezier(BezierCurve),

    /// Custom easing function.
    Custom(CustomEasing),
}

/// A trait for custom easing functions.
///
/// This trait is a marker trait that requires `EasingFunction`, `Send`, and `Sync`.
/// It allows for the creation of custom easing logic that can be safely shared across threads.
pub trait CustomEasingFunction: Send + Sync {
    /// Maps the input number to an output number.
    fn calculate(&self, current_value: f32) -> f32;
}

/// A wrapper for a custom easing function.
///
/// It holds a unique identifier and an `Arc` to a boxed `CustomEasingFunction`.
/// The `unique_id` is used for equality checks.
#[derive(Clone)]
pub struct CustomEasing {
    unique_id: String,
    easing_function: Arc<Box<dyn CustomEasingFunction>>,
}

impl CustomEasing {
    /// Creates a new `CustomEasing`.
    ///
    /// # Arguments
    ///
    /// * `unique_id`: A string that uniquely identifies the custom easing function. This is used
    ///   for equality comparisons.
    /// * `easing_function`: An implementation of `CustomEasingFunction`.
    pub fn new(unique_id: String, easing_function: impl CustomEasingFunction + 'static) -> Self {
        Self { unique_id, easing_function: Arc::new(Box::new(easing_function)) }
    }
}

impl Debug for CustomEasing {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomEasing").field("unique_id", &self.unique_id).finish()
    }
}

impl PartialEq for CustomEasing {
    fn eq(&self, other: &Self) -> bool {
        self.unique_id == other.unique_id
    }
}

impl EasingFunction for CustomEasing {
    fn calculate(&self, current_value: f32) -> f32 {
        self.easing_function.calculate(current_value)
    }
}

impl Easing {
    /// Linear curve easing
    pub fn linear() -> Self {
        Self::Linear
    }
    /// slow at the beginning, slow at the end, but fast in the middle
    pub fn ease_in_out() -> Self {
        Self::Bezier(BezierCurve { p0: 0.0, p1: 0.0, p2: 1.0, p3: 1.0 })
    }
    /// slow at the beginning, fast at the end
    pub fn ease_in() -> Self {
        Self::Bezier(BezierCurve { p0: 0.0, p1: 1.0, p2: 1.0, p3: 1.0 })
    }
    /// fast at the beginning, slow at the end
    pub fn ease_out() -> Self {
        Self::Bezier(BezierCurve { p0: 0.0, p1: 0.0, p2: 0.0, p3: 1.0 })
    }
}

impl EasingFunction for Easing {
    /// Calculates the eased value based on the easing type.
    fn calculate(&self, current_value: f32) -> f32 {
        match self {
            Easing::Bezier(easing) => easing.calculate(current_value),
            Easing::Linear => current_value,
            Easing::Custom(custom) => custom.calculate(current_value),
        }
    }
}

impl EasingFunction for BezierCurve {
    /// Calculates the eased value for a given progress using the bezier curve formula.
    fn calculate(&self, progress: f32) -> f32 {
        let one_minus_t = 1.0 - progress;

        one_minus_t.powi(3) * self.p0
            + 3.0 * one_minus_t.powi(2) * progress * self.p1
            + 3.0 * one_minus_t * progress.powi(2) * self.p2
            + progress.powi(3) * self.p3
    }
}

/// Tests for SmoothAnimation.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_animation_completes_after_duration() {
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::NoRepeat,
            Easing::linear(),
        );
        assert!(!animation.is_complete(Duration::from_millis(0)));
        assert!(animation.is_complete(Duration::from_millis(100)));
    }

    #[test]
    fn test_animation_repeats() {
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::Repeat(1),
            Easing::linear(),
        );
        let duration_after_first_repeat = Duration::from_millis(101);
        let result = animation.calculate(duration_after_first_repeat);
        let data = result.2.expect("Must have data");
        assert_eq!(data.repeat_count, 1, "Must have 1 repeat");
        assert!(animation.is_complete(animation.duration.add(Duration::from_millis(1))));
    }

    #[test]
    fn test_animation_value() {
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::NoRepeat,
            Easing::linear(),
        );
        let duration_after_first_repeat = Duration::from_millis(50);
        let result = animation.calculate(duration_after_first_repeat);
        let _data = result.2.expect("Must have data");
        // with linear smoothing, 50% duration should return 50%.
        assert_eq!(result.0, 0.5);
    }

    #[test]
    fn test_custom_easing() {
        #[derive(Debug)]
        struct DoubleEasing;
        impl CustomEasingFunction for DoubleEasing {
            fn calculate(&self, current_value: f32) -> f32 {
                current_value * 2.0
            }
        }

        let custom_easing = CustomEasing::new("double_easing".to_string(), DoubleEasing);
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::NoRepeat,
            Easing::Custom(custom_easing),
        );

        // At 25% of the duration
        let result1 = animation.calculate(Duration::from_millis(25));
        assert_eq!(result1.0, 0.5); // 0.25 * 2.0

        // At 50% of the duration
        let result2 = animation.calculate(Duration::from_millis(50));
        assert_eq!(result2.0, 1.0); // 0.5 * 2.0

        // At 100% of the duration (completed)
        let result3 = animation.calculate(Duration::from_millis(100));
        assert_eq!(result3.0, 2.0); // 1.0 * 2.0
    }

    #[test]
    fn test_easing_types() {
        let ease_in_out = Easing::ease_in_out();
        if let Easing::Bezier(bezier) = ease_in_out {
            assert_eq!(bezier.p0, 0.0);
            assert_eq!(bezier.p1, 0.0);
            assert_eq!(bezier.p2, 1.0);
            assert_eq!(bezier.p3, 1.0);
        } else {
            panic!("Expected Bezier curve");
        }

        let ease_in = Easing::ease_in();
        if let Easing::Bezier(bezier) = ease_in {
            assert_eq!(bezier.p0, 0.0);
            assert_eq!(bezier.p1, 1.0);
            assert_eq!(bezier.p2, 1.0);
            assert_eq!(bezier.p3, 1.0);
        } else {
            panic!("Expected Bezier curve");
        }

        let ease_out = Easing::ease_out();
        if let Easing::Bezier(bezier) = ease_out {
            assert_eq!(bezier.p0, 0.0);
            assert_eq!(bezier.p1, 0.0);
            assert_eq!(bezier.p2, 0.0);
            assert_eq!(bezier.p3, 1.0);
        } else {
            panic!("Expected Bezier curve");
        }
    }

    #[test]
    fn test_apply_repeat() {
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::Repeat(2),
            Easing::linear(),
        );
        const EPSILON: f32 = 1e-6;
        assert!((animation.apply_repeat(Duration::from_millis(50)) - 0.5).abs() < EPSILON);
        assert!((animation.apply_repeat(Duration::from_millis(150)) - 0.5).abs() < EPSILON);
        assert!((animation.apply_repeat(Duration::from_millis(250)) - 1.0).abs() < EPSILON);

        let animation_loop = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::LoopForever,
            Easing::linear(),
        );
        assert!((animation_loop.apply_repeat(Duration::from_millis(50)) - 0.5).abs() < EPSILON);
        assert!((animation_loop.apply_repeat(Duration::from_millis(150)) - 0.5).abs() < EPSILON);
        assert!((animation_loop.apply_repeat(Duration::from_millis(1050)) - 0.5).abs() < EPSILON);
    }

    #[test]
    fn test_custom_easing_debug_format() {
        struct TestEasing;
        impl CustomEasingFunction for TestEasing {
            fn calculate(&self, val: f32) -> f32 {
                val
            }
        }
        let custom_easing = CustomEasing::new("test_easing".to_string(), TestEasing);
        let formatted = format!("{:?}", custom_easing);
        assert!(formatted.contains("CustomEasing"));
        assert!(formatted.contains("unique_id"));
        assert!(formatted.contains("test_easing"));
    }

    #[test]
    fn test_easing_calculations() {
        const EPSILON: f32 = 1e-6;

        // ease_in_out
        let ease_in_out = Easing::ease_in_out();
        assert!((ease_in_out.calculate(0.0) - 0.0).abs() < EPSILON);
        assert!((ease_in_out.calculate(0.5) - 0.5).abs() < EPSILON);
        assert!((ease_in_out.calculate(1.0) - 1.0).abs() < EPSILON);

        // ease_in
        let ease_in = Easing::ease_in();
        assert!((ease_in.calculate(0.0) - 0.0).abs() < EPSILON);
        assert!((ease_in.calculate(0.5) - 0.875).abs() < EPSILON);
        assert!((ease_in.calculate(1.0) - 1.0).abs() < EPSILON);

        // ease_out
        let ease_out = Easing::ease_out();
        assert!((ease_out.calculate(0.0) - 0.0).abs() < EPSILON);
        assert!((ease_out.calculate(0.5) - 0.125).abs() < EPSILON);
        assert!((ease_out.calculate(1.0) - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_bezier_curve_new() {
        let curve = BezierCurve::new(0.1, 0.2, 0.3, 0.4);
        assert_eq!(curve.p0, 0.1);
        assert_eq!(curve.p1, 0.2);
        assert_eq!(curve.p2, 0.3);
        assert_eq!(curve.p3, 0.4);
    }

    #[test]
    fn test_apply_repeat_exact_duration() {
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::Repeat(2),
            Easing::linear(),
        );
        const EPSILON: f32 = 1e-6;
        assert!((animation.apply_repeat(Duration::from_millis(200)) - 1.0).abs() < EPSILON);
    }
}
