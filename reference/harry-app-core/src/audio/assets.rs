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

use har_audio::assets::impls::sine_wave::DataFormat;
use har_audio::assets::impls::sine_wave::SineWaveAsset;
use har_audio::assets::impls::sine_wave::SineWaveConfig;
use har_audio::assets::impls::wav::WavAsset;
use har_audio::assets::impls::wav::WavAssetLoadingBehavior::Immediate;
use har_audio::assets::impls::wav::WavAssetLoadingBehavior::LazyLoad;
use har_audio::assets::AudioAssetId;
use har_audio::AudioManager;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::error::Error;
use log::error;

use crate::configuration::ChimeConfigFile;
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use std::sync::Arc;

/// Helper to reference audio assets in Harry App.
///
/// Since the asset IDs often needs to match between static config and playback
/// this abstraction avoids typos / mistakes in application implementation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Copy)]
pub enum AppAudioAsset {
    /// Welcome chime.
    WelcomeToHarry,
    /// Alert sound.
    Alert,
    /// Turn signal on sound.
    TurnSignalOn,
    /// Turn signal off sound.
    TurnSignalOff,
    /// Seatbelt alert sound.
    SeatbeltAlert,
}

impl From<AppAudioAsset> for AudioAssetId {
    fn from(val: AppAudioAsset) -> Self {
        AudioAssetId::new(match val {
            AppAudioAsset::WelcomeToHarry => "welcome_to_harry_mono",
            AppAudioAsset::Alert => "alert_mono",
            AppAudioAsset::TurnSignalOn => "turn_signal_on",
            AppAudioAsset::TurnSignalOff => "turn_signal_off",
            AppAudioAsset::SeatbeltAlert => "seatbelt_alert",
        })
    }
}

/// Initializes the audio assets for the application.
pub fn initialize_assets<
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
    chime_config: ChimeConfigFile,
) -> Result<(), Error> {
    initialize_synthesized_assets(audio_manager)?;
    initialize_wav_assets(audio_manager, chime_config)?;
    Ok(())
}

fn initialize_wav_assets<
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
    chime_config: ChimeConfigFile,
) -> Result<(), Error> {
    for chime in chime_config.chimes {
        let loading_behavior = if chime.lazy_load { LazyLoad } else { Immediate };
        match WavAsset::new(AudioAssetId::new(chime.id), loading_behavior, chime.path) {
            Ok(asset) => {
                if let Err(err) = audio_manager.add_or_replace_asset(Arc::new(asset)) {
                    error!("Error adding asset to manager {:?}", err)
                }
            }
            Err(err) => {
                error!("Error creating wav asset {:?}", err)
            }
        }
    }
    Ok(())
}

fn initialize_synthesized_assets<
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
    let turn_signal_on = SineWaveAsset::new(
        AppAudioAsset::TurnSignalOn.into(),
        SineWaveConfig {
            amplitude: 10_000,
            format: DataFormat::S16_LE,
            frequency: 800,
            playback_rate_bytes: 96_000, // 48_000 Hz with 16 bits per frame.
        },
        Duration::from_millis(150),
    )?;
    audio_manager.add_or_replace_asset(Arc::new(turn_signal_on))?;

    let turn_signal_off = SineWaveAsset::new(
        AppAudioAsset::TurnSignalOff.into(),
        SineWaveConfig {
            amplitude: 10_000,
            format: DataFormat::S16_LE,
            frequency: 500,
            playback_rate_bytes: 96_000, // 48_000 Hz with 16 bits per frame.
        },
        Duration::from_millis(150),
    )?;
    audio_manager.add_or_replace_asset(Arc::new(turn_signal_off))?;
    Ok(())
}
