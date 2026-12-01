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

use std::fmt::Debug;
use std::time::Duration;

use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_audio::AudioManager;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::error::Error;

use crate::audio::assets::AppAudioAsset;

/// Plays the welcome chime on all available audio devices (mostly to test & verify
/// multi-device playback).
pub fn play_welcome_chime<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata>,
>(
    audio_manager: &AudioManager<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        PlatformPlaybackMetadataProvider,
    >,
) -> Result<(), Error> {
    for device_id in audio_manager.available_devices()? {
        let stream = audio_manager
            .new_stream_builder(device_id, AppAudioAsset::WelcomeToHarry.into())?
            .set_fade_in(Duration::from_millis(150))
            .set_fade_out(Duration::from_millis(150))
            .build()?;
        audio_manager.play(stream)?;
    }
    Ok(())
}
