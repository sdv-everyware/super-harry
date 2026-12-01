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
use har_graphics_types::{f32_eq, normalize_f32};
use std::fmt::{Debug, Formatter};
use std::ops::{Add, Mul};
use std::sync::Arc;
use std::time::Duration;

/// An animation that transitions between values in a smooth fashion.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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

    /// Gets the easing function of the animation.
    pub fn easing(&self) -> &Easing {
        &self.easing
    }

    /// Set the easing function of the animation.
    pub fn set_easing(&mut self, easing: Easing) {
        self.easing = easing;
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

        let repeat_count = if self.duration.as_millis() == 0 {
            0
        } else {
            (running_duration.as_millis() / self.duration.as_millis()) as _
        };

        let status = RunningAnimationStatus { repeat_count, step: 0 };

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
#[derive(Debug, Clone)]
pub struct BezierCurve {
    p0: f32,
    p1: f32,
    p2: f32,
    p3: f32,
}

impl PartialEq for BezierCurve {
    fn eq(&self, other: &Self) -> bool {
        f32_eq(self.p0, other.p0)
            && f32_eq(self.p1, other.p1)
            && f32_eq(self.p2, other.p2)
            && f32_eq(self.p3, other.p3)
    }
}

impl Eq for BezierCurve {}

impl std::hash::Hash for BezierCurve {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        normalize_f32(self.p0).hash(state);
        normalize_f32(self.p1).hash(state);
        normalize_f32(self.p2).hash(state);
        normalize_f32(self.p3).hash(state);
    }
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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

impl Eq for CustomEasing {}

impl std::hash::Hash for CustomEasing {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.unique_id.hash(state);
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
        // CSS ease-in-out: cubic-bezier(0.42, 0.0, 0.58, 1.0)
        Self::Bezier(BezierCurve { p0: 0.42, p1: 0.0, p2: 0.58, p3: 1.0 })
    }
    /// slow at the beginning, fast at the end
    pub fn ease_in() -> Self {
        // CSS ease-in: cubic-bezier(0.42, 0.0, 1.0, 1.0)
        Self::Bezier(BezierCurve { p0: 0.42, p1: 0.0, p2: 1.0, p3: 1.0 })
    }
    /// fast at the beginning, slow at the end
    pub fn ease_out() -> Self {
        // CSS ease-out: cubic-bezier(0.0, 0.0, 0.58, 1.0)
        Self::Bezier(BezierCurve { p0: 0.0, p1: 0.0, p2: 0.58, p3: 1.0 })
    }
}

impl Easing {
    /// Calculates the eased value based on the easing type.
    pub fn calculate(&self, current_value: f32) -> f32 {
        match self {
            Easing::Bezier(easing) => easing.calculate(current_value),
            Easing::Linear => current_value,
            Easing::Custom(custom) => custom.calculate(current_value),
        }
    }
}

impl EasingFunction for BezierCurve {
    /// Calculates the eased value for a given progress using the bezier curve formula.
    ///
    /// Unlike standard functions of the form y = f(x), standard 4-point cubic bezier curves
    /// (such as standard CSS/SVG transitions) are constructed parametrically based on a slider `t`:
    ///   1. The x component:  x(t) = 3(1-t)^2*t*x1 + 3(1-t)*t^2*x2 + t^3
    ///   2. The y component: y(t) = 3(1-t)^2*t*y1 + 3(1-t)*t^2*y2 + t^3
    ///
    /// To compute the animated value mapped to a given linear duration progress `x_target`,
    /// we must first solve the cubic inversion x(t) == x_target to find the precise driving
    /// coefficient `t`. Once found, we pass `t` straightforwardly to the outcome formula y(t).
    fn calculate(&self, progress: f32) -> f32 {
        let x_target = progress;

        if x_target <= 0.0 {
            return 0.0;
        }
        if x_target >= 1.0 {
            return 1.0;
        }

        let x1 = self.p0;
        let y1 = self.p1;
        let x2 = self.p2;
        let y2 = self.p3;

        let sample_x = |t: f32| -> f32 {
            let one_minus_t = 1.0 - t;
            3.0 * one_minus_t.powi(2) * t * x1 + 3.0 * one_minus_t * t.powi(2) * x2 + t.powi(3)
        };

        let mut current_t = x_target; // Reasonable preliminary estimate
        let mut found = false;

        // 1a. Fast-path: Newton-Raphson optimization
        for _ in 0..8 {
            let current_x = sample_x(current_t);
            if (current_x - x_target).abs() < 0.0005 {
                found = true;
                break;
            }

            let derivative = 3.0 * x1
                + (6.0 * x2 - 12.0 * x1) * current_t
                + (3.0 - 9.0 * x2 + 9.0 * x1) * current_t.powi(2);

            if derivative.abs() < 1e-6 {
                break; // Slope too small, fall back to binary search
            }

            let next_t = current_t - (current_x - x_target) / derivative;
            if !(0.0..=1.0).contains(&next_t) {
                break; // Went out of bounds, fall back to binary search
            }
            current_t = next_t;
        }

        // 1b. Fallback: Iterative root-finding via strict binary reduction.
        if !found {
            let mut min_t = 0.0;
            let mut max_t = 1.0;
            for _ in 0..20 {
                let current_x = sample_x(current_t);

                if (current_x - x_target).abs() < 0.0005 {
                    break;
                }

                if current_x < x_target {
                    min_t = current_t;
                } else {
                    max_t = current_t;
                }

                current_t = 0.5 * (min_t + max_t);
            }
        }

        // 2. Feed the isolated driving tension into the Y axis equation transparently.
        // Handles value overshoot/undershoot safely when Y control values extend structurally out of bounds.
        let one_minus_t = 1.0 - current_t;
        3.0 * one_minus_t.powi(2) * current_t * y1
            + 3.0 * one_minus_t * current_t.powi(2) * y2
            + current_t.powi(3)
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
        assert!(!animation.is_complete(Duration::from_millis(50)));
        assert!(animation.is_complete(Duration::from_millis(100)));
        assert!(animation.is_complete(Duration::from_millis(150)));
    }

    #[test]
    fn test_animation_value() {
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::NoRepeat,
            Easing::linear(),
        );
        assert_eq!(animation.calculate(Duration::from_millis(50)).0, 0.5);
        assert_eq!(
            animation.calculate(Duration::from_millis(50)).1,
            UpdateRequest::UpdateNextFrame
        );
        assert_eq!(animation.calculate(Duration::from_millis(150)).0, 1.0);
        assert_eq!(animation.calculate(Duration::from_millis(150)).1, UpdateRequest::None);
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
    fn test_bezier_curve_new() {
        let curve = BezierCurve::new(0.1, 0.2, 0.3, 0.4);
        assert_eq!(curve.p0, 0.1);
        assert_eq!(curve.p1, 0.2);
        assert_eq!(curve.p2, 0.3);
        assert_eq!(curve.p3, 0.4);
    }

    #[test]
    fn test_easing_types() {
        let ease_in_out = Easing::ease_in_out();
        if let Easing::Bezier(bezier) = ease_in_out {
            assert_eq!(bezier.p0, 0.42);
            assert_eq!(bezier.p1, 0.0);
            assert_eq!(bezier.p2, 0.58);
            assert_eq!(bezier.p3, 1.0);
        } else {
            panic!("Expected Bezier curve");
        }

        let ease_in = Easing::ease_in();
        if let Easing::Bezier(bezier) = ease_in {
            assert_eq!(bezier.p0, 0.42);
            assert_eq!(bezier.p1, 0.0);
            assert_eq!(bezier.p2, 1.0);
            assert_eq!(bezier.p3, 1.0);
        } else {
            panic!("Expected Bezier curve");
        }

        let ease_out = Easing::ease_out();
        if let Easing::Bezier(bezier) = ease_out {
            assert_eq!(bezier.p0, 0.0);
            assert_eq!(bezier.p1, 0.0);
            assert_eq!(bezier.p2, 0.58);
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
    fn test_apply_repeat_exact_duration() {
        let animation = SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::Repeat(2),
            Easing::linear(),
        );
        const EPSILON: f32 = 1e-6;
        assert!((animation.apply_repeat(Duration::from_millis(200)) - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_easing_calculations() {
        // Updated to reflect the new CSS parametric bezier curves
        let ease_in_out = Easing::ease_in_out();
        assert!((ease_in_out.calculate(0.0) - 0.0).abs() < 0.001);
        assert!((ease_in_out.calculate(0.5) - 0.5).abs() < 0.001);
        assert!((ease_in_out.calculate(1.0) - 1.0).abs() < 0.001);

        // x(0.5) == 0.6575 for ease-in
        let ease_in = Easing::ease_in();
        assert!((ease_in.calculate(0.0) - 0.0).abs() < 0.001);
        assert!((ease_in.calculate(0.6575) - 0.5).abs() < 0.001);
        assert!((ease_in.calculate(1.0) - 1.0).abs() < 0.001);

        // x(0.5) == 0.3425 for ease-out
        let ease_out = Easing::ease_out();
        assert!((ease_out.calculate(0.0) - 0.0).abs() < 0.001);
        assert!((ease_out.calculate(0.3425) - 0.5).abs() < 0.001);
        assert!((ease_out.calculate(1.0) - 1.0).abs() < 0.001);
    }
}
