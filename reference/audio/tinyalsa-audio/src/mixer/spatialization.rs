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

use har_platform_api::error::Error;

/// AudioDevice parameters to control spatialization.
#[derive(Debug, PartialEq, Eq)]
pub struct SpatializationControl {
    pub control_id: u32,
}

impl SpatializationControl {
    /// Parses a spatialization control struct from JSON
    pub fn from_json(json: &serde_json::Value) -> Result<Self, Error> {
        let control_id = json["control_id"]
            .as_u64()
            .ok_or(Error::Msg("Missing spatialization control_id".to_string()))?;

        Ok(SpatializationControl { control_id: control_id as u32 })
    }
}

#[cfg(test)]
mod audio_api_spatialization_tests {
    use super::*;

    #[test]
    fn from_json_parses_json_message() {
        let json: serde_json::Value = serde_json::from_str(
            "{
            \"control_id\": 123
        }",
        )
        .unwrap();
        let parsed = SpatializationControl::from_json(&json)
            .expect("Failed to parse spatialization_control");

        assert_eq!(parsed, SpatializationControl { control_id: 123 });
    }

    #[test]
    fn from_json_with_invalid_input_returns_error() {
        let json: serde_json::Value = serde_json::from_str("{}").unwrap();
        let parsed = SpatializationControl::from_json(&json);

        assert!(parsed.is_err());
    }
}
