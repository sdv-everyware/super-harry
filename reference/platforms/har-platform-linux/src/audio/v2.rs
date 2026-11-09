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

use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::error::Error;

use log::warn;
use tinyalsa_audio::tinyalsa_channel_extrapolating_api::InputChannels;
pub use tinyalsa_audio::tinyalsa_channel_extrapolating_api::TinyalsaChannelExtrapolatingApi as PlatformAudioApi;
pub use tinyalsa_audio::TinyalsaAudioDevice as PlatformAudioDevice;
pub use tinyalsa_audio::TinyalsaFlushCompletionToken as PlatformFlushCompletionToken;
pub use tinyalsa_audio::TinyalsaPlaybackMetadata as PlatformPlaybackMetadata;

/// Factory for creating the platform audio API.
pub struct PlatformAudioApiFactory {}

const AUDIO_DEVICE_CONFIG: &str = include_str!("linux-audio-device-config.json");
const AUDIO_DEVICE_CONFIG_WITH_VOLUME: &str =
    include_str!("linux-audio-device-config-with-volume.json");

impl AudioApiFactory<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>
    for PlatformAudioApiFactory
{
    fn initialize_api() -> Result<
        Box<
            dyn AudioApi<
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
            >,
        >,
        Error,
    > {
        match tinyalsa_audio::validate_config(AUDIO_DEVICE_CONFIG_WITH_VOLUME) {
            Ok(_) => {
                return Ok(Box::new(PlatformAudioApi::from_device_config(
                    AUDIO_DEVICE_CONFIG_WITH_VOLUME,
                    InputChannels::Mono,
                    PlaybackMode::Blocking,
                )?))
            }
            Err(err) => {
                warn!("Audio Config with volume controls failed validation: {:?}. Falling back to audio without volume control", err);
            }
        };
        Ok(Box::new(PlatformAudioApi::from_device_config(
            AUDIO_DEVICE_CONFIG,
            InputChannels::Mono,
            PlaybackMode::Blocking,
        )?))
    }

    /// For reference, on Linux there is only a single "default_device" audio bus used for playback.
    fn audio_bus(audio_bus: AudioBus) -> Result<AudioDeviceId, Error> {
        match audio_bus {
            AudioBus::Default => Ok(AudioDeviceId::new("default_device")),
            _ => Err(Error::from(
                "Linux Audio IMPL currently only supports playback on default device.",
            )),
        }
    }
}
