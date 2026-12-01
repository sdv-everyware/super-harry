/*
 * Copyright (C) 2026 The Android Open Source Project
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

use crate::config::{PcmConfigJson, VolumeControlJson};
use std::collections::BTreeMap;

/// Returns the byte size of a single sample for a given tinyalsa PCM format.
pub fn bytes_per_sample(format: tinyalsa_rs::pcm_format) -> u32 {
    match format {
        tinyalsa_rs::pcm_format_PCM_FORMAT_S8 => 1,
        tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE | tinyalsa_rs::pcm_format_PCM_FORMAT_S16_BE => 2,
        tinyalsa_rs::pcm_format_PCM_FORMAT_S24_LE | tinyalsa_rs::pcm_format_PCM_FORMAT_S24_BE => 4,
        tinyalsa_rs::pcm_format_PCM_FORMAT_S32_LE | tinyalsa_rs::pcm_format_PCM_FORMAT_S32_BE => 4,
        tinyalsa_rs::pcm_format_PCM_FORMAT_FLOAT_LE
        | tinyalsa_rs::pcm_format_PCM_FORMAT_FLOAT_BE => 4,
        _ => 2,
    }
}

/// Duplicates mono audio samples to fill the requested number of hardware channels (upmixing).
pub fn upmix_mono_to_channels(mono_bytes: &[u8], channels: u32) -> Vec<u8> {
    if channels <= 1 {
        return mono_bytes.to_vec();
    }
    let mut upmixed = Vec::with_capacity(mono_bytes.len() * channels as usize);
    for chunk in mono_bytes.chunks_exact(2) {
        for _ in 0..channels {
            upmixed.extend_from_slice(chunk);
        }
    }
    upmixed
}

/// Helper function to interpolate values using a piecewise linear mapping tree.
fn convert_volume_using_mapping(mapping: &BTreeMap<i32, i32>, value: i32) -> Result<i32, String> {
    if mapping.is_empty() {
        return Err("Empty mapping".to_string());
    }

    let first = mapping.first_key_value().unwrap();
    if value <= *first.0 {
        return Ok(*first.1);
    }

    let last = mapping.last_key_value().unwrap();
    if value >= *last.0 {
        return Ok(*last.1);
    }

    let mut iter = mapping.iter().peekable();
    while let Some((&k1, &v1)) = iter.next() {
        if let Some((&k2, &v2)) = iter.peek() {
            if value >= k1 && value <= k2 {
                let range = k2 - k1;
                let val_range = v2 as f32 - v1 as f32;
                let offset = value - k1;
                let ratio = offset as f32 / range as f32;
                let interpolated = v1 as f32 + val_range * ratio;
                return Ok(interpolated.round() as i32);
            }
        }
    }

    Err("Interpolation failed".to_string())
}

/// Converts a volume value in millibels to a raw mixer control index using configured mappings.
pub fn convert_millibel_to_control_value(
    volume_control: &VolumeControlJson,
    millibel: i32,
) -> Result<u32, String> {
    let mut mapping = BTreeMap::new();
    for entry in &volume_control.millibel_control_index {
        mapping.insert(entry.volume_millibel, entry.volume_control);
    }
    let res = convert_volume_using_mapping(&mapping, millibel)?;
    Ok(res as u32)
}

/// Converts a raw mixer control index back to a volume value in millibels using
/// configured mappings.
#[allow(dead_code)]
pub fn convert_control_to_millibel_value(
    volume_control: &VolumeControlJson,
    control: u32,
) -> Result<i32, String> {
    let mut mapping = BTreeMap::new();
    for entry in &volume_control.millibel_control_index {
        mapping.insert(entry.volume_control, entry.volume_millibel);
    }
    convert_volume_using_mapping(&mapping, control as i32)
}

/// Translates a JSON deserialized configuration to a raw tinyalsa `pcm_config` struct.
pub fn to_tinyalsa_config(json: &PcmConfigJson) -> tinyalsa_rs::pcm_config {
    let format = match json.format.as_str() {
        "PCM_FORMAT_S8" => tinyalsa_rs::pcm_format_PCM_FORMAT_S8,
        "PCM_FORMAT_S16_LE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE,
        "PCM_FORMAT_S32_LE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S32_LE,
        "PCM_FORMAT_S24_LE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S24_LE,
        "PCM_FORMAT_S24_3LE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S24_3LE,
        "PCM_FORMAT_S16_BE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S16_BE,
        "PCM_FORMAT_S24_BE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S24_BE,
        "PCM_FORMAT_S24_3BE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S24_3BE,
        "PCM_FORMAT_S32_BE" => tinyalsa_rs::pcm_format_PCM_FORMAT_S32_BE,
        "PCM_FORMAT_FLOAT_LE" => tinyalsa_rs::pcm_format_PCM_FORMAT_FLOAT_LE,
        "PCM_FORMAT_FLOAT_BE" => tinyalsa_rs::pcm_format_PCM_FORMAT_FLOAT_BE,
        _ => tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE,
    };

    tinyalsa_rs::pcm_config {
        channels: json.channels,
        rate: json.rate,
        period_size: json.period_size,
        period_count: json.period_count,
        format,
        start_threshold: json.start_threshold.unwrap_or(0) as std::os::raw::c_ulong,
        stop_threshold: json.stop_threshold.unwrap_or(0) as std::os::raw::c_ulong,
        silence_threshold: json.silence_threshold.unwrap_or(0) as std::os::raw::c_ulong,
        silence_size: json.silence_size.unwrap_or(0) as std::os::raw::c_ulong,
        avail_min: json.avail_min.unwrap_or(0) as std::os::raw::c_ulong,
    }
}

/// Initializes logging for the daemon with standard Android logcat targets.
pub fn init_android_logging(tag: &str) {
    logger::init(
        logger::Config::default().with_tag_on_device(tag).with_max_level(log::LevelFilter::Info),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{VolumeControlJson, VolumeEntryJson};

    #[test]
    fn test_bytes_per_sample() {
        assert_eq!(bytes_per_sample(tinyalsa_rs::pcm_format_PCM_FORMAT_S8), 1);
        assert_eq!(bytes_per_sample(tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE), 2);
        assert_eq!(bytes_per_sample(tinyalsa_rs::pcm_format_PCM_FORMAT_S32_LE), 4);
    }

    #[test]
    fn test_upmix_mono_to_channels() {
        let mono = vec![0x11, 0x22, 0x33, 0x44]; // 2 frames of S16
                                                 // Stereo upmix
        let stereo = upmix_mono_to_channels(&mono, 2);
        assert_eq!(stereo, vec![0x11, 0x22, 0x11, 0x22, 0x33, 0x44, 0x33, 0x44]);

        // Quad upmix
        let quad = upmix_mono_to_channels(&mono, 4);
        assert_eq!(
            quad,
            vec![
                0x11, 0x22, 0x11, 0x22, 0x11, 0x22, 0x11, 0x22, 0x33, 0x44, 0x33, 0x44, 0x33, 0x44,
                0x33, 0x44
            ]
        );
    }

    #[test]
    fn test_volume_interpolation() {
        let control = VolumeControlJson {
            control_id: 1,
            millibel_control_index: vec![
                VolumeEntryJson { volume_millibel: -4000, volume_control: 0 },
                VolumeEntryJson { volume_millibel: -2000, volume_control: 50 },
                VolumeEntryJson { volume_millibel: 0, volume_control: 100 },
            ],
        };

        // Test boundary values
        assert_eq!(convert_millibel_to_control_value(&control, -5000).unwrap(), 0);
        assert_eq!(convert_millibel_to_control_value(&control, -4000).unwrap(), 0);
        assert_eq!(convert_millibel_to_control_value(&control, 1000).unwrap(), 100);

        // Test exact mapping entries
        assert_eq!(convert_millibel_to_control_value(&control, -2000).unwrap(), 50);
        assert_eq!(convert_millibel_to_control_value(&control, 0).unwrap(), 100);

        // Test interpolation
        assert_eq!(convert_millibel_to_control_value(&control, -3000).unwrap(), 25);
        assert_eq!(convert_millibel_to_control_value(&control, -1000).unwrap(), 75);

        // Test reverse mapping
        assert_eq!(convert_control_to_millibel_value(&control, 0).unwrap(), -4000);
        assert_eq!(convert_control_to_millibel_value(&control, 50).unwrap(), -2000);
        assert_eq!(convert_control_to_millibel_value(&control, 25).unwrap(), -3000);
        assert_eq!(convert_control_to_millibel_value(&control, 75).unwrap(), -1000);
        assert_eq!(convert_control_to_millibel_value(&control, 100).unwrap(), 0);
    }
}
