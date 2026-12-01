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

use crate::api::{Animation, AnimationResult};
use crate::key_frame_animation::KeyFrameAnimation;
use crate::smooth_animation::SmoothAnimation;
use std::time::Duration;

/// Lists all animations that are supported by this implementation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Animations {
    /// Produces animation frames with a smooth progression along a curve.
    Smooth(SmoothAnimation),
    /// Produces animation frames based on a pre-defined set of keyframes.
    KeyFrame(KeyFrameAnimation),
}

impl Animation<f32> for Animations {
    fn calculate(&self, running_duration: Duration) -> AnimationResult<f32> {
        match &self {
            Animations::Smooth(animation) => animation.calculate(running_duration),
            Animations::KeyFrame(animation) => animation.calculate(running_duration),
        }
    }

    fn is_complete(&self, running_duration: Duration) -> bool {
        match &self {
            Animations::Smooth(animation) => animation.is_complete(running_duration),
            Animations::KeyFrame(animation) => animation.is_complete(running_duration),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::RepeatType;
    use crate::key_frame_animation::KeyFrame;
    use crate::smooth_animation::{Easing, SmoothAnimation};

    #[test]
    fn test_animations_smooth() {
        let animation = Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::NoRepeat,
            Easing::linear(),
        ));

        assert!(!animation.is_complete(Duration::from_millis(99)));
        assert!(animation.is_complete(Duration::from_millis(100)));

        let result = animation.calculate(Duration::from_millis(50));
        assert_eq!(result.0, 0.5);
    }

    #[test]
    fn test_animations_keyframe() {
        let animation = Animations::KeyFrame(KeyFrameAnimation::new(
            vec![
                KeyFrame::new(0.0, Duration::from_millis(100)),
                KeyFrame::new(1.0, Duration::from_millis(100)),
            ],
            RepeatType::NoRepeat,
        ));

        assert!(!animation.is_complete(Duration::from_millis(199)));
        assert!(animation.is_complete(Duration::from_millis(200)));

        let result = animation.calculate(Duration::from_millis(150));
        assert_eq!(result.0, 1.0);
    }
}
