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

use std::sync::OnceLock;

use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::error::Error;

use log::info;
use tinyalsa_audio::tinyalsa_channel_extrapolating_api::InputChannels;
pub use tinyalsa_audio::tinyalsa_channel_extrapolating_api::TinyalsaChannelExtrapolatingApi;
use tinyalsa_audio::TinyalsaAudioApi as PlatformAudioApi;
pub use tinyalsa_audio::TinyalsaAudioDevice as PlatformAudioDevice;
pub use tinyalsa_audio::TinyalsaFlushCompletionToken as PlatformFlushCompletionToken;
pub use tinyalsa_audio::TinyalsaPlaybackMetadata as PlatformPlaybackMetadata;

const SINGLE_MONO_CONFIG: &str = include_str!("1-mono-pcm-audio-device-config.json");
const SINGLE_STEREO_CONFIG: &str = include_str!("1-stereo-pcm-audio-device-config.json");
const THREE_MONO_CONFIG: &str = include_str!("3-mono-pcm-audio-device-config.json");

/// Android uses three audio devices if available (e.g. Osprey). Otherwise it falls back to single-device mode.
#[derive(Debug)]
enum DeviceMode {
    ThreeMono,
    SingleMono,
    SingleStereo,
}

/// Cache for the device mode, so that config validation only has to be done once.
static MODE: OnceLock<Option<DeviceMode>> = OnceLock::new();

/// Gets the first valid audio device config mode.
fn get_device_mode() -> Option<DeviceMode> {
    let configs = vec![
        (DeviceMode::ThreeMono, THREE_MONO_CONFIG),
        (DeviceMode::SingleMono, SINGLE_MONO_CONFIG),
        (DeviceMode::SingleStereo, SINGLE_STEREO_CONFIG),
    ];
    for (mode, config) in configs {
        match tinyalsa_audio::validate_config(config) {
            Ok(_) => {
                return Some(mode);
            }
            Err(err) => {
                info!(
                    "Audio Mode {:?} failed validation, trying different configs: {:?}",
                    mode, err
                );
            }
        }
    }
    None
}

/// A factory for creating audio APIs.
pub struct PlatformAudioApiFactory {}

/// API Factory which uses basic device discovery to determine which audio device config to use.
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
        let Some(mode) = MODE.get_or_init(get_device_mode) else {
            return Err(Error::from("There was no device config matching hardware"));
        };
        match mode {
            DeviceMode::ThreeMono => Ok(Box::new(PlatformAudioApi::from_device_config(
                THREE_MONO_CONFIG,
                PlaybackMode::Blocking,
            )?)),
            DeviceMode::SingleMono => Ok(Box::new(PlatformAudioApi::from_device_config(
                SINGLE_MONO_CONFIG,
                PlaybackMode::Blocking,
            )?)),
            DeviceMode::SingleStereo => {
                Ok(Box::new(TinyalsaChannelExtrapolatingApi::from_device_config(
                    SINGLE_STEREO_CONFIG,
                    InputChannels::Mono,
                    PlaybackMode::Blocking,
                )?))
            }
        }
    }

    fn audio_bus(audio_bus: AudioBus) -> Result<AudioDeviceId, Error> {
        let Some(mode) = MODE.get_or_init(get_device_mode) else {
            return Err(Error::from("There was no device config matching hardware"));
        };
        match mode {
            DeviceMode::ThreeMono => match audio_bus {
                AudioBus::Default => Ok(AudioDeviceId::new("default_device")),
                AudioBus::Safety => Ok(AudioDeviceId::new("safety")),
                AudioBus::External => Ok(AudioDeviceId::new("external")),
            },
            // In single device mode, all playback is played on the default device.
            DeviceMode::SingleMono | DeviceMode::SingleStereo => match audio_bus {
                AudioBus::Default => Ok(AudioDeviceId::new("default_device")),
                AudioBus::Safety => Ok(AudioDeviceId::new("default_device")),
                AudioBus::External => Ok(AudioDeviceId::new("default_device")),
            },
        }
    }
}
