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
use std::fmt::Debug;

use crate::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use crate::stream::AudioStreamMetadata;

/// Utility implementation of PlaybackMetadataProvider which provides no data.
#[derive(Debug)]
pub struct NoMetadataProviderImpl {}

impl<PlatformPlaybackMetadata: PlaybackMetadata + Debug>
    PlaybackMetadataProvider<PlatformPlaybackMetadata> for NoMetadataProviderImpl
{
    fn provide_metadata(
        _stream_metadata: AudioStreamMetadata,
    ) -> Result<Option<PlatformPlaybackMetadata>, Error> {
        Ok(None)
    }
}
