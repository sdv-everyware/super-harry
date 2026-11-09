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
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;
use std::collections::btree_set::Iter;
use std::fmt::Debug;
use std::iter::Peekable;
use std::marker::PhantomData;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use crate::assets::AssetControlKeyFrame;
use crate::assets::AssetDataChunk;
use crate::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use crate::playback::playback_runner::audio_chunk_player::AudioChunkPlayer;
use crate::playback::playback_runner::audio_chunk_player::ChunkPlaybackResult;
use crate::playback::playback_runner::fade_out::generate_fade_out_data;
use crate::playback::playback_runner::fade_out::FadeOutResult::FadeOut;
use crate::playback::playback_runner::fade_out::FadeOutResult::NotInFadeOut;
use crate::playback::playback_runner::RunnerConfig;
use crate::AudioStream;

/// Chunk player which allows audio playback on blocking devices.
///
/// The player plays each chunk to the device, and then polls until the device has
/// bytes available to write more data. While polling the thread also issues control
/// commands (e.g. volume) to the device.
pub struct NonBlockingChunkPlayer<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync,
    FlushCompletionToken: Debug,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata>,
> {
    api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
    config: RunnerConfig,
    _metadata_provider: PhantomData<MetadataProvider>,
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    >
    NonBlockingChunkPlayer<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
{
    pub fn new(
        api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
        audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
        config: RunnerConfig,
    ) -> Result<Self, Error> {
        Ok(NonBlockingChunkPlayer { api, audio_device, config, _metadata_provider: PhantomData })
    }
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    > AudioChunkPlayer
    for NonBlockingChunkPlayer<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
{
    /// Plays the next chunk from the provided stream and any control signals which should be
    /// issued during the playback.
    fn play_chunk(
        &self,
        stream_clone: &AudioStream,
        chunk: &AssetDataChunk,
    ) -> Result<ChunkPlaybackResult, Error> {
        let stream_progress_at_start =
            estimate_stream_progress(&self.api, &self.audio_device, chunk)?;
        let chunk_playback_start = Instant::now();

        let fade_out_result =
            generate_fade_out_data::<
                PlatformAudioDevice,
                FlushCompletionToken,
                PlatformPlaybackMetadata,
            >(
                &self.api, &self.audio_device, &self.config.fade_out_config, stream_clone, chunk
            )?;

        let mut stream_progress = stream_progress_at_start;

        let platform_metadata = MetadataProvider::provide_metadata(stream_clone.metadata()?)?;

        let bytes = match fade_out_result {
            FadeOut { ref data } => data.faded_bytes.as_slice(),
            NotInFadeOut => chunk.bytes.as_slice(),
        };
        let accepted_bytes =
            self.api.try_play_bytes(&self.audio_device, bytes, platform_metadata)?;

        let mut control_frames_iter = stream_clone.remaining_control_frames().iter().peekable();
        loop {
            if self.api.is_ready_for_more_bytes(
                &self.audio_device,
                self.config.non_blocking_poll_interval,
            )? {
                break;
            }
            stream_progress = stream_progress_at_start + chunk_playback_start.elapsed();
            digest_control_frames(
                &self.api,
                &self.audio_device,
                stream_clone,
                &mut control_frames_iter,
                stream_progress,
            )?;
        }
        if chunk.is_final_chunk {
            // TODO(b/331156169): Implement better version of flushing data and wrapping up playback.
            let mut token =
                self.api.flush_remaining_bytes(&self.audio_device, Duration::from_millis(128))?;
            loop {
                if self.api.has_flush_completed(&self.audio_device, &mut token)? {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(ChunkPlaybackResult {
            bytes_digested: accepted_bytes,
            control_frames_digested_until: Some(stream_progress),
            is_end_of_fade_out: fade_out_result.is_end_of_fade_out(),
        })
    }
}

/// Estimates the progress of a stream based on current chunk and currently pending data.
///
/// NOTE: There is no way of verifying whether the already pending bytes come from the
/// same stream or not, flush_pending_bytes is used before a thread changing stream
/// to reduce the risks of a mixed buffer.
fn estimate_stream_progress<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
>(
    api: &Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: &Arc<AudioDevice<PlatformAudioDevice>>,
    asset_data_chunk: &AssetDataChunk,
) -> Result<Duration, Error> {
    let device_playback_rate = api.playback_rate(audio_device)?;
    let bytes_pending = api.bytes_pending_playback(audio_device)?;
    if device_playback_rate == 0.0 {
        return Err(Error::from(
            "Error trying to play audio on device with playback rate 0 bytes per second",
        ));
    }
    let pending_buffer = Duration::from_secs_f64(bytes_pending as f64 / device_playback_rate);
    // If there is more pending data than what is played from current stream, we assume that
    // we are at the start of the stream (pending data is from other stream).
    Ok(asset_data_chunk.start_of_chunk.checked_sub(pending_buffer).unwrap_or(Duration::ZERO))
}

/// Digests control frames until the given stream progress.
fn digest_control_frames<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
>(
    api: &Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: &Arc<AudioDevice<PlatformAudioDevice>>,
    stream_clone: &AudioStream,
    control_frames_iter: &mut Peekable<Iter<AssetControlKeyFrame>>,
    stream_progress: Duration,
) -> Result<(), Error> {
    let mut new_spatialization: &Option<Spatialization> = &None;
    let mut new_volume: &Option<VolumeMillibel> = &None;
    loop {
        let Some(first_control_frame) = control_frames_iter.peek() else {
            break;
        };
        if first_control_frame.time_offset > stream_progress {
            break;
        };
        let control_frame = control_frames_iter
            .next()
            .ok_or(Error::from("Internal error digesting control frames"))?;
        if control_frame.spatialization.is_some() {
            new_spatialization = &control_frame.spatialization;
        }
        if control_frame.volume.is_some() {
            new_volume = &control_frame.volume;
        }
    }
    if let Some(spatialization) = stream_clone.spatialization_override() {
        api.set_spatialization(audio_device, *spatialization)?;
    } else if let Some(spatialization) = new_spatialization {
        api.set_spatialization(audio_device, *spatialization)?;
    }

    if let Some(volume) = stream_clone.volume_override() {
        api.set_volume_millibel(audio_device, *volume)?;
    } else if let Some(volume) = new_volume {
        api.set_volume_millibel(audio_device, *volume)?;
    }
    Ok(())
}
