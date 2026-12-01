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
use log::trace;
use std::ops::{Add, Mul, Sub};
use std::time::Duration;

/// A key frame animation will play a series of steps, where each step will produce a single value
/// then wait for a given time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyFrameAnimation {
    steps: Box<[KeyFrame]>,
    steps_duration: Duration,
    repeat_type: RepeatType,
    total_duration: Duration,
}

impl KeyFrameAnimation {
    /// Creates a new StepsAnimation.
    /// - `steps`: The steps the animation needs to play.
    /// - `repeat_type`: The type of repeat.
    pub fn new(steps: Vec<KeyFrame>, repeat_type: RepeatType) -> Self {
        let steps_duration = Self::aggregate_steps_duration(&steps);
        trace!(
            "Created key frame animation with total duration: {:?}ms",
            steps_duration.as_millis()
        );
        Self {
            steps: steps.into_boxed_slice(),
            total_duration: repeat_type.total_duration(steps_duration),
            repeat_type,
            steps_duration,
        }
    }

    fn aggregate_steps_duration(steps: &[KeyFrame]) -> Duration {
        let mut total_duration = Duration::from_millis(0);
        for step in steps {
            total_duration = total_duration.add(step.duration);
        }
        total_duration
    }
}

impl Animation<f32> for KeyFrameAnimation {
    // Converts duration to 0-1f interval. It takes duration, repeat into account.
    fn calculate(&self, running_duration: Duration) -> AnimationResult<f32> {
        let mut duration_in_current_repeat = running_duration;
        let mut current_status = RunningAnimationStatus::new();

        // in case repeat is set, calculate position in steps.
        match &self.repeat_type {
            RepeatType::NoRepeat => {
                // no op
            }
            RepeatType::Repeat(times) => {
                let complete_times: i128 =
                    (running_duration.as_millis() / self.steps_duration.as_millis()) as _;
                if complete_times <= *times as _ {
                    // remove the time for already completed series, so we can handle this as if it was just started.
                    duration_in_current_repeat =
                        duration_in_current_repeat.sub(self.steps_duration.mul(complete_times as _))
                }
                current_status.repeat_count = complete_times;
            }
            RepeatType::LoopForever => {
                let complete_times: i128 =
                    (running_duration.as_millis() / self.steps_duration.as_millis()) as _;
                current_status.repeat_count = complete_times;

                duration_in_current_repeat = Duration::from_millis(
                    (duration_in_current_repeat.as_millis() % self.steps_duration.as_millis()) as _,
                );
            }
        }

        let mut iter = self.steps.iter();
        let mut value = None;

        while value.is_none() {
            value = match iter.next() {
                // no more steps
                None => {
                    trace!("Reached the end of steps. Animation must be completed.");

                    Some(AnimationResult(
                        self.steps.last().expect("No last item in animation steps.").value,
                        UpdateRequest::None,
                        Some(current_status.clone()),
                    ))
                }
                Some(step) => {
                    // Checking if the current step from the iterator is already in the past.
                    if let Some(remaining_after_step) =
                        duration_in_current_repeat.checked_sub(step.duration)
                    {
                        duration_in_current_repeat = remaining_after_step;
                        current_status.step += 1;
                        trace!(
                            "Skipping step with remaining: {}ms",
                            duration_in_current_repeat.as_millis()
                        );
                        // we still have time, this isn't the selected step. no value
                        None
                    } else {
                        // This is the step we are in
                        let update_request = step
                            .duration
                            .checked_sub(duration_in_current_repeat)
                            .map(UpdateRequest::UpdateAfter)
                            .unwrap_or_else(|| UpdateRequest::None);
                        trace!(
                            "Found step with value: {} at duration: {}ms. Update request: {:?}",
                            step.value.clone(),
                            running_duration.as_millis(),
                            &update_request
                        );
                        Some(AnimationResult(
                            step.value,
                            update_request,
                            Some(current_status.clone()),
                        ))
                    }
                }
            }
        }
        // Safe to expect because we checked above.
        value.expect("No value found. This should not happen.")
    }

    fn is_complete(&self, running_duration: Duration) -> bool {
        self.total_duration.le(&running_duration)
    }
}

/// A Key frame defines a certain fixed value (0-1.0) as a percentage between start-end states,
/// and a duration for this frame.
#[derive(Debug, Clone)]
pub struct KeyFrame {
    value: f32,
    duration: Duration,
}

impl PartialEq for KeyFrame {
    fn eq(&self, other: &Self) -> bool {
        f32_eq(self.value, other.value) && self.duration == other.duration
    }
}

impl Eq for KeyFrame {}

impl std::hash::Hash for KeyFrame {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        normalize_f32(self.value).hash(state);
        self.duration.hash(state);
    }
}

impl KeyFrame {
    /// Creates a new keyframe
    pub fn new(value: f32, duration: Duration) -> Self {
        Self { value, duration }
    }
}

/// Tests for StepsAnimation.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_animation_completes_after_duration_single_step() {
        let animation = KeyFrameAnimation::new(
            vec![KeyFrame::new(1.0, Duration::from_millis(100))],
            RepeatType::NoRepeat,
        );
        assert!(!animation.is_complete(Duration::from_millis(0)));
        assert!(animation.is_complete(Duration::from_millis(100)));
    }

    #[test]
    fn test_animation_completes_after_duration_multiple_step() {
        let steps = vec![
            KeyFrame::new(1.0, Duration::from_millis(100)),
            KeyFrame::new(1.0, Duration::from_millis(100)),
        ];
        let animation = KeyFrameAnimation::new(steps, RepeatType::NoRepeat);
        assert!(!animation.is_complete(Duration::from_millis(0)));
        assert!(animation.is_complete(Duration::from_millis(200)));
    }

    #[test]
    fn test_animation_repeats() {
        let steps = vec![KeyFrame::new(1.0, Duration::from_millis(100))];
        let animation = KeyFrameAnimation::new(steps, RepeatType::Repeat(1));
        let duration_after_first_repeat = Duration::from_millis(101);
        let result = animation.calculate(duration_after_first_repeat);
        let data = result.2.expect("Must have data");
        assert_eq!(data.repeat_count, 1, "Must have 1 repeat");
        assert!(animation.is_complete(animation.total_duration.add(Duration::from_millis(1))));
    }

    #[test]
    fn test_animation_steps() {
        let steps = vec![
            KeyFrame::new(1.0, Duration::from_millis(100)),
            KeyFrame::new(0.0, Duration::from_millis(100)),
        ];
        let animation = KeyFrameAnimation::new(steps, RepeatType::Repeat(1));
        let duration_after_first_repeat = Duration::from_millis(101);
        let result = animation.calculate(duration_after_first_repeat);
        let data = result.2.expect("Must have data");
        assert_eq!(data.repeat_count, 0, "Must have 1 repeat");
        assert_eq!(data.step, 1, "Must have 1 repeat");
        assert!(animation.is_complete(animation.total_duration.add(Duration::from_millis(1))));
    }

    #[test]
    fn test_animation_loop_forever() {
        let steps = vec![
            KeyFrame::new(1.0, Duration::from_millis(100)),
            KeyFrame::new(0.0, Duration::from_millis(100)),
        ];
        let animation = KeyFrameAnimation::new(steps, RepeatType::LoopForever);
        let result = animation.calculate(Duration::from_millis(250));
        assert_eq!(result.0, 1.0);
        let data = result.2.expect("Must have data");
        assert_eq!(data.repeat_count, 1);
    }

    #[test]
    #[should_panic(expected = "No last item in animation steps.")]
    fn test_key_frame_animation_with_no_steps_panics() {
        let steps = vec![];
        let animation = KeyFrameAnimation::new(steps, RepeatType::NoRepeat);
        animation.calculate(Duration::from_millis(100));
    }

    #[test]
    fn test_animation_repeats_finished() {
        let steps = vec![KeyFrame::new(1.0, Duration::from_millis(100))];
        let animation = KeyFrameAnimation::new(steps, RepeatType::Repeat(1));
        let duration_after_first_repeat = Duration::from_millis(201);
        let result = animation.calculate(duration_after_first_repeat);
        let data = result.2.expect("Must have data");
        assert_eq!(data.repeat_count, 2, "Must have 2 repeats");
        assert!(animation.is_complete(duration_after_first_repeat));
    }

    #[test]
    fn test_key_frame_animation_zero_duration_step() {
        let steps = vec![
            KeyFrame::new(0.5, Duration::from_millis(100)),
            KeyFrame::new(1.0, Duration::from_millis(0)),
        ];
        let animation = KeyFrameAnimation::new(steps, RepeatType::NoRepeat);

        let result = animation.calculate(Duration::from_millis(100));
        assert_eq!(result.0, 1.0);
        assert!(matches!(result.1, UpdateRequest::None));

        assert!(animation.is_complete(Duration::from_millis(100)));
    }
}
