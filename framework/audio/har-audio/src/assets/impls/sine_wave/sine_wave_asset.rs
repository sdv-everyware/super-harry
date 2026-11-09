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
use std::f64::consts::PI;
use std::time::Duration;

use har_platform_api::audio::v2::PcmFormat;
use har_platform_api::error::Error;

use crate::assets::audio_asset::AssetControlKeyFrame;
use crate::assets::audio_asset::AssetDataChunk;
use crate::assets::audio_asset::AssetDataFormat;
use crate::assets::AudioAsset;
use crate::assets::AudioAssetId;

/// Data format which is synthesized.
#[derive(Debug)]
#[allow(non_camel_case_types)] // Allowing non camel case to match ALSA syntax.
pub enum DataFormat {
    /// Synthesis currently only supports S16_LE as format.
    S16_LE,
}

/// Config which defines properties of the sine wave
#[derive(Debug)]
pub struct SineWaveConfig {
    /// Amplitude of the tone.
    pub amplitude: u32,
    /// Frequency of the tone.
    pub frequency: u32,
    /// Format of the data generated.
    pub format: DataFormat,
    /// Playback rate in bytes per second.
    pub playback_rate_bytes: u32,
}

/// Asset used to play a statically configured synthesized sine wave.
///
/// This primarily acts as an example for how to produce an audio asset with synthesized data.
/// Hence implementation is restricted to mono channel and S16_LE format and limited configuration.
#[derive(Debug)]
pub struct SineWaveAsset {
    asset_id: AudioAssetId,
    config: SineWaveConfig,
    duration: Duration,
    control_key_frames: BTreeSet<AssetControlKeyFrame>,
}

impl SineWaveAsset {
    /// Creates a new sine wave asset.
    pub fn new(
        asset_id: AudioAssetId,
        config: SineWaveConfig,
        duration: Duration,
    ) -> Result<Self, Error> {
        Self::with_control_frames(asset_id, config, duration, vec![])
    }

    /// Creates a new sine wave asset with control key frames.
    pub fn with_control_frames(
        asset_id: AudioAssetId,
        config: SineWaveConfig,
        duration: Duration,
        control_key_frames: Vec<AssetControlKeyFrame>,
    ) -> Result<Self, Error> {
        Ok(SineWaveAsset {
            asset_id,
            config,
            duration,
            control_key_frames: BTreeSet::from_iter(control_key_frames),
        })
    }
}

impl AudioAsset for SineWaveAsset {
    fn id(&self) -> AudioAssetId {
        self.asset_id.clone()
    }

    fn asset_data_chunk(
        &self,
        bytes_offset: usize,
        requested_num_bytes: usize,
    ) -> Result<AssetDataChunk, Error> {
        let start_of_chunk =
            Duration::from_secs_f64(bytes_offset as f64 / self.config.playback_rate_bytes as f64);
        let requested_end_of_chunk = start_of_chunk
            + Duration::from_secs_f64(
                requested_num_bytes as f64 / self.config.playback_rate_bytes as f64,
            );

        // The actual end of chunk can be earlier than the requested, if the asset duration ends.
        let end_of_chunk = min(requested_end_of_chunk, self.duration);
        let num_bytes = ((end_of_chunk - start_of_chunk).as_secs_f64()
            * self.config.playback_rate_bytes as f64) as u32;

        let mut chunk_in_s16_le = Vec::new();
        for i in 0..(num_bytes / 2) {
            // Calculates offset time since the start of the asset to make sure asset wave is consistent across chunks.
            let offset_time = start_of_chunk
                + Duration::from_secs_f64(2.0 * i as f64 / self.config.playback_rate_bytes as f64);
            let value = self.config.amplitude as f64
                * f64::sin(2.0 * PI * offset_time.as_secs_f64() * self.config.frequency as f64);
            chunk_in_s16_le.push(value as i16)
        }
        // SAFETY: The `align_to` method is unsafe because it reinterprets memory.
        // It is used here to convert a Vec<i16> to Vec<u8> for byte-level representation of audio data.
        // This is safe because:
        // 1. We are converting to `u8`, which has an alignment of 1, so any byte sequence is valid.
        // 2. The `.1` index accesses the middle slice which is guaranteed to be properly aligned.
        // 3. `.to_vec()` creates an owned copy, avoiding lifetime issues with the slice from `align_to`.
        // 4. Any valid `i16` bit pattern is a valid sequence of two `u8`s.
        let bytes = unsafe { chunk_in_s16_le.align_to::<u8>().1.to_vec() };
        Ok(AssetDataChunk {
            bytes,
            is_final_chunk: end_of_chunk < requested_end_of_chunk,
            start_index: bytes_offset,
            start_of_chunk,
        })
    }

    fn asset_length(&self) -> Result<Duration, Error> {
        Ok(self.duration)
    }

    fn asset_length_bytes(&self) -> Result<usize, Error> {
        Ok((self.duration.as_secs_f64() * self.config.playback_rate_bytes as f64) as usize)
    }

    fn control_key_frames(&self) -> Result<BTreeSet<AssetControlKeyFrame>, Error> {
        Ok(self.control_key_frames.clone())
    }

    fn data_format(&self) -> Option<crate::assets::audio_asset::AssetDataFormat> {
        Some(AssetDataFormat {
            pcm_format: PcmFormat::PcmFormatS16Le,
            playback_rate_bytes: self.config.playback_rate_bytes as f64,
        })
    }
}

#[cfg(test)]
mod sin_wave_asset_tests {
    use super::*;

    #[test]
    fn synthesizes_data_of_requested_size() {
        let asset = SineWaveAsset::new(
            AudioAssetId::new("asset-id"),
            SineWaveConfig {
                amplitude: 10_000,
                frequency: 1_000,
                format: DataFormat::S16_LE,
                playback_rate_bytes: 96_000,
            },
            Duration::from_secs(5),
        )
        .expect("Error creating asset");

        let chunk = asset.asset_data_chunk(0, 4096).expect("Error synthesizing data chunk");

        assert_eq!(chunk.bytes.len(), 4096);
    }
}
