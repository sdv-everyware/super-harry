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

use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;

/// Describes what should happen if a stream is interrupted by a higher priority one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OverrunBehavior {
    /// Cancel the stream and do not resume.
    Cancel,
    /// Pause the stream and resume when the interrupting stream is finished.
    PauseAndResume,
}

/// Defines interruption behaviors of a stream. e.g. if a stream is set to PlayImmediately, interrupted streams are not allowed to fade-out.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Urgency {
    /// Stream has default urgency, and can be interrupted by higher priority streams.
    Standard,
    /// Stream is played immediately, interrupting any other playback.
    PlayImmediately,
}

/// Priority of a stream (higher is played first).
pub type StreamPriority = u32;

/// Describes behavior for a stream playing on repeat.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StreamRepeatBehavior {
    /// Plays the stream the given number of times.
    PlayNTimes(u32),
    /// Plays the stream on repeat for the given duration (Streams are not interrupted at the end of the duration, but will not be repeated after it has elapsed).
    Duration(Duration),
    /// Plays the stream on repeat until a call is made to stop playback.
    Forever,
}

/// Stream effects are options which affect and modify the data being played, diverging
/// from the original asset data.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct StreamEffects {
    /// Fades in Asset data (linearly scaled amplification), creating a smooth start of the stream.
    pub fade_in: Option<Duration>,
    /// Fades out Asset data (linearly scaled amplification) at end of stream, providing a smooth
    /// end to the stream.
    pub fade_out: Option<Duration>,
    /// Crops the asset at a certain duration, ending the playback early.
    /// Note: Audio will still play full audio chunks, with up to one chunk overflowing configured
    /// duration.
    pub crop_duration: Option<Duration>,
}

impl StreamEffects {
    /// Helper to check if any stream effects are defined.
    pub fn has_effect(&self) -> bool {
        self.fade_in.is_some() || self.fade_out.is_some() || self.crop_duration.is_some()
    }
}

impl Default for StreamEffects {
    /// Default implementation for StreamEffects, with no effects defined.
    fn default() -> Self {
        StreamEffects { fade_in: None, fade_out: None, crop_duration: None }
    }
}

/// Specification for behaviors of an audio stream.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct AudioStreamBehaviors {
    /// What should happen if the stream is interrupted for a higher priority stream.
    /// e.g. should the stream be cancelled or resume later.
    pub overrun_behavior: OverrunBehavior,

    /// Urgency, if interrupted streams are allowed to "fade-out", or if the stream should
    /// urgently disrupt any other playback.
    pub urgency: Urgency,

    /// Priority for the stream, determining which stream should play first.
    pub priority: StreamPriority,

    /// Descriptor if a stream should be played on repeat.
    pub repeat_behavior: Option<StreamRepeatBehavior>,

    /// Additional effects applied to the streamed asset.
    pub effects: StreamEffects,

    /// Volume, if the stream should play at a specific volume.
    pub override_volume: Option<VolumeMillibel>,

    /// Spatialization, if the stream should play with specific spatialization.
    pub override_spatialization: Option<Spatialization>,
}

impl Default for AudioStreamBehaviors {
    /// Default implementation for AudioStreamBehaviors.
    fn default() -> Self {
        AudioStreamBehaviors {
            // Stream should be cancelled if interrupted
            overrun_behavior: OverrunBehavior::Cancel,
            // Stream has default urgency
            urgency: Urgency::Standard,
            // Stream has lowest possible priority
            priority: 0,
            // Stream should not repeat (it's played 1 time).
            repeat_behavior: None,
            // There are no stream effects per default.
            effects: StreamEffects::default(),
            // No custom volume.
            override_volume: None,
            // No custom spatialization.
            override_spatialization: None,
        }
    }
}
