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
use core::fmt::Debug;
use log::warn;
use std::cmp::Ordering;
use std::ops::Mul;
use std::time::{Duration, Instant};

/// Defines behaviors for starting/stopping animations.
/// - `ValueType`: The type of the animated value.
/// - `InterpolatorType`: The type of the interpolator used to interpolate between values.
pub trait Animator<ValueType, InterpolatorType: Interpolator<ValueType>> {
    /// Returns the animation's current value.
    fn get_value(&self) -> ValueType;

    /// Starts the animation between two values.
    fn animate_between(
        &mut self,
        start_time: Instant,
        from: ValueType,
        to: ValueType,
        animation: Animations,
    );

    /// Starts the animation from the current value to a value.
    fn animate_to(&mut self, start_time: Instant, to: ValueType, animation: Animations) {
        self.animate_between(start_time, self.get_value(), to, animation)
    }

    /// Stops the animation.
    /// If the animation is already stopped, calling this method is no-op.
    /// - `stop_type`: Tells how the animation should be stopped.
    fn stop_animation(&mut self, stop_type: StopType);

    /// Checks if the animation is finished.
    fn is_animating(&self) -> bool;

    /// Updates the animation state.
    /// - `now`: The current time.
    fn update(&mut self, now: Instant) -> UpdateResult;

    /// Returns the current update request that tells when this animation should be updated.
    /// The animation can be updated earlier, in which case it will likely calculate the same state.
    fn get_update_request(&self) -> UpdateRequest;
}

/// Tells the duration after which the animation is expected to change state.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum UpdateRequest {
    /// No more state changes expected. The animation is likely stopped.
    None,
    /// The animation will likely update the value any time the next frame is rendered.
    UpdateNextFrame,
    /// The animation is only expected to update its state after the given `Duration`.
    UpdateAfter(Duration),
}

/// Define how to repeat animations.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RepeatType {
    /// Does not repeat
    NoRepeat,
    /// Repeat n times
    Repeat(u32 /* times */),
    /// Repeat infinitely
    LoopForever,
}

/// Defines how to stop an animation.
#[derive(Debug, Clone)]
pub enum StopType {
    /// Stop and set the start of the animation.
    ResetToStart,
    /// Stop and set the end of the animation.
    Complete,
    /// Stop and set the given progress.
    CompleteWithProgress(f32),
    /// Stop wherever it is keeping the current value unchanged.
    Stop,
}

impl PartialEq for StopType {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (StopType::ResetToStart, StopType::ResetToStart) => true,
            (StopType::Complete, StopType::Complete) => true,
            (StopType::Stop, StopType::Stop) => true,
            (StopType::CompleteWithProgress(a), StopType::CompleteWithProgress(b)) => {
                har_graphics_types::f32_eq(*a, *b)
            }
            _ => false,
        }
    }
}

impl Eq for StopType {}

impl std::hash::Hash for StopType {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        core::mem::discriminant(self).hash(state);
        match self {
            StopType::ResetToStart | StopType::Complete | StopType::Stop => {}
            StopType::CompleteWithProgress(progress) => {
                har_graphics_types::normalize_f32(*progress).hash(state);
            }
        }
    }
}

/// Contains various markers an animation can produce while running.
/// These markers are delivered to the caller when the animation was updated.
#[derive(Debug, Clone, Copy)]
pub enum AnimationMarker {
    /// An animation repeat marker that tells how many times this animation was repeated.
    Repeat(u128),
    /// An animation key frame marker is placed when an animation started playing the next key frame.
    /// The first key frame in an animation is considered a repeat.
    /// Not all animation types support this marker.
    KeyFrame(u128),
}

/// Defines the status of an animation after calling update on it.
#[derive(Debug, Clone, Copy)]
pub enum UpdateResult {
    /// No animation running.
    None,
    /// Animation is running.
    /// - `Option<AnimationMarker>`: An optional marker produced by the animation.
    Running(Option<AnimationMarker>),
    /// The animation stopped during the last update call.
    Stopped,
}

/// Defines an animation
/// - `ValueType`: The type of the animated value.
pub(crate) trait Animation<ValueType>: Debug + Clone {
    /// Converts the animation duration to an output state
    ///
    /// The output state contains information relevant for rendering and updates:
    /// - the animated value
    /// - the update request to tell when the next update call is expected.
    /// - the running animation status to sync animations with other events.
    ///
    /// Parameters:
    /// - `running_duration`: The Duration since the animation started.
    fn calculate(&self, running_duration: Duration) -> AnimationResult<ValueType>;

    /// Checks if the animation is complete.
    /// - `running_duration`: The Duration since the animation started.
    fn is_complete(&self, running_duration: Duration) -> bool;
}

/// Interpolates between 2 values.
pub trait Interpolator<T>: Clone {
    /// Interpolates between from-to by a given progress (0-1f).
    fn interpolate(&self, from: &T, to: &T, progress: f32) -> T;
}

/// Contains the current value and some metadata about the animation's current state.
#[derive(Debug, Clone)]
pub(crate) struct AnimationResult<ValueType>(
    pub ValueType,
    pub UpdateRequest,
    pub Option<RunningAnimationStatus>,
);

/// Contains runtime data of the currently running animation.
#[derive(Debug, Clone)]
pub(crate) struct RunningAnimationStatus {
    pub repeat_count: i128,
    pub step: u128,
}

impl RunningAnimationStatus {
    /// Create a new running animation status.
    /// Repeat count is set to -1, so the first frame in the animation will also mark a repeat event.
    /// The first animation update will mark the 0th repeat event, when it changes from -1 to 0.
    pub fn new() -> Self {
        // Using -1 as repeat count, so the first frame in the animation will also mark a repeat event.
        // Where the repeat count will be zero (but changes from -1).
        // The output AnimationMarker can only carry unsigned numbers, so it cannot send -1.
        Self { repeat_count: -1, step: 0 }
    }
    /// Updates the running animation status.
    ///
    /// - `new_status`: The new status.
    /// - Returns an optional marker produced by the animation based on status changes.
    pub fn update(&mut self, new_status: RunningAnimationStatus) -> Option<AnimationMarker> {
        if new_status.repeat_count < 0 {
            warn!("Unexpected repeat count update: {:?}. Must be >= 0.", &new_status.repeat_count);
            return None;
        }
        let result = if new_status.repeat_count > self.repeat_count {
            if new_status.repeat_count >= 0 {
                Some(AnimationMarker::Repeat(new_status.repeat_count as _))
            } else {
                // Repeat count can only be -1 before starting the animation.
                // This should never normally happen, but when it does
                None
            }
        } else if new_status.step > self.step {
            Some(AnimationMarker::KeyFrame(new_status.step))
        } else {
            None
        };

        // Using struct pattern syntax so when we add more fields
        // in this struct, we won't forget to update this section.
        let RunningAnimationStatus { repeat_count, step } = new_status;
        self.repeat_count = repeat_count;
        self.step = step;

        result
    }
}

impl UpdateResult {
    /// Calls the given function when the animation completes.
    /// - `arg`: A mutable reference to the argument to be passed to the function.
    /// - `on_fn`: The function to be called when the animation completes.
    pub fn on_complete(self, mut on_fn: impl FnMut()) -> Self {
        if let UpdateResult::Stopped = &self {
            on_fn();
        }
        self
    }

    /// Calls the given function when no animation is running.
    /// - `arg`: A mutable reference to the argument to be passed to the function.
    /// - `on_fn`: The function to be called when no animation is running.
    pub fn on_nothing_running(self, mut on_fn: impl FnMut()) -> Self {
        match &self {
            UpdateResult::None | UpdateResult::Stopped => {
                on_fn();
            }
            _ => {
                // no-op
            }
        }
        self
    }

    /// Calls the given function when the animation is running.
    /// - `arg`: A mutable reference to the argument to be passed to the function.
    /// - `on_fn`: The function to be called when the animation is running.
    pub fn on_animation_in_progress(self, mut on_fn: impl FnMut(Option<AnimationMarker>)) -> Self {
        if let UpdateResult::Running(marker) = &self {
            on_fn(*marker);
        }
        self
    }

    /// Calls the given function when the animation produced a marker.
    /// - `arg`: A mutable reference to the argument to be passed to the function.
    /// - `on_fn`: The function to be called when the animation produced a marker.
    pub fn on_animation_marker(self, mut on_fn: impl FnMut(AnimationMarker)) -> Self {
        if let UpdateResult::Running(Some(marker)) = &self {
            on_fn(*marker);
        }
        self
    }
}

impl From<Option<UpdateRequest>> for UpdateRequest {
    fn from(value: Option<UpdateRequest>) -> Self {
        match value {
            None => UpdateRequest::None,
            Some(request) => request,
        }
    }
}

impl PartialOrd for UpdateRequest {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for UpdateRequest {
    fn cmp(&self, other: &Self) -> Ordering {
        match &self {
            UpdateRequest::None => match other {
                UpdateRequest::None => Ordering::Equal,
                UpdateRequest::UpdateNextFrame => Ordering::Greater,
                UpdateRequest::UpdateAfter(_) => Ordering::Greater,
            },
            UpdateRequest::UpdateNextFrame => match other {
                UpdateRequest::None => Ordering::Less,
                UpdateRequest::UpdateNextFrame => Ordering::Equal,
                UpdateRequest::UpdateAfter(_) => Ordering::Less,
            },
            UpdateRequest::UpdateAfter(duration) => match other {
                UpdateRequest::None => Ordering::Less,
                UpdateRequest::UpdateNextFrame => Ordering::Greater,
                UpdateRequest::UpdateAfter(other_duration) => duration.cmp(other_duration),
            },
        }
    }
}

impl RepeatType {
    /// Repeats the duration based on the repeat type and calculates the total duration.
    /// In case `duration` is ``RepeatType::LoopForever`, the result will be `Duration::MAX`.
    pub fn total_duration(&self, duration: Duration) -> Duration {
        match &self {
            RepeatType::NoRepeat => {
                // No repeat, return the original duration.
                duration
            }
            RepeatType::Repeat(times) => {
                // Repeat for the specified number of times.
                duration.mul(*times)
            }
            RepeatType::LoopForever => Duration::MAX,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_animation_status_returns_first_repeat_marker() {
        let mut status = RunningAnimationStatus::new();
        let marker = status
            .update(RunningAnimationStatus { repeat_count: 0, step: 0 })
            .expect("Marker must be returned");
        assert_eq!(status.repeat_count, 0);
        assert_eq!(status.step, 0);
        if let AnimationMarker::Repeat(num_repeat) = marker {
            assert_eq!(num_repeat, 0);
        } else {
            panic!("Marker must be a repeat marker");
        }
    }

    #[test]
    fn running_animation_status_returns_step_marker() {
        let mut status = RunningAnimationStatus::new();
        // Make a correct first update
        status.update(RunningAnimationStatus { repeat_count: 0, step: 0 });
        // Then change the steps
        let marker = status
            .update(RunningAnimationStatus { repeat_count: 0, step: 1 })
            .expect("Marker must be returned");
        assert_eq!(status.repeat_count, 0);
        assert_eq!(status.step, 1);
        if let AnimationMarker::KeyFrame(num_step) = marker {
            assert_eq!(num_step, 1);
        } else {
            panic!("Marker must be a step marker");
        }
    }

    #[test]
    fn running_animation_status_returns_repeat_marker_when_both_change() {
        let mut status = RunningAnimationStatus::new();
        // Make a correct first update
        status.update(RunningAnimationStatus { repeat_count: 0, step: 0 });
        // Then change the steps
        let marker = status
            .update(RunningAnimationStatus { repeat_count: 1, step: 1 })
            .expect("Marker must be returned");
        assert_eq!(status.repeat_count, 1);
        assert_eq!(status.step, 1);
        if let AnimationMarker::Repeat(num_repeat) = marker {
            assert_eq!(num_repeat, 1);
        } else {
            panic!("Marker must be a repeat marker");
        }
    }

    #[test]
    pub fn update_request_ord() {
        assert!(UpdateRequest::UpdateNextFrame < UpdateRequest::None);
        assert!(
            UpdateRequest::UpdateAfter(Duration::from_millis(100))
                < UpdateRequest::UpdateAfter(Duration::from_millis(200))
        );
        assert!(UpdateRequest::None > UpdateRequest::UpdateNextFrame);
    }

    #[test]
    fn test_running_animation_status_update_negative_repeat() {
        let mut status = RunningAnimationStatus::new();
        let marker = status.update(RunningAnimationStatus { repeat_count: -1, step: 0 });
        assert!(marker.is_none());
    }

    #[test]
    fn running_animation_status_returns_no_marker_when_no_change() {
        let mut status = RunningAnimationStatus::new();
        status.update(RunningAnimationStatus { repeat_count: 0, step: 0 });
        let marker = status.update(RunningAnimationStatus { repeat_count: 0, step: 0 });
        assert!(marker.is_none());
    }

    #[test]
    fn test_update_request_from_option() {
        let req: UpdateRequest = Some(UpdateRequest::UpdateNextFrame).into();
        assert_eq!(req, UpdateRequest::UpdateNextFrame);

        let req_none: UpdateRequest = None.into();
        assert_eq!(req_none, UpdateRequest::None);
    }

    #[test]
    fn test_update_result_on_complete() {
        let mut called = false;
        let result = UpdateResult::Stopped;
        result.on_complete(|| called = true);
        assert!(called);

        let mut called = false;
        let result = UpdateResult::None;
        result.on_complete(|| called = true);
        assert!(!called);
    }

    #[test]
    fn test_update_result_on_nothing_running() {
        let mut called = false;
        let result = UpdateResult::None;
        result.on_nothing_running(|| called = true);
        assert!(called);

        let mut called = false;
        let result = UpdateResult::Stopped;
        result.on_nothing_running(|| called = true);
        assert!(called);

        let mut called = false;
        let result = UpdateResult::Running(None);
        result.on_nothing_running(|| called = true);
        assert!(!called);
    }

    #[test]
    fn test_update_result_on_animation_in_progress() {
        let mut called = false;
        let result = UpdateResult::Running(None);
        result.on_animation_in_progress(|_| called = true);
        assert!(called);

        let mut called = false;
        let result = UpdateResult::None;
        result.on_animation_in_progress(|_| called = true);
        assert!(!called);
    }

    #[test]
    fn test_update_result_on_animation_marker() {
        let mut called = false;
        let result = UpdateResult::Running(Some(AnimationMarker::Repeat(0)));
        result.on_animation_marker(|_| called = true);
        assert!(called);

        let mut called = false;
        let result = UpdateResult::Running(None);
        result.on_animation_marker(|_| called = true);
        assert!(!called);
    }

    #[test]
    fn test_repeat_type_total_duration() {
        let duration = Duration::from_millis(100);
        assert_eq!(RepeatType::NoRepeat.total_duration(duration), duration);
        assert_eq!(RepeatType::Repeat(2).total_duration(duration), duration.mul(2));
        assert_eq!(RepeatType::LoopForever.total_duration(duration), Duration::MAX);
    }

    #[test]
    fn running_animation_status_returns_no_marker_when_step_decreases() {
        let mut status = RunningAnimationStatus::new();
        status.update(RunningAnimationStatus { repeat_count: 0, step: 1 });
        let marker = status.update(RunningAnimationStatus { repeat_count: 0, step: 0 });
        assert!(marker.is_none());
    }
}
