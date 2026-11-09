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

use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;
use std::collections::BTreeMap;

use crate::mixer::volume_conversion::convert_volume_using_mapping;

pub type AudioVolumeControl = u32;

///// AudioDevice parameters used to control volume.
#[derive(Debug, PartialEq, Eq)]
pub struct VolumeControl {
    pub control_id: u32,
    pub control_numbers: Vec<u32>,
    millibel_to_control_mapping: BTreeMap<u32, u32>,
    control_to_millibel_mapping: BTreeMap<u32, u32>,
}

impl VolumeControl {
    /// Parses a volume control from JSON.
    ///
    /// Example JSON:
    ///
    /// {
    ///     "control_id": 96,
    ///     "control_numbers": [1, 2]
    ///     "millibel_control_index": [
    ///         {
    ///             "volume_millibel": 0,
    ///             "volume_control": 0
    ///         },
    ///         {
    ///             "volume_millibel": 5000,
    ///             "volume_control": 128
    ///         },
    ///         {
    ///             "volume_millibel": 13000,
    ///             "volume_control": 255
    ///         }
    ///     ]
    /// }
    pub fn from_json(json: &serde_json::Value) -> Result<Self, Error> {
        let control_id = json["control_id"]
            .as_u64()
            .ok_or(Error::Msg("Missing volume control_id".to_string()))?;

        let mut control_numbers = Vec::new();
        if let serde_json::Value::Array(values) = &json["control_numbers"] {
            for control_num in values {
                control_numbers.push(
                    control_num.as_u64().ok_or("Invalid format in \"control_numbers\"")? as u32,
                )
            }
        };

        let mut millibel_to_control_mapping = BTreeMap::new();
        let mut control_to_millibel_mapping = BTreeMap::new();

        match &json["millibel_control_index"] {
            serde_json::Value::Array(index_values) => {
                for conversion in index_values {
                    let volume_millibel = conversion["volume_millibel"]
                        .as_u64()
                        .ok_or(Error::Msg("Missing volume_millibel in mapping".to_string()))?;
                    let volume_control = conversion["volume_control"]
                        .as_u64()
                        .ok_or(Error::Msg("Missing volume_control in mapping".to_string()))?;
                    millibel_to_control_mapping
                        .insert(volume_millibel as u32, volume_control as u32);
                    control_to_millibel_mapping
                        .insert(volume_control as u32, volume_millibel as u32);
                }
            }
            _ => {
                return Err(Error::Msg(
                    "missing volume \"millibel_control_index\" of type Array".to_string(),
                ))
            }
        }
        Ok(VolumeControl {
            control_id: control_id as u32,
            control_numbers,
            millibel_to_control_mapping,
            control_to_millibel_mapping,
        })
    }

    pub fn convert_millibel_to_control_value(
        &self,
        millibel: &VolumeMillibel,
    ) -> Result<AudioVolumeControl, Error> {
        let control_volume =
            convert_volume_using_mapping(&self.millibel_to_control_mapping, &millibel.as_u32())?;
        Ok(control_volume)
    }

    pub fn convert_control_to_millibel_value(
        &self,
        control: &AudioVolumeControl,
    ) -> Result<VolumeMillibel, Error> {
        let control_volume =
            convert_volume_using_mapping(&self.control_to_millibel_mapping, control)?;
        Ok(VolumeMillibel::new(control_volume as i32))
    }

    /// Returns the configured bounds for Audio mixer control values
    pub fn control_value_bounds(&self) -> Option<(AudioVolumeControl, AudioVolumeControl)> {
        let (min_control, _) = self.control_to_millibel_mapping.first_key_value()?;
        let (max_control, _) = self.control_to_millibel_mapping.last_key_value()?;
        Some((*min_control, *max_control))
    }
}

#[cfg(test)]
mod audio_api_volume_tests {
    use super::*;

    #[test]
    fn from_json_parses_json_message() {
        let json: serde_json::Value = serde_json::from_str(
            "{
            \"control_id\": 123,
            \"control_numbers\": [1, 2],
            \"millibel_control_index\": [
                {
                    \"volume_millibel\": 0,
                    \"volume_control\": 0
                },
                {
                    \"volume_millibel\": 5000,
                    \"volume_control\": 128
                },
                {
                    \"volume_millibel\": 13000,
                    \"volume_control\": 255
                }
            ]
        }",
        )
        .unwrap();
        let parsed = VolumeControl::from_json(&json).expect("Failed to parse volume_control");

        assert_eq!(
            parsed,
            VolumeControl {
                control_id: 123,
                control_numbers: vec![1, 2],
                millibel_to_control_mapping: BTreeMap::from_iter([
                    (0, 0_u32),
                    (5_000, 128_u32),
                    (13_000, 255_u32),
                ]),
                control_to_millibel_mapping: BTreeMap::from_iter([
                    (0, 0),
                    (128, 5_000),
                    (255, 13_000),
                ]),
            }
        );
    }

    #[test]
    fn from_json_with_invalid_input_returns_error() {
        let json: serde_json::Value = serde_json::from_str("{}").unwrap();
        let parsed = VolumeControl::from_json(&json);

        assert!(parsed.is_err());
    }
}
