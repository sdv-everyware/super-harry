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

use crate::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use crate::audio::v2::AudioApi;
use crate::audio::v2::AudioDeviceId;
use crate::error::Error;
use std::fmt::Debug;

/// Representation of an audio subsystem.
///
/// The reference vehicle hardware discussed in implementation has three separate audio
/// system in order to meet safety requirements.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum AudioBus {
    /// The default speakers inside the vehicle
    Default,
    /// Additional speaker system in the vehicle which ensure low latency and
    /// availability for safety critical audio.
    Safety,
    /// External facing speaker system, used for things like ensuring minimal noise level of EVs.
    External,
}

/// Static functions used to manage Audio Instantiation and hardware mapping.
pub trait AudioApiFactory<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync,
    FlushCompletionToken: Debug,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
>
{
    /// Creates a new instance of the api.
    fn initialize_api() -> Result<
        Box<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
        Error,
    >;

    /// Returns a bus ID to use for Audio Playback
    fn audio_bus(audio_bus: AudioBus) -> Result<AudioDeviceId, Error>;
}
