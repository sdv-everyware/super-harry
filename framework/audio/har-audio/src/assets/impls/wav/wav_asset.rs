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

use std::cmp::min;
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::sync::OnceLock;
use std::time::Duration;

use har_platform_api::error::Error;

use crate::assets::audio_asset::AssetControlKeyFrame;
use crate::assets::audio_asset::AssetDataChunk;
use crate::assets::impls::wav::wav_file::WavFile;
use crate::assets::AudioAsset;
use crate::assets::AudioAssetId;

#[cfg(not(test))]
use crate::assets::impls::wav::file_operations::FileOperations;

use crate::assets::audio_asset::AssetDataFormat;
#[cfg(test)]
use crate::assets::impls::wav::file_operations::MockFileOperations as FileOperations;
use har_platform_api::audio::v2::PcmFormat;

/// Defines behavior for loading wav assets.
#[derive(Debug)]
pub enum WavAssetLoadingBehavior {
    /// The asset should load immediately (when created).
    Immediate,
    /// The asset will load the first time the chime is played.
    LazyLoad,
}

/// Represents an audio asset loaded from a WAV file.
///
/// This struct implements the `AudioAsset` trait, providing functionality
/// to access WAV file metadata and data chunks. It supports both immediate
/// and lazy loading of the WAV file content.
pub struct WavAsset {
    path: String,
    asset_id: AudioAssetId,
    file: OnceLock<WavFile>,
    file_operations: FileOperations,
    /// Sorted set of control keyframes associated with this asset.
    control_key_frames: BTreeSet<AssetControlKeyFrame>,
}

/// Custom Debug implementation to not print out all the bytes.
impl Debug for WavAsset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let header = &self.get_or_load_file().map(|file| Some(&file.header)).unwrap_or(None);
        f.debug_struct("WavAsset").field("path", &self.path).field("header", header).finish()
    }
}

impl WavAsset {
    /// Creates a new `WavAsset`.
    pub fn new(
        asset_id: AudioAssetId,
        loading_behavior: WavAssetLoadingBehavior,
        path: impl Into<String>,
    ) -> Result<Self, Error> {
        WavAsset::new_internal(
            asset_id,
            loading_behavior,
            path.into(),
            BTreeSet::new(),
            FileOperations::new(),
        )
    }

    /// Creates a new `WavAsset` with associated control keyframes.
    pub fn with_control_frames(
        asset_id: AudioAssetId,
        loading_behavior: WavAssetLoadingBehavior,
        path: String,
        control_key_frames: Vec<AssetControlKeyFrame>,
    ) -> Result<Self, Error> {
        WavAsset::new_internal(
            asset_id,
            loading_behavior,
            path,
            BTreeSet::from_iter(control_key_frames),
            FileOperations::new(),
        )
    }

    /// Internal constructor to allow mocking file operations in test.
    fn new_internal(
        asset_id: AudioAssetId,
        loading_behavior: WavAssetLoadingBehavior,
        path: String,
        control_key_frames: BTreeSet<AssetControlKeyFrame>,
        file_operations: FileOperations,
    ) -> Result<Self, Error> {
        let asset =
            WavAsset { path, asset_id, file: OnceLock::new(), file_operations, control_key_frames };
        match loading_behavior {
            WavAssetLoadingBehavior::Immediate => {
                asset.get_or_load_file()?;
            }
            WavAssetLoadingBehavior::LazyLoad => {
                if !asset.file_operations.file_exists(&asset.path)? {
                    return Err(Error::from(format!("Wav file {:?} was not found", &asset.path)));
                }
            }
        };
        Ok(asset)
    }

    /// Gets the `WavFile` instance, loading it from disk if it hasn't been loaded yet.
    ///
    /// This method uses a `OnceLock` to ensure the file is loaded only once.
    /// If loading fails, it will panic.
    fn get_or_load_file(&self) -> Result<&WavFile, Error> {
        let wav_file = self.file.get_or_init(|| {
            WavFile::load_from_path(&self.file_operations, &self.path)
                .unwrap_or_else(|error| panic!("Error reading file {}: {:?}", self.path, error))
        });
        Ok(wav_file)
    }
}

impl AudioAsset for WavAsset {
    fn id(&self) -> AudioAssetId {
        self.asset_id.clone()
    }

    fn asset_data_chunk(
        &self,
        bytes_offset: usize,
        num_bytes: usize,
    ) -> Result<AssetDataChunk, Error> {
        let wav_file = self.get_or_load_file()?;
        let chunk_end_index = min(bytes_offset + num_bytes, self.asset_length_bytes()?);

        let start_of_chunk =
            Duration::from_secs_f64(bytes_offset as f64 / wav_file.header.byte_rate as f64);

        Ok(AssetDataChunk {
            bytes: wav_file.data[bytes_offset..chunk_end_index].to_vec(),
            start_index: bytes_offset,
            is_final_chunk: chunk_end_index == self.asset_length_bytes()?,
            start_of_chunk,
        })
    }

    fn asset_length(&self) -> Result<Duration, Error> {
        let wav_file = self.get_or_load_file()?;
        let data_size_bytes = self.asset_length_bytes()?;
        Ok(Duration::from_secs_f64(data_size_bytes as f64 / wav_file.header.byte_rate as f64))
    }

    fn asset_length_bytes(&self) -> Result<usize, Error> {
        let wav_file = self.get_or_load_file()?;
        // While technically this should be redundant, in testing there have been samples
        // where data size differs by 1 or 2 bytes from header value, sticking with the
        // minimum between header specified and available data should always be safe.
        Ok(min(wav_file.header.data_size, wav_file.data.len()))
    }

    fn control_key_frames(&self) -> Result<BTreeSet<AssetControlKeyFrame>, Error> {
        Ok(self.control_key_frames.clone())
    }

    fn data_format(&self) -> Option<crate::assets::audio_asset::AssetDataFormat> {
        let Ok(file) = self.get_or_load_file() else {
            return None;
        };
        // Wav file parsing expects data to be "RIFF", so byte order is always Little Endian.
        match file.header.bits_per_sample {
            8 => Some(AssetDataFormat {
                pcm_format: PcmFormat::PcmFormatS8,
                playback_rate_bytes: file.header.byte_rate as f64,
            }),
            16 => Some(AssetDataFormat {
                pcm_format: PcmFormat::PcmFormatS16Le,
                playback_rate_bytes: file.header.byte_rate as f64,
            }),
            32 => Some(AssetDataFormat {
                pcm_format: PcmFormat::PcmFormatS32Le,
                playback_rate_bytes: file.header.byte_rate as f64,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod with_file_data {
        use std::fs;

        use super::*;

        #[test]
        fn allows_iterating_over_data() {
            let mut mock_file_operations = FileOperations::new();
            mock_file_operations
                .expect_read_as_bytes()
                .returning(|path| Ok(fs::read(path).unwrap()));

            let asset = WavAsset::new_internal(
                AudioAssetId::new("asset_id"),
                WavAssetLoadingBehavior::Immediate,
                "examples/assets/engine_start_up.wav".to_string(),
                BTreeSet::new(),
                mock_file_operations,
            )
            .expect("Failed to create wav asset");

            let bytes_per_chunk = 16384;
            let mut iterator = 0;
            let mut chunks = 0;
            loop {
                let chunk =
                    asset.asset_data_chunk(iterator, bytes_per_chunk).expect("Error reading chunk");
                iterator += chunk.bytes.len();
                chunks += 1;
                if chunk.is_final_chunk {
                    break;
                }
            }
            // File was digested as number of chunks
            assert_eq!(chunks, 64);
            // The whole file was digested
            assert_eq!(iterator, asset.get_or_load_file().unwrap().data.len());
        }

        #[test]
        fn estimates_duration() {
            let mut mock_file_operations = FileOperations::new();
            mock_file_operations
                .expect_read_as_bytes()
                .returning(|path| Ok(fs::read(path).unwrap()));

            let asset = WavAsset::new_internal(
                AudioAssetId::new("asset_id"),
                WavAssetLoadingBehavior::Immediate,
                "examples/assets/engine_start_up.wav".to_string(),
                BTreeSet::new(),
                mock_file_operations,
            )
            .expect("Failed to create wav asset");

            assert_eq!(
                asset.asset_length().expect("Failed to get asset length"),
                Duration::from_secs_f64(10.8303125f64)
            );
        }
    }

    mod with_mock_data {
        use std::sync::atomic::AtomicBool;
        use std::sync::atomic::Ordering;
        use std::sync::Arc;

        use har_platform_api::audio::v2::Spatialization;
        use har_platform_api::audio::v2::VolumeMillibel;

        use super::*;

        #[rustfmt::skip]
        const VALID_WAV_HEADER: [u8; 44] = [
            82, 73, 70, 70,    // "RIFF"
            54, 0, 0, 0,       // File size (54 bytes)
            87, 65, 86, 69,    // "WAVE"
            102, 109, 116, 32, // "fmt "
            16, 0, 0, 0,       // Format section size
            1, 0,              // Format (PCM)
            1, 0,              // Channels
            128, 187, 0, 0,    // Sample rate
            0, 119, 1, 0,      // Byte rate
            2, 0,              // Byte align
            16, 0,             // Bits per sample
            100, 97, 116, 97,  // "data"
            10, 0, 0, 0,       // Data size (10 bytes)
        ];

        fn mock_file_data() -> Result<Vec<u8>, Error> {
            let mut file_data = Vec::new();
            file_data.append(&mut VALID_WAV_HEADER.to_vec());
            file_data.append(&mut [1, 2, 3, 4, 5, 6, 7, 8, 9, 10].to_vec());
            Ok(file_data)
        }

        #[test]
        fn lazy_load_fails_if_file_does_not_exist() {
            let mut mock_file_operations = FileOperations::new();
            mock_file_operations.expect_file_exists().returning(|_| Ok(false));

            let asset_result = WavAsset::new_internal(
                AudioAssetId::new("asset_id"),
                WavAssetLoadingBehavior::LazyLoad,
                "examples/assets/engine_start_up.wav".to_string(),
                BTreeSet::new(),
                mock_file_operations,
            );

            assert!(asset_result.is_err())
        }

        #[test]
        fn lazy_load_only_loads_file_data_when_needed() {
            let data_read = Arc::new(AtomicBool::new(false));
            let data_read_clone = Arc::clone(&data_read);

            let mut mock_file_operations = FileOperations::new();
            mock_file_operations.expect_file_exists().returning(|_| Ok(true));
            mock_file_operations.expect_read_as_bytes().returning(move |_| {
                data_read_clone.store(true, Ordering::Relaxed);
                mock_file_data()
            });

            let asset = WavAsset::new_internal(
                AudioAssetId::new("asset_id"),
                WavAssetLoadingBehavior::LazyLoad,
                "examples/assets/engine_start_up.wav".to_string(),
                BTreeSet::new(),
                mock_file_operations,
            )
            .expect("Failed to create asset");

            assert!(!data_read.load(Ordering::Relaxed));

            asset.asset_data_chunk(0, 3).unwrap();

            assert!(data_read.load(Ordering::Relaxed));
        }

        #[test]
        fn immediate_loading_loads_file_data_immediately() {
            let data_read = Arc::new(AtomicBool::new(false));
            let data_read_clone = Arc::clone(&data_read);

            let mut mock_file_operations = FileOperations::new();
            mock_file_operations.expect_read_as_bytes().returning(move |_| {
                data_read_clone.store(true, Ordering::Relaxed);
                mock_file_data()
            });

            let _asset = WavAsset::new_internal(
                AudioAssetId::new("asset_id"),
                WavAssetLoadingBehavior::Immediate,
                "examples/assets/engine_start_up.wav".to_string(),
                BTreeSet::new(),
                mock_file_operations,
            )
            .expect("Failed to create asset");

            assert!(data_read.load(Ordering::Relaxed));
        }

        #[test]
        fn chunks_data_correctly() {
            let mut mock_file_operations = FileOperations::new();
            mock_file_operations.expect_read_as_bytes().returning(move |_| mock_file_data());

            let asset = WavAsset::new_internal(
                AudioAssetId::new("asset_id"),
                WavAssetLoadingBehavior::Immediate,
                "examples/assets/engine_start_up.wav".to_string(),
                BTreeSet::new(),
                mock_file_operations,
            )
            .expect("Failed to create asset");

            assert_eq!(
                asset.asset_data_chunk(0, 3).unwrap(),
                AssetDataChunk {
                    bytes: [1, 2, 3].to_vec(),
                    start_index: 0,
                    is_final_chunk: false,
                    start_of_chunk: Duration::ZERO,
                }
            );
            assert_eq!(
                asset.asset_data_chunk(3, 3).unwrap(),
                AssetDataChunk {
                    bytes: [4, 5, 6].to_vec(),
                    start_index: 3,
                    is_final_chunk: false,
                    start_of_chunk: Duration::from_nanos(31_250), // (3 / 96_000) seconds
                }
            );
            assert_eq!(
                asset.asset_data_chunk(6, 3).unwrap(),
                AssetDataChunk {
                    bytes: [7, 8, 9].to_vec(),
                    start_index: 6,
                    is_final_chunk: false,
                    start_of_chunk: Duration::from_nanos(62_500), // (6 / 96_000) seconds
                }
            );
            assert_eq!(
                asset.asset_data_chunk(9, 3).unwrap(),
                AssetDataChunk {
                    bytes: [10].to_vec(),
                    start_index: 9,
                    is_final_chunk: true,
                    start_of_chunk: Duration::from_nanos(93_750), // (9 / 96_000) seconds
                }
            );
        }

        #[test]
        fn returns_control_key_frames() {
            let mut mock_file_operations = FileOperations::new();
            mock_file_operations.expect_file_exists().returning(|_| Ok(true));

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

            let asset = WavAsset::new_internal(
                AudioAssetId::new("asset_id"),
                WavAssetLoadingBehavior::LazyLoad,
                "examples/assets/engine_start_up.wav".to_string(),
                BTreeSet::from_iter([second_control_frame.clone(), first_control_frame.clone()]),
                mock_file_operations,
            )
            .expect("Failed to create asset");

            assert_eq!(
                asset.control_key_frames().unwrap(),
                BTreeSet::from_iter([first_control_frame, second_control_frame])
            );
        }
    }
}
