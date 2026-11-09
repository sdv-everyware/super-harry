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

use crate::error::Error;

/// Identifier for a Audio Device, used when selecting where to play audio.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AudioDeviceId(String);

impl AudioDeviceId {
    /// Creates a new AudioDeviceId.
    pub fn new<S: Into<String>>(id: S) -> Self {
        AudioDeviceId(id.into())
    }

    /// Returns the underlying string representation of the AudioDeviceId.
    pub fn as_string(&self) -> String {
        self.0.clone()
    }
}

/// Representation of an Audio Device.
#[derive(Debug, PartialEq, Eq)]
pub struct AudioDevice<PlatformAudioDevice: std::fmt::Debug + Send + Sync> {
    /// Unique identifier for the audio device.
    pub id: AudioDeviceId,
    /// Platform specific audio device.
    pub platform_audio_device: PlatformAudioDevice,
}

impl<PlatformAudioDevice: std::fmt::Debug + Send + Sync> AudioDevice<PlatformAudioDevice> {
    /// Creates a new AudioDevice.
    pub fn new(id: AudioDeviceId, platform_audio_device: PlatformAudioDevice) -> Self {
        AudioDevice { id, platform_audio_device }
    }

    /// Parses an AudioDevice config from JSON.
    pub fn from_json(
        json: &serde_json::Value,
        playform_device_parser: fn(&serde_json::Value) -> Result<PlatformAudioDevice, Error>,
    ) -> Result<Self, Error> {
        let id = json["id"]
            .as_str()
            .ok_or(Error::Msg("AudioDevice config was missing String type \"id\"".to_string()))?;
        let platform_audio_device = playform_device_parser(&json["platform_audio_device"])?;

        Ok(AudioDevice { id: AudioDeviceId::new(id), platform_audio_device })
    }
}

#[cfg(test)]
mod audio_api_audio_device_tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct PlatformAudioDeviceImpl {
        inner_data: String,
    }

    #[test]
    fn test_as_string() {
        let device_id = AudioDeviceId::new("my_device");
        assert_eq!(device_id.as_string(), "my_device");
    }

    #[test]
    fn from_json_parses_json_message() {
        let json: serde_json::Value = serde_json::from_str(
            "{
            \"id\": \"default_device\",
            \"platform_audio_device\": {
                \"inner_data\": \"Data configuring Platform Audio Device\"
            }
        }",
        )
        .unwrap();
        let parsed =
            AudioDevice::<PlatformAudioDeviceImpl>::from_json(&json, |platform_device_json| {
                Ok(PlatformAudioDeviceImpl {
                    inner_data: platform_device_json["inner_data"].as_str().unwrap().to_string(),
                })
            })
            .expect("Failed to parse spatialization_control");

        assert_eq!(
            parsed,
            AudioDevice::<PlatformAudioDeviceImpl> {
                id: AudioDeviceId::new("default_device"),
                platform_audio_device: PlatformAudioDeviceImpl {
                    inner_data: "Data configuring Platform Audio Device".into(),
                }
            }
        );
    }

    #[test]
    fn from_json_with_invalid_input_returns_error() {
        let json: serde_json::Value = serde_json::from_str("{}").unwrap();
        let parsed = AudioDevice::<PlatformAudioDeviceImpl>::from_json(&json, |_| {
            Ok(PlatformAudioDeviceImpl { inner_data: "whatever".into() })
        });

        assert!(parsed.is_err());
    }
}
