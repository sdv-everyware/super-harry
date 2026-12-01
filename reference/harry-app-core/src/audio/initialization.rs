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
    PlatformAudioApiFactory,
    PlatformAudioDevice,
    PlatformFlushCompletionToken,
    PlatformPlaybackMetadata,
    PerformanceMonitor,
    MetadataProvider,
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
>
where
    PlatformAudioApiFactory: AudioApiFactory<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
    >,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync,
    PlatformFlushCompletionToken: Debug,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
{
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
        if api.get_audio_device(&device_id)?.is_none() {
            return Err(Error::from(format!("Failed to get audio device {:?}", device_id)));
        }

        audio_manager.start_device(&device_id)?;
    }

    initialize_assets(&audio_manager, chime_config)?;

    info!("Audio Initialized: {:#?}", audio_manager);
    Ok(audio_manager)
}

/// Helper function to check device readiness and enforce DEFAULT_MIN_VOLUME
/// for all audio devices with volume control, and notify SideEffectsProcessor
/// with optional startup chime.
pub fn run_audio_initialization<
    PlatformAudioApiFactory,
    PlatformAudioDevice,
    PlatformFlushCompletionToken,
    PlatformPlaybackMetadata,
>(
    api: &Arc<
        dyn AudioApi<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>,
    >,
) -> Result<(), Error>
where
    PlatformAudioApiFactory: AudioApiFactory<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
    >,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
{
    const MAX_DEVICE_REATTEMPTS: usize = 20;
    const AUDIO_DEVICE_POLL_INTERVAL_MS: u64 = 50;

    let device_ids: HashSet<AudioDeviceId> =
        vec![AudioBus::Default, AudioBus::Safety, AudioBus::External]
            .into_iter()
            .filter_map(|audio_bus| PlatformAudioApiFactory::audio_bus(audio_bus).ok())
            .collect();

    let mut devices_to_init = Vec::new();
    for device_id in device_ids {
        if let Ok(Some(device)) = api.get_audio_device(&device_id) {
            if device.platform_audio_device.has_volume_control() {
                devices_to_init.push((device_id, Arc::new(device)));
            }
        }
    }

    if devices_to_init.is_empty() {
        return Ok(());
    }

    log::info!("Starting background startup volume check and setup for audio devices...");

    let mut unready_devices: Vec<_> =
        devices_to_init.into_iter().map(|(id, dev)| (id, dev, false)).collect();

    for attempt in 0..MAX_DEVICE_REATTEMPTS {
        let mut all_ready = true;
        for (device_id, device, ready) in unready_devices.iter_mut() {
            if !*ready {
                if api.pcm_format(device).is_ok() {
                    *ready = true;
                } else {
                    all_ready = false;
                    if attempt + 1 < MAX_DEVICE_REATTEMPTS {
                        log::warn!(
                            "Reattempting audio device readiness for {:?} (attempt {})",
                            device_id,
                            attempt + 2
                        );
                    }
                }
            }
        }
        if all_ready {
            break;
        }
        if attempt + 1 < MAX_DEVICE_REATTEMPTS {
            std::thread::sleep(Duration::from_millis(AUDIO_DEVICE_POLL_INTERVAL_MS));
        }
    }

    for (device_id, device, ready) in unready_devices {
        if !ready {
            log::warn!(
                "Audio device readiness check failed after {} attempts for device {:?}. \
                 Skipping volume setup.",
                MAX_DEVICE_REATTEMPTS,
                device_id
            );
            continue;
        }

        let needs_default_volume = match api.get_volume_millibel(&device) {
            Ok(current_volume) => current_volume < DEFAULT_MIN_VOLUME,
            Err(e) => {
                log::warn!(
                    "Failed to retrieve volume for device {:?}. Error: {:?}. Using default.",
                    device_id,
                    e
                );
                true
            }
        };

        if needs_default_volume {
            if let Err(e) = api.set_volume_millibel(&device, DEFAULT_MIN_VOLUME) {
                log::warn!(
                    "Failed to set default volume for device {:?}. Error: {:?}",
                    device_id,
                    e
                );
            }
        }
    }

    log::info!("Background startup volume check and setup completed successfully.");
    Ok(())
}
