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

use crate::audio::assets::initialize_assets;
use crate::configuration::ChimeConfigFile;
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_audio::AudioManager;
use har_audio::AudioManagerConfig;
use har_audio::FadeOutConfig;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;
use log::info;
use std::collections::HashSet;
use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_MIN_VOLUME: VolumeMillibel = VolumeMillibel::new(8_000);

/// Initializes the audio manager.
pub fn initialize_audio_manager<
    PlatformAudioApiFactory: AudioApiFactory<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync,
    PlatformFlushCompletionToken: Debug,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
>(
    chime_config: ChimeConfigFile,
    performance_monitor: Option<PerformanceMonitor>,
) -> Result<
    AudioManager<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        MetadataProvider,
    >,
    Error,
> {
    let api: Arc<
        dyn AudioApi<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>,
    > = Arc::from(PlatformAudioApiFactory::initialize_api()?);
    let audio_manager = AudioManager::<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        MetadataProvider,
    >::new(
        Arc::clone(&api),
        AudioManagerConfig {
            poll_interval: Some(Duration::from_millis(1)),
            playback_queue_size: 10,
            thread_max_yield_period: Duration::from_secs(30),
            default_fade_out_config: FadeOutConfig {
                fade_out_duration: Duration::from_millis(100),
            },
        },
        performance_monitor,
    )?;

    // Note that more than one audio bus in Harry can point to the same audio device, hence mapped
    // device IDs here are collected into a HashSet for de-duplication.
    let device_ids: HashSet<AudioDeviceId> =
        vec![AudioBus::Default, AudioBus::Safety, AudioBus::External]
            .into_iter()
            .filter_map(|audio_bus| PlatformAudioApiFactory::audio_bus(audio_bus).ok())
            .collect();

    for device_id in device_ids {
        let Some(device) = api.get_audio_device(&device_id)? else {
            return Err(Error::from(format!("Failed to get audio device {:?}", device_id)));
        };
        let current_volume = api.get_volume_millibel(&device)?;
        if current_volume < DEFAULT_MIN_VOLUME {
            api.set_volume_millibel(&device, DEFAULT_MIN_VOLUME)?;
        }

        audio_manager.start_device(&device_id)?;
    }

    initialize_assets(&audio_manager, chime_config)?;

    info!("Audio Initialized: {:#?}", audio_manager);
    Ok(audio_manager)
}
