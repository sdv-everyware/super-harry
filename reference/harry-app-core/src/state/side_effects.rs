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

use crate::audio::assets::AppAudioAsset;
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_audio::stream_behaviors::AudioStreamBehaviors;
use har_audio::AudioManager;
use har_audio::PlaybackResult;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use log::info;
use log::{error, warn};
use std::fmt::Debug;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::thread;
use std::thread::JoinHandle;

/// Application-level side-effects. This is the mechanism to add more side effects that the library
/// does not handle. An example of this is to save any custom user state to the disk.
/// Processing side-effects should be implemented in a separate thread to avoid blocking the renderer.
#[derive(Debug, Hash, Eq, PartialEq)]
pub enum CustomSideEffects {
    /// Saves the state.
    SaveState,
    /// Plays a chime with default behaviors.
    Chime(AudioBus, AppAudioAsset),
    /// Plays a chime with custom behaviors (e.g. custom priority).
    ChimeWithBehaviors(AudioBus, AppAudioAsset, AudioStreamBehaviors),
}

/// Processes state action side-effects.
pub struct SideEffectsProcessor<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
> {
    rx: Receiver<CustomSideEffects>,
    audio_manager: Option<
        Arc<
            AudioManager<
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
                PerformanceMonitor,
                PlatformPlaybackMetadataProvider,
            >,
        >,
    >,
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        PlatformFlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        PerformanceMonitor: HarPerformanceMonitor + 'static,
        PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata>,
    >
    SideEffectsProcessor<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        PlatformPlaybackMetadataProvider,
    >
{
    /// Creates a new side effects processor.
    pub fn new(
        rx: Receiver<CustomSideEffects>,
        audio_manager: Option<
            Arc<
                AudioManager<
                    PlatformAudioDevice,
                    PlatformFlushCompletionToken,
                    PlatformPlaybackMetadata,
                    PerformanceMonitor,
                    PlatformPlaybackMetadataProvider,
                >,
            >,
        >,
    ) -> Self {
        SideEffectsProcessor { rx, audio_manager }
    }

    /// Starts the side-effect processor. Consumes self.
    pub fn execute<
        PlatformAudioApiFactory: AudioApiFactory<
            PlatformAudioDevice,
            PlatformFlushCompletionToken,
            PlatformPlaybackMetadata,
        >,
    >(
        self,
    ) -> JoinHandle<()> {
        thread::spawn(move || {
            let SideEffectsProcessor { rx, audio_manager } = self;
            for side_effect in rx {
                match side_effect {
                    CustomSideEffects::SaveState => warn!("Saving state is not implemented"),
                    CustomSideEffects::Chime(audio_bus, asset_id) => {
                        play_chime::<
                            PlatformAudioDevice,
                            PlatformFlushCompletionToken,
                            PlatformPlaybackMetadata,
                            PlatformAudioApiFactory,
                            PerformanceMonitor,
                            PlatformPlaybackMetadataProvider,
                        >(&audio_manager, audio_bus, asset_id, None)
                    }
                    CustomSideEffects::ChimeWithBehaviors(audio_bus, asset_id, behaviours) => {
                        play_chime::<
                            PlatformAudioDevice,
                            PlatformFlushCompletionToken,
                            PlatformPlaybackMetadata,
                            PlatformAudioApiFactory,
                            PerformanceMonitor,
                            PlatformPlaybackMetadataProvider,
                        >(
                            &audio_manager, audio_bus, asset_id, Some(behaviours)
                        )
                    }
                }
            }
        })
    }
}

fn play_chime<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PlatformAudioApiFactory: AudioApiFactory<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata>,
>(
    audio_manager: &Option<
        Arc<
            AudioManager<
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
                PerformanceMonitor,
                PlatformPlaybackMetadataProvider,
            >,
        >,
    >,
    audio_bus: AudioBus,
    asset_id: AppAudioAsset,
    behaviors: Option<AudioStreamBehaviors>,
) {
    let Some(manager) = audio_manager else {
        warn!("Failed to play asset {:?}, audio_manager not initialized", &asset_id);
        return;
    };
    let play_result = PlatformAudioApiFactory::audio_bus(audio_bus.clone())
        .and_then(|device_id| match behaviors {
            Some(stream_behaviors) => manager.new_stream_builder_with_behaviors(
                device_id,
                asset_id.into(),
                stream_behaviors,
            ),
            None => manager.new_stream_builder(device_id, asset_id.into()),
        })
        .and_then(|stream_builder| stream_builder.build())
        .and_then(|stream| manager.play(stream));
    match play_result {
        Ok(playback_result) => match playback_result {
            PlaybackResult::ScheduledOrPlaying(_) => {}
            PlaybackResult::Discarded => {
                info!(
                    "Stream {:?} was scheduled to play, but was cancelled by another stream",
                    asset_id
                )
            }
        },
        Err(err) => {
            error!(
                "Error playing stream for bus {:?} and asset_id {:?}: {:?}",
                audio_bus, asset_id, err
            );
        }
    }
}
