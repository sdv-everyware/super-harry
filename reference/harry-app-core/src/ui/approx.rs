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

use customizations::{Customizer, CustomizerOutput, UpdatePolicy};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::time::{Duration, Instant};

/// Defines a generic contract for types that can approximate a target value.
///
/// This trait is used by `FollowCustomizer` to allow different smoothing or
/// approximation strategies for various data types.
pub trait Approx<T> {
    /// Calculates the next step in approximating the `new` value, starting from `current`.
    /// `delta_time` is the duration since the last approximation.
    fn approximate(current: &T, new: &T, delta_time: Duration) -> T;

    /// Determines if two values `a` and `b` are considered close enough to stop approximation.
    fn eq(a: &T, b: &T) -> bool;
}

/// A generic customizer that makes a displayed value smoothly "follow" a target value.
///
/// `FollowCustomizer` wraps another `CustomizerDelegate` (which handles the actual
/// formatting for Design Compose). It maintains an internal `display_value` that
/// gradually moves towards the `target_value` provided in the `format` method,
/// using an `ApproxType` strategy and considering the `delta_time` between updates.
///
/// This is useful for creating animated transitions for numerical values in the UI,
/// such as smoothly moving needles on gauges, independent of frame rate.
///
/// Type Parameters:
/// - `T`: The type of the value being customized (e.g., `f32` for RPM).
/// - `ApproxType`: A type that implements `Approx<T>` to define the smoothing algorithm.
/// - `CustomizerDelegate`: The customizer that will format the (smoothed) `display_value`.
#[derive(Debug, Clone)]
pub struct FollowCustomizer<T, ApproxType: Approx<T>, CustomizerDelegate: Default + Customizer<T>> {
    display_value: Option<T>,
    customizer: CustomizerDelegate,
    last_update_time: Option<Instant>,
    _approx_type: PhantomData<ApproxType>,
}

impl<T, ApproxType: Approx<T>, CustomizerDelegate: Default + Customizer<T>> Deref
    for FollowCustomizer<T, ApproxType, CustomizerDelegate>
{
    type Target = CustomizerDelegate;

    fn deref(&self) -> &Self::Target {
        &self.customizer
    }
}

impl<T, ApproxType: Approx<T>, CustomizerDelegate: Default + Customizer<T>> DerefMut
    for FollowCustomizer<T, ApproxType, CustomizerDelegate>
{
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.customizer
    }
}

impl<T, ApproxType: Approx<T>, CustomizerDelegate: Default + Customizer<T>> Default
    for FollowCustomizer<T, ApproxType, CustomizerDelegate>
{
    fn default() -> Self {
        Self {
            display_value: None,
            customizer: CustomizerDelegate::default(),
            _approx_type: Default::default(),
            last_update_time: None,
        }
    }
}

impl<T: Clone + PartialEq, ApproxType: Approx<T>, CustomizerDelegate: Default + Customizer<T>>
    FollowCustomizer<T, ApproxType, CustomizerDelegate>
{
    /// Returns the display value.
    pub fn display_value(&self) -> &Option<T> {
        &self.display_value
    }

    /// Updates the internal `display_value` towards the `target_value`.
    /// Returns `true` if the `display_value` was changed through approximation,
    /// `false` if it was initialized or already considered equal to the target (and thus set directly to target).
    pub fn update(&mut self, target_value: &T) -> bool {
        let now = Instant::now();
        let delta_time = self.last_update_time.map_or(
            Duration::from_secs_f32(1.0 / 60.0), // Default for first frame or if time hasn't passed
            |last_time| {
                let dt = now.saturating_duration_since(last_time);
                if dt.is_zero() {
                    Duration::from_secs_f32(1.0 / 60.0)
                } else {
                    dt
                }
            },
        );

        if let Some(current_display_value) = &self.display_value {
            if ApproxType::eq(target_value, current_display_value) {
                self.display_value = Some(target_value.clone());
                self.last_update_time = Some(now);
                false // Value is close enough, set directly to target, no approximation needed.
            } else {
                self.display_value =
                    Some(ApproxType::approximate(current_display_value, target_value, delta_time));
                self.last_update_time = Some(now);
                true // Value was changed via approximation.
            }
        } else {
            self.display_value = Some(target_value.clone());
            self.last_update_time = Some(now);
            false // Value was initialized, not changed via approximation.
        }
    }
}

impl<T: Clone + PartialEq, ApproxType: Approx<T>, CustomizerDelegate: Customizer<T>> Customizer<T>
    for FollowCustomizer<T, ApproxType, CustomizerDelegate>
{
    fn format(&mut self, value: T) -> CustomizerOutput {
        let changed_during_update = self.update(&value);

        let final_display_value = self.display_value.clone().unwrap_or_else(|| value.clone());
        let mut remote_customization = self.customizer.format(final_display_value.clone());

        if changed_during_update {
            remote_customization.update_policy = UpdatePolicy::NextFrame;
        } else {
            remote_customization.update_policy = UpdatePolicy::Finished;
        }
        remote_customization
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use customizations::render_customizations::RenderCustomization;
    use std::thread::sleep;

    #[derive(Default, Debug, Clone)]
    struct MockDelegateCustomizer {
        formatted_value: Option<f32>,
    }

    struct MockApproximator {}
    impl Approx<f32> for MockApproximator {
        fn approximate(current: &f32, new: &f32, _delta_time: Duration) -> f32 {
            (10f32 * current + new) / 11f32
        }

        fn eq(a: &f32, b: &f32) -> bool {
            (a - b).abs() < 0.1
        }
    }

    impl Customizer<f32> for MockDelegateCustomizer {
        fn format(&mut self, value: f32) -> CustomizerOutput {
            self.formatted_value = Some(value);
            CustomizerOutput::new_finished(RenderCustomization::Multiple(vec![]))
        }
    }

    type TestFollowCustomizer = FollowCustomizer<f32, MockApproximator, MockDelegateCustomizer>;

    #[test]
    fn test_fc_update_initial_set() {
        let mut customizer = TestFollowCustomizer::default();
        let changed = customizer.update(&100.0);
        assert!(!changed, "update should return false on initial set");
        assert_eq!(customizer.display_value(), &Some(100.0));
    }

    #[test]
    fn test_fc_update_when_approximating() {
        let mut customizer = TestFollowCustomizer::default();
        customizer.update(&0.0); // Initial set
        sleep(Duration::from_millis(1)); // Ensure time passes for delta_time
        let changed = customizer.update(&1000.0);
        assert!(changed, "update should return true when approximating");
        assert!(
            customizer.display_value().unwrap() > 0.0
                && customizer.display_value().unwrap() < 1000.0
        );
    }

    #[test]
    fn test_fc_update_when_target_is_eq() {
        let mut customizer = TestFollowCustomizer::default();
        customizer.update(&100.0); // Initial set
        sleep(Duration::from_millis(1));
        let changed = customizer.update(&100.05); // Target is "eq"
        assert!(!changed, "update should return false when target is eq");
        assert_eq!(
            customizer.display_value(),
            &Some(100.05),
            "display_value should be set to target if eq"
        );
    }

    #[test]
    fn test_fc_format_initial_set_policy_finished() {
        let mut customizer = TestFollowCustomizer::default();
        let output = customizer.format(100.0);
        assert_eq!(customizer.display_value(), &Some(100.0));
        assert_eq!(customizer.customizer.formatted_value, Some(100.0));
        assert_eq!(output.update_policy, UpdatePolicy::Finished);
    }

    #[test]
    fn test_fc_format_animating_policy_next_frame() {
        let mut customizer = TestFollowCustomizer::default();
        customizer.format(0.0); // Initial set, policy Finished
        sleep(Duration::from_millis(16)); // Ensure different timestamp for next update
        let output = customizer.format(1000.0); // Start animating
        let val1 = customizer.display_value().unwrap();
        assert!(val1 > 0.0 && val1 < 1000.0, "Value {} should be between 0 and 1000", val1);

        assert_eq!(customizer.customizer.formatted_value, Some(val1));
        assert_eq!(output.update_policy, UpdatePolicy::NextFrame);
    }

    #[test]
    fn test_fc_format_settled_policy_finished() {
        let mut customizer = TestFollowCustomizer::default();
        customizer.format(0.0); // Initial value

        let target = 100.0f32;
        let mut output = CustomizerOutput::new_finished(RenderCustomization::Multiple(vec![]));
        for _ in 0..600 {
            // Simulate many frames to ensure settling
            sleep(Duration::from_millis(5));
            output = customizer.format(target);
            if output.update_policy == UpdatePolicy::Finished {
                break;
            }
        }
        assert!(
            MockApproximator::eq(&customizer.display_value().unwrap(), &target),
            "Value did not settle close to target"
        );
        // After settling, display_value should be exactly target due to the eq branch in update()
        assert_eq!(customizer.display_value(), &Some(target));
        assert_eq!(customizer.customizer.formatted_value, Some(target));
        assert_eq!(
            output.update_policy,
            UpdatePolicy::Finished,
            "Policy should be Finished after settling"
        );
    }

    #[test]
    fn test_fc_format_target_change_during_animation() {
        let mut customizer = TestFollowCustomizer::default();
        customizer.format(0.0);

        sleep(Duration::from_millis(16));
        customizer.format(1000.0); // Start animating towards 1000
        let val_towards_1000 = customizer.display_value().unwrap();

        sleep(Duration::from_millis(16));
        let output = customizer.format(500.0); // Change target to 500
        let val_towards_500 = customizer.display_value().unwrap();

        assert!(
            (val_towards_500 - val_towards_1000).signum() == (500.0 - val_towards_1000).signum()
        );

        assert_eq!(output.update_policy, UpdatePolicy::NextFrame);
    }

    #[test]
    fn test_fc_format_policy_finished_if_target_already_eq_after_init() {
        let mut customizer = TestFollowCustomizer::default();
        customizer.format(0.0); // Initial set

        sleep(Duration::from_millis(16));
        // Target is "eq" to 0.0 update(0.05) -> current=0.0, target=0.05. eq is true.
        // display_value becomes 0.05. returns false.
        // format -> changed_during_update = false. policy = Finished.
        let output = customizer.format(0.05);

        assert_eq!(customizer.display_value(), &Some(0.05));
        assert_eq!(customizer.customizer.formatted_value, Some(0.05));
        assert_eq!(output.update_policy, UpdatePolicy::Finished);
    }
}
