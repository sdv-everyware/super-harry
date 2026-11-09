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

use har_platform_api::audio::v2::audio_api::PlaybackMetadata;
use har_platform_api::error::Error;

use crate::stream::AudioStreamMetadata;

/// Trait to implement for providing a custom metadata mapping to the PAL
pub trait PlaybackMetadataProvider<PlatformPlaybackMetadata: PlaybackMetadata>:
    Send + Sync
{
    /// Provides metadata for stream playback.
    ///
    /// If an error is returned here, the stream will be terminated
    /// with the error. Option values Some / None are simply forwarded
    /// to the Option parameter in the PAL `try_write_bytes` function.
    fn provide_metadata(
        stream_metadata: AudioStreamMetadata,
    ) -> Result<Option<PlatformPlaybackMetadata>, Error>;
}
