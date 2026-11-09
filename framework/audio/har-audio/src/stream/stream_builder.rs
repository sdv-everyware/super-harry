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

use std::sync::mpsc::Sender;
use std::sync::Arc;

use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;

use crate::assets::AudioAsset;
use har_platform_api::error::Error;

use super::stream::AudioStream;
use super::stream_behaviors::AudioStreamBehaviors;
use super::stream_behaviors::OverrunBehavior;
use super::stream_behaviors::StreamPriority;
use super::stream_behaviors::StreamRepeatBehavior;
use super::stream_behaviors::Urgency;
use super::stream_events::AudioStreamEvent;
use std::time::Duration;

/// Builder for creating `AudioStream` instances.
///
/// This builder provides a fluent API to configure various properties of an audio stream,
/// such as its associated asset, playback device, event handling, and stream behaviors
/// (e.g., looping, fading, priority).
#[derive(Debug)]
pub struct AudioStreamBuilder {
    /// The ID of the audio device to play the stream on.
    pub device_id: AudioDeviceId,
    /// The audio asset to be played.
    pub asset: Arc<dyn AudioAsset>,
    /// An optional sender channel for receiving `AudioStreamEvent`s related to this stream.
    pub event_sender: Option<Sender<AudioStreamEvent>>,
    /// Defines the behaviors and effects applied to the audio stream.
    pub stream_behaviors: AudioStreamBehaviors,
}

/// Due to the number of parameters for a stream, this builder provides a fluent API
/// to override default behaviors.
impl AudioStreamBuilder {
    /// Creates a new `AudioStreamBuilder` with default behaviors.
    pub fn new(device_id: AudioDeviceId, asset: Arc<dyn AudioAsset>) -> Self {
        Self::with_behaviors(device_id, asset, AudioStreamBehaviors::default())
    }

    /// Creates a new `AudioStreamBuilder` with specified initial behaviors.
    pub fn with_behaviors(
        device_id: AudioDeviceId,
        asset: Arc<dyn AudioAsset>,
        stream_behaviors: AudioStreamBehaviors,
    ) -> Self {
        AudioStreamBuilder { device_id, asset, event_sender: None, stream_behaviors }
    }

    /// Overrides all behaviors with a full behaviors struct.
    pub fn set_all_behaviors(mut self, stream_behaviors: AudioStreamBehaviors) -> Self {
        self.stream_behaviors = stream_behaviors;
        self
    }

    /// Sets the behavior for when a stream overruns (e.g., due to system load).
    pub fn set_overrun_behavior(mut self, overrun_behavior: OverrunBehavior) -> Self {
        self.stream_behaviors.overrun_behavior = overrun_behavior;
        self
    }

    /// Sets the urgency of the stream, influencing its scheduling.
    pub fn set_urgency(mut self, urgency: Urgency) -> Self {
        self.stream_behaviors.urgency = urgency;
        self
    }

    /// Sets the priority of the stream, used for resolving playback conflicts.
    pub fn set_priority(mut self, priority: StreamPriority) -> Self {
        self.stream_behaviors.priority = priority;
        self
    }

    /// Sets the fade-in duration for the stream.
    pub fn set_fade_in(mut self, fade_in: Duration) -> Self {
        self.stream_behaviors.effects.fade_in = Some(fade_in);
        self
    }

    /// Sets the fade-out duration for the stream.
    pub fn set_fade_out(mut self, fade_out: Duration) -> Self {
        self.stream_behaviors.effects.fade_out = Some(fade_out);
        self
    }

    /// Sets a duration to crop the audio asset to.
    /// Playback will stop after this duration, regardless of the asset's actual length.
    pub fn set_crop_duration(mut self, crop_asset: Duration) -> Self {
        self.stream_behaviors.effects.crop_duration = Some(crop_asset);
        self
    }

    /// Sets the repeat behavior for the stream (e.g., loop indefinitely, loop N times).
    pub fn set_repeat_behavior(mut self, repeat_behavior: StreamRepeatBehavior) -> Self {
        self.stream_behaviors.repeat_behavior = Some(repeat_behavior);
        self
    }

    /// Overrides the default volume for this stream.
    pub fn override_volume(mut self, volume: VolumeMillibel) -> Self {
        self.stream_behaviors.override_volume = Some(volume);
        self
    }

    /// Overrides the default spatialization for this stream.
    pub fn override_spatialization(mut self, spatialization: Spatialization) -> Self {
        self.stream_behaviors.override_spatialization = Some(spatialization);
        self
    }

    /// Adds a sender channel for receiving `AudioStreamEvent`s related to this stream.
    pub fn add_event_channel(mut self, sender: Sender<AudioStreamEvent>) -> Self {
        self.event_sender = Some(sender);
        self
    }

    /// Consumes the builder and creates an `AudioStream` instance.
    pub fn build(self) -> Result<AudioStream, Error> {
        AudioStream::from_builder(self)
    }
}
