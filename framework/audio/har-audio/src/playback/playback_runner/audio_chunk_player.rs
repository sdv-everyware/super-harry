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

use std::time::Duration;

use har_platform_api::error::Error;

use crate::assets::AssetDataChunk;
use crate::AudioStream;

/// Outcome from playing a single chunk
pub struct ChunkPlaybackResult {
    /// Number of bytes digested by the audio device.
    pub bytes_digested: usize,
    /// Progress of the stream for the last digested control frame.
    pub control_frames_digested_until: Option<Duration>,
    /// If the chunk marked the end of a fade-out process.
    pub is_end_of_fade_out: bool,
}

/// Common trait for playback of a single audio chunk.
///
/// This is abstracted from playback code to allow for separate Blocking & NonBlocking playback
/// implementations.
pub trait AudioChunkPlayer {
    /// Plays the provided chunk and executes mixer controls associated with playback timing.
    ///
    /// The function returns when the device is ready to accept additional bytes
    /// (buffer available in non-blocking mode, and finished playing chunk for blocking mode).
    fn play_chunk(
        &self,
        stream_clone: &AudioStream,
        chunk: &AssetDataChunk,
    ) -> Result<ChunkPlaybackResult, Error>;
}
