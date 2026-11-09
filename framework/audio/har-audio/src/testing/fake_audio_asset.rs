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

use std::cmp;
use std::collections::BTreeSet;
use std::time::Duration;

use har_platform_api::error::Error;

use crate::assets::AssetControlKeyFrame;
use crate::assets::AssetDataChunk;
use crate::assets::AssetDataFormat;
use crate::assets::AudioAsset;
use crate::assets::AudioAssetId;

/// Fake Audio Asset playing a hardcoded vector of bytes.
pub struct FakeAudioAsset {
    pub id: AudioAssetId,
    pub bytes: Vec<u8>,
    pub asset_rate_bytes_per_second: f64,
    pub control_key_frames: BTreeSet<AssetControlKeyFrame>,
    pub data_format: Option<AssetDataFormat>,
}

impl FakeAudioAsset {
    pub fn with_any_data() -> Self {
        FakeAudioAsset {
            id: AudioAssetId::new("asset-id"),
            bytes: vec![71, 111, 111, 103, 108, 101],
            asset_rate_bytes_per_second: 123f64,
            control_key_frames: BTreeSet::new(),
            data_format: None,
        }
    }
}

impl AudioAsset for FakeAudioAsset {
    fn id(&self) -> AudioAssetId {
        self.id.clone()
    }

    fn asset_data_chunk(
        &self,
        bytes_offset: usize,
        num_bytes: usize,
    ) -> Result<AssetDataChunk, Error> {
        let end_index = cmp::min(self.bytes.len(), bytes_offset + num_bytes);
        Ok(AssetDataChunk {
            bytes: self.bytes[bytes_offset..end_index].to_vec(),
            start_index: bytes_offset,
            is_final_chunk: self.bytes.len() <= bytes_offset + num_bytes,
            start_of_chunk: Duration::from_secs_f64(
                bytes_offset as f64 / self.asset_rate_bytes_per_second,
            ),
        })
    }

    fn asset_length(&self) -> Result<Duration, Error> {
        Ok(Duration::from_secs_f64(self.bytes.len() as f64 / self.asset_rate_bytes_per_second))
    }

    fn asset_length_bytes(&self) -> Result<usize, Error> {
        Ok(self.bytes.len())
    }

    fn control_key_frames(&self) -> Result<BTreeSet<AssetControlKeyFrame>, Error> {
        Ok(self.control_key_frames.clone())
    }

    fn data_format(&self) -> Option<AssetDataFormat> {
        self.data_format.clone()
    }
}
