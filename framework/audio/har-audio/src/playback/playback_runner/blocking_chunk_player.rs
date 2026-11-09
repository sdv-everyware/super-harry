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
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use crate::assets::AssetControlKeyFrame;
use crate::assets::AssetDataChunk;
use crate::health::PlaybackRunnerHealth;
use crate::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use crate::playback::playback_runner::audio_chunk_player::AudioChunkPlayer;
use crate::playback::playback_runner::audio_chunk_player::ChunkPlaybackResult;
use crate::playback::playback_runner::fade_out::generate_fade_out_data;
use crate::playback::playback_runner::fade_out::FadeOutResult::FadeOut;
use crate::playback::playback_runner::fade_out::FadeOutResult::NotInFadeOut;
use crate::playback::playback_runner::RunnerConfig;
use crate::utils::cancellation_token::CancellationToken;
use crate::AudioStream;

use self::control_key_frame_thread::ControlKeyframesThread;
use self::control_key_frame_thread::DelegatedKeyFrames;

mod control_key_frame_thread;

/// Chunk player which allows audio playback on blocking devices.
///
/// The player runs with a blocking playback loop and a separate thread in parallel, which is
/// used to issue control commands (e.g. volume).
pub struct BlockingChunkPlayer<
    PlatformAudioDevice: Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
> {
    api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
    config: RunnerConfig,
    control_keyframes_thread: ControlKeyframesThread,
    _metadata_provider: PhantomData<MetadataProvider>,
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    >
    BlockingChunkPlayer<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
{
    /// Creates a new instance of the chunk player and starts sub-thread for control commands.
    pub fn new(
        api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
        audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
        config: RunnerConfig,
        thread_health: Arc<PlaybackRunnerHealth>,
        cancellation_token: CancellationToken,
    ) -> Result<Self, Error> {
        Ok(BlockingChunkPlayer {
            control_keyframes_thread: ControlKeyframesThread::start(
                Arc::clone(&api),
                Arc::clone(&audio_device),
                config.clone(),
                thread_health,
                cancellation_token,
            ),
            api,
            audio_device,
            config,
            _metadata_provider: PhantomData,
        })
    }

    /// Accepts a set of keyframes for the provided chunk and converts them to be keyed by system
    /// time instead of stream playback time.
    fn convert_keyframes_to_realtime(
        &self,
        chunk: &AssetDataChunk,
        control_frames: &BTreeSet<AssetControlKeyFrame>,
    ) -> Result<BTreeMap<Instant, AssetControlKeyFrame>, Error> {
        let chunk_duration = Duration::from_secs_f64(
            (chunk.bytes.len() as f64) / self.api.playback_rate(&self.audio_device)?,
        );
        let estimated_end_of_chunk = chunk
            .start_of_chunk
            .checked_add(chunk_duration)
            .ok_or(Error::from("Error calculating end of chunk"))?;
        let now = Instant::now();

        let mut converted_chunks = BTreeMap::new();
        for control_frame in control_frames.iter() {
            if control_frame.time_offset > estimated_end_of_chunk {
                break;
            }
            let time_from_now = control_frame
                .time_offset
                .checked_sub(chunk.start_of_chunk)
                .unwrap_or(Duration::ZERO);
            converted_chunks.insert(now + time_from_now, control_frame.clone());
        }
        Ok(converted_chunks)
    }
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    > AudioChunkPlayer
    for BlockingChunkPlayer<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
{
    /// Plays the next chunk from the provided stream and any control signals which should be issued
    /// during the playback.
    fn play_chunk(
        &self,
        stream_clone: &AudioStream,
        chunk: &AssetDataChunk,
    ) -> Result<ChunkPlaybackResult, Error> {
        let fade_out_result =
            generate_fade_out_data::<
                PlatformAudioDevice,
                FlushCompletionToken,
                PlatformPlaybackMetadata,
            >(
                &self.api, &self.audio_device, &self.config.fade_out_config, stream_clone, chunk
            )?;

        let delegated_keyframes = DelegatedKeyFrames {
            spatialization_override: *stream_clone.spatialization_override(),
            volume_override: *stream_clone.volume_override(),
            key_frames: self
                .convert_keyframes_to_realtime(chunk, stream_clone.remaining_control_frames())?,
        };
        let last_frame = delegated_keyframes
            .key_frames
            .last_key_value()
            .map(|(_, key_frame)| key_frame.time_offset);
        self.control_keyframes_thread
            .replace_key_frames_if_controls_changed(delegated_keyframes)?;

        let platform_metadata = MetadataProvider::provide_metadata(stream_clone.metadata()?)?;

        let bytes = match fade_out_result {
            FadeOut { ref data } => data.faded_bytes.as_slice(),
            NotInFadeOut => chunk.bytes.as_slice(),
        };
        // NOTE: try_call_bytes is a blocking operation.
        let accepted_bytes =
            self.api.try_play_bytes(&self.audio_device, bytes, platform_metadata)?;

        Ok(ChunkPlaybackResult {
            bytes_digested: accepted_bytes,
            control_frames_digested_until: last_frame,
            is_end_of_fade_out: fade_out_result.is_end_of_fade_out(),
        })
    }
}
