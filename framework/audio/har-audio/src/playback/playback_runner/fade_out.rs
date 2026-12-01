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

use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::error::Error;
use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use crate::assets::AssetDataChunk;
use crate::pcm_data::linear_fade::LinearFadeAmplificationProvider;
use crate::pcm_data::linear_fade::LinearFadeKeyFrame;
use crate::stream::PlaybackState;
use crate::AudioStream;

use self::time_utils::TimeHelperTrait;
use time_utils::TimeHelper;

pub mod time_utils {
    use std::time::Duration;
    use std::time::Instant;

    /// Helper to allow mocking time progression in unit tests.
    pub trait TimeHelperTrait {
        fn time_elapsed_since(&self, instant: &Instant) -> Duration {
            instant.elapsed()
        }
    }

    pub struct TimeHelper {}
    impl TimeHelperTrait for TimeHelper {}
}

/// Configurable properties of the generated fade out sequence.
#[derive(Debug, Clone)]
pub struct FadeOutConfig {
    /// The total duration of fading out from entering the FadeOut state.
    pub fade_out_duration: Duration,
}

/// Enum variants representing the result of generated fade out sequence.
#[derive(Debug, PartialEq, Eq)]
pub enum FadeOutResult {
    FadeOut { data: FadeOutData },
    NotInFadeOut,
}

impl FadeOutResult {
    pub fn is_end_of_fade_out(&self) -> bool {
        match &self {
            FadeOutResult::FadeOut { data } => data.is_end_of_fade_out,
            FadeOutResult::NotInFadeOut => false,
        }
    }
}

/// Helper to hold an intermediate fade-out transition.
#[derive(Debug, PartialEq, Eq)]
pub struct FadeOutData {
    pub faded_bytes: Vec<u8>,
    pub is_end_of_fade_out: bool,
}

/// Generates data to be used for a fade-out sequence if the stream is in FadeOut state.
///
/// If the stream is not in FadeOut state `None` is returned.
pub fn generate_fade_out_data<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
>(
    api: &Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: &AudioDevice<PlatformAudioDevice>,
    config: &FadeOutConfig,
    stream_clone: &AudioStream,
    chunk: &AssetDataChunk,
) -> Result<FadeOutResult, Error> {
    generate_fade_out_data_internal(api, audio_device, config, stream_clone, chunk, &TimeHelper {})
}

fn generate_fade_out_data_internal<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
>(
    api: &Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: &AudioDevice<PlatformAudioDevice>,
    config: &FadeOutConfig,
    stream_clone: &AudioStream,
    chunk: &AssetDataChunk,
    time_helper: &dyn TimeHelperTrait,
) -> Result<FadeOutResult, Error> {
    let PlaybackState::FadeOut { started_at, .. } = stream_clone.playback_state() else {
        return Ok(FadeOutResult::NotInFadeOut);
    };
    if config.fade_out_duration.is_zero() {
        return Err(Error::from("Can not fade out with configured fade_out_duration = ZERO"));
    }
    let time_elapsed_in_fade_out = time_helper.time_elapsed_since(started_at);
    let fade_out_remaining =
        config.fade_out_duration.checked_sub(time_elapsed_in_fade_out).unwrap_or(Duration::ZERO);

    let playback_rate = api.playback_rate(audio_device)?;
    let pcm_format = api.pcm_format(audio_device)?;

    let chunk_duration = Duration::from_secs_f64(chunk.bytes.len() as f64 / playback_rate);
    Ok(FadeOutResult::FadeOut {
        data: FadeOutData {
            faded_bytes: pcm_format.amplify(
                &chunk.bytes,
                &LinearFadeAmplificationProvider::new(vec![
                    LinearFadeKeyFrame {
                        byte_offset: -((time_elapsed_in_fade_out.as_secs_f64() * playback_rate)
                            as i32),
                        amp: 1.0,
                    },
                    LinearFadeKeyFrame {
                        byte_offset: (fade_out_remaining.as_secs_f64() * playback_rate) as i32,
                        amp: 0.0,
                    },
                ])?,
            )?,
            is_end_of_fade_out: chunk_duration >= fade_out_remaining,
        },
    })
}

#[cfg(test)]
mod fade_out_tests {
    use std::time::Instant;

    use har_platform_api::audio::v2::AudioDeviceId;
    use har_platform_api::audio::v2::PcmFormat;

    use crate::stream::stream_builder::AudioStreamBuilder;
    use crate::testing::fake_audio_asset::FakeAudioAsset;
    use crate::testing::fake_audio_device::FakeAudioDevice;
    use crate::testing::fake_blocking_api::FakeApiConfig;
    use crate::testing::fake_blocking_api::FakeBlockingApi;

    use super::*;

    const PLAYBACK_RATE_BYTES_PER_SECOND: f64 = 100.0;

    #[derive(Debug)]
    struct FakeTimeHelper {
        time_to_return: Duration,
    }
    impl TimeHelperTrait for FakeTimeHelper {
        fn time_elapsed_since(&self, _instant: &std::time::Instant) -> Duration {
            self.time_to_return
        }
    }

    fn test_setup(
    ) -> (AudioDevice<FakeAudioDevice>, Arc<dyn AudioApi<FakeAudioDevice, String, ()>>, AudioStream)
    {
        let audio_device =
            AudioDevice::new(AudioDeviceId::new("audio-device"), FakeAudioDevice::new());
        let api: Arc<dyn AudioApi<FakeAudioDevice, String, ()>> =
            Arc::new(FakeBlockingApi::new(FakeApiConfig {
                buffer_size_bytes: 3,
                playback_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                pcm_format: PcmFormat::PcmFormatS8,
            }));
        let stream = AudioStreamBuilder::new(
            AudioDeviceId::new("audio-device"),
            Arc::new(FakeAudioAsset::with_any_data()),
        )
        .build()
        .expect("Error building stream");

        (audio_device, api, stream)
    }

    #[test]
    fn returns_none_if_stream_is_not_in_fade_out_state() {
        let (audio_device, api, stream) = test_setup();
        let fade_out_sequence = generate_fade_out_data_internal(
            &api,
            &audio_device,
            &FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
            &stream,
            &AssetDataChunk {
                bytes: Vec::new(),
                start_index: 0,
                start_of_chunk: Duration::ZERO,
                is_final_chunk: false,
            },
            &FakeTimeHelper { time_to_return: Duration::ZERO },
        )
        .expect("Error returned generating fade_out");

        assert_eq!(fade_out_sequence, FadeOutResult::NotInFadeOut);
    }

    #[test]
    fn generates_fade_out_for_a_full_sequence() {
        let (audio_device, api, mut stream) = test_setup();
        stream
            .set_state(PlaybackState::FadeOut {
                started_at: Instant::now(),
                transition_to: Box::new(PlaybackState::Playing),
            })
            .unwrap();

        let fade_out_sequence = generate_fade_out_data_internal(
            &api,
            &audio_device,
            &FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
            &stream,
            &AssetDataChunk {
                bytes: vec![10u8; 10],
                start_index: 0,
                start_of_chunk: Duration::ZERO,
                is_final_chunk: false,
            },
            &FakeTimeHelper { time_to_return: Duration::ZERO },
        )
        .expect("Error returned generating fade_out");

        // Playback 100 bytes per second, PcmFormat U8, fade out 100ms.
        // Passing in 10 bytes all with value 10.
        assert_eq!(
            fade_out_sequence,
            FadeOutResult::FadeOut {
                data: FadeOutData {
                    faded_bytes: vec![10, 9, 8, 7, 6, 5, 4, 3, 2, 1],
                    is_end_of_fade_out: true,
                },
            }
        );
    }

    #[test]
    fn generates_fade_out_for_a_partially_completed_sequence() {
        let (audio_device, api, mut stream) = test_setup();
        stream
            .set_state(PlaybackState::FadeOut {
                started_at: Instant::now(),
                transition_to: Box::new(PlaybackState::Playing),
            })
            .unwrap();

        let fade_out_sequence = generate_fade_out_data_internal(
            &api,
            &audio_device,
            &FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
            &stream,
            &AssetDataChunk {
                bytes: vec![10u8; 3],
                start_index: 0,
                start_of_chunk: Duration::from_secs(1),
                is_final_chunk: false,
            },
            // NOTE: Time helper will return 50 ms since start of fade out.
            &FakeTimeHelper { time_to_return: Duration::from_millis(50) },
        )
        .expect("Error returned generating fade_out");

        assert_eq!(
            fade_out_sequence,
            FadeOutResult::FadeOut {
                data: FadeOutData { faded_bytes: vec![5, 4, 3], is_end_of_fade_out: false },
            }
        );
    }

    #[test]
    fn generates_last_chunk_of_sequence_without_negative_values_or_errors() {
        let (audio_device, api, mut stream) = test_setup();
        stream
            .set_state(PlaybackState::FadeOut {
                started_at: Instant::now(),
                transition_to: Box::new(PlaybackState::Playing),
            })
            .unwrap();

        let fade_out_sequence = generate_fade_out_data_internal(
            &api,
            &audio_device,
            &FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
            &stream,
            &AssetDataChunk {
                bytes: vec![10u8; 10],
                start_index: 0,
                start_of_chunk: Duration::from_secs(1),
                is_final_chunk: false,
            },
            // NOTE: Time helper will return 50 ms since start of fade out.
            &FakeTimeHelper { time_to_return: Duration::from_millis(50) },
        )
        .expect("Error returned generating fade_out");

        assert_eq!(
            fade_out_sequence,
            FadeOutResult::FadeOut {
                data: FadeOutData {
                    faded_bytes: vec![5, 4, 3, 2, 1, 0, 0, 0, 0, 0],
                    is_end_of_fade_out: true,
                },
            }
        );
    }

    #[test]
    fn generates_empty_sequence_for_already_completed_sequence() {
        let (audio_device, api, mut stream) = test_setup();
        stream
            .set_state(PlaybackState::FadeOut {
                started_at: Instant::now(),
                transition_to: Box::new(PlaybackState::Playing),
            })
            .unwrap();

        let fade_out_sequence = generate_fade_out_data_internal(
            &api,
            &audio_device,
            &FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
            &stream,
            &AssetDataChunk {
                bytes: vec![10u8; 10],
                start_index: 0,
                start_of_chunk: Duration::from_secs(1),
                is_final_chunk: false,
            },
            // NOTE: Fade out has already finished.
            &FakeTimeHelper { time_to_return: Duration::from_millis(105) },
        )
        .expect("Error returned generating fade_out");

        assert_eq!(
            fade_out_sequence,
            FadeOutResult::FadeOut {
                data: FadeOutData {
                    faded_bytes: vec![0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                    is_end_of_fade_out: true,
                },
            }
        );
    }
}
