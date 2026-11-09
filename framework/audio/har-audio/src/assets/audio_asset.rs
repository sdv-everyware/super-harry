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

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::fmt::Debug;
use std::time::Duration;

use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;

use har_platform_api::audio::v2::PcmFormat;
use har_platform_api::error::Error;

/// An identifier for an audio asset.
#[derive(Debug, Hash, Clone, Eq, PartialEq)]
pub struct AudioAssetId(String);

impl AudioAssetId {
    /// Creates a new `AudioAssetId` from a string.
    pub fn new<S: Into<String>>(id: S) -> Self {
        Self(id.into())
    }
}

/// Control signal indicating a set of control commands to issue at a certain point of asset playback.
#[derive(Debug, Eq, PartialEq, Clone)]
pub struct AssetControlKeyFrame {
    /// The time offset (from start of playback) for when to issue the commands.
    pub time_offset: Duration,
    /// Mixer control to set volume in millibel
    pub volume: Option<VolumeMillibel>,
    /// Spatialization control.
    pub spatialization: Option<Spatialization>,
}

impl PartialOrd for AssetControlKeyFrame {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AssetControlKeyFrame {
    fn cmp(&self, other: &Self) -> Ordering {
        self.time_offset.cmp(&other.time_offset)
    }
}

/// Chunk of data for playback
#[derive(PartialEq, Eq)]
pub struct AssetDataChunk {
    /// Raw byte data.
    pub bytes: Vec<u8>,
    /// Start index for the chunk (in the asset byte array).
    pub start_index: usize,
    /// Whether the chunk is the final data of the asset.
    pub is_final_chunk: bool,
    /// Duration from the start of the stream to the start of the chunk.
    pub start_of_chunk: Duration,
}

/// Information about an assets data format.
#[derive(Debug, Clone)]
pub struct AssetDataFormat {
    /// Format of the PCM data.
    pub pcm_format: PcmFormat,

    /// Playback rate in bytes per second.
    /// (e.g. for 16 bit audio @ 48,000 Hz, this would be 96,000 bytes / second).
    pub playback_rate_bytes: f64,
}

/// Custom Debug implementation to not print out all the bytes.
impl Debug for AssetDataChunk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssetDataChunk")
            .field("number_of_bytes", &self.bytes.len())
            .field("start_index", &self.start_index)
            .field("is_final_chunk", &self.is_final_chunk)
            .field("start_of_chunk", &self.start_of_chunk)
            .finish()
    }
}

/// Trait to implement for any playable asset.
pub trait AudioAsset: Send + Sync {
    /// Returns the identifier for the asset.
    fn id(&self) -> AudioAssetId;

    /// Returns a chunk of data from the asset, starting at given offset, and up to specified number of bytes.
    /// Note: this function may return less than specified number of bytes.
    fn asset_data_chunk(
        &self,
        bytes_offset: usize,
        num_bytes: usize,
    ) -> Result<AssetDataChunk, Error>;

    /// Returns the expected duration to play the asset.
    fn asset_length(&self) -> Result<Duration, Error>;

    /// Returns the asset length in bytes.
    fn asset_length_bytes(&self) -> Result<usize, Error>;

    /// Returns a sorted list of control keyframes.
    /// These will be issued at the given offset from the start of asset playback.
    fn control_key_frames(&self) -> Result<BTreeSet<AssetControlKeyFrame>, Error> {
        Ok(BTreeSet::new())
    }

    /// Information about the assets data format.
    /// Required to be implemented if Stream Effects are used on the asset.
    fn data_format(&self) -> Option<AssetDataFormat> {
        None
    }
}

impl Debug for dyn AudioAsset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioAsset")
            .field("id", &self.id())
            .field("expected_length", &self.asset_length())
            .field("bytes", &self.asset_length_bytes())
            .field(
                "control_signals",
                &self
                    .control_key_frames()
                    .map_or("ERROR READING".to_string(), |signals| format!("{:?}", signals)),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSET_DATA_BYTES: [u8; 6] = [1, 2, 3, 4, 5, 6];

    struct FakeAudioAsset {
        control_key_frames: BTreeSet<AssetControlKeyFrame>,
    }
    impl FakeAudioAsset {
        fn new() -> Self {
            FakeAudioAsset {
                control_key_frames: BTreeSet::from_iter(vec![
                    AssetControlKeyFrame {
                        time_offset: Duration::from_secs(4),
                        spatialization: Some(Spatialization::Front),
                        volume: None,
                    },
                    AssetControlKeyFrame {
                        time_offset: Duration::from_secs(8),
                        spatialization: Some(Spatialization::Rear),
                        volume: Some(VolumeMillibel::new(60)),
                    },
                ]),
            }
        }
    }
    impl AudioAsset for FakeAudioAsset {
        fn id(&self) -> AudioAssetId {
            AudioAssetId::new("asset_id")
        }

        fn asset_data_chunk(
            &self,
            bytes_offset: usize,
            _num_bytes: usize,
        ) -> Result<AssetDataChunk, Error> {
            Ok(AssetDataChunk {
                bytes: ASSET_DATA_BYTES.to_vec(),
                start_index: bytes_offset,
                is_final_chunk: true,
                start_of_chunk: Duration::from_secs(3),
            })
        }

        fn asset_length(&self) -> Result<Duration, Error> {
            Ok(Duration::from_secs(14))
        }

        fn asset_length_bytes(&self) -> Result<usize, Error> {
            Ok(ASSET_DATA_BYTES.len())
        }

        fn control_key_frames(&self) -> Result<BTreeSet<AssetControlKeyFrame>, Error> {
            Ok(self.control_key_frames.clone())
        }
    }

    #[test]
    fn debug_printing_prints_formatted_asset() {
        let asset: Box<dyn AudioAsset> = Box::new(FakeAudioAsset::new());

        let formatted_debug_print = format!("{:#?}", asset);

        let expected_output = "AudioAsset {
    id: AudioAssetId(
        \"asset_id\",
    ),
    expected_length: Ok(
        14s,
    ),
    bytes: Ok(
        6,
    ),
    control_signals: \"{AssetControlKeyFrame { time_offset: 4s, volume: None, spatialization: Some(Front) }, AssetControlKeyFrame { time_offset: 8s, volume: Some(VolumeMillibel(60)), spatialization: Some(Rear) }}\",
}";
        assert_eq!(formatted_debug_print, expected_output);
    }

    #[test]
    fn asset_control_key_frame_are_ordered_correctly() {
        let first_control_frame = AssetControlKeyFrame {
            time_offset: Duration::from_secs(4),
            spatialization: Some(Spatialization::Front),
            volume: None,
        };
        let second_control_frame = AssetControlKeyFrame {
            time_offset: Duration::from_secs(8),
            spatialization: Some(Spatialization::Rear),
            volume: Some(VolumeMillibel::new(60)),
        };
        let third_control_frame = AssetControlKeyFrame {
            time_offset: Duration::from_secs(10),
            spatialization: Some(Spatialization::Right),
            volume: Some(VolumeMillibel::new(60)),
        };

        // Creating heap from misordered frames.
        let mut heap = BTreeSet::from_iter([
            second_control_frame.clone(),
            third_control_frame.clone(),
            first_control_frame.clone(),
        ]);

        assert_eq!(heap.pop_first().unwrap(), first_control_frame);
        assert_eq!(heap.pop_first().unwrap(), second_control_frame);
        assert_eq!(heap.pop_first().unwrap(), third_control_frame);
    }
}
