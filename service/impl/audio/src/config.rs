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

use serde::Deserialize;

/// Volume interpolation lookup entry pairing a millibel level with a raw mixer control index.
#[derive(Deserialize, Clone, Debug)]
pub struct VolumeEntryJson {
    /// Target volume in millibels.
    pub volume_millibel: i32,
    /// Matching control value/index to set on the ALSA mixer.
    pub volume_control: i32,
}

/// Description of the ALSA mixer controls mapping for device volume.
#[derive(Deserialize, Clone, Debug)]
pub struct VolumeControlJson {
    /// ID of the mixer control responsible for volume adjustment.
    pub control_id: u32,
    /// List of millibel-to-index mapping entries for interpolation.
    pub millibel_control_index: Vec<VolumeEntryJson>,
}

/// Description of the ALSA mixer controls mapping for spatialization.
#[derive(Deserialize, Clone, Debug)]
pub struct SpatializationControlJson {
    /// ID of the mixer control responsible for spatialization toggle.
    pub control_id: u32,
}

/// Hardware PCM audio configuration parameters.
#[derive(Deserialize, Clone, Debug)]
pub struct PcmConfigJson {
    /// Number of audio channels.
    pub channels: u32,
    /// Sampling rate in Hertz.
    pub rate: u32,
    /// Period size in frames.
    pub period_size: u32,
    /// Number of periods.
    pub period_count: u32,
    /// String representation of the PCM format (e.g. "PCM_FORMAT_S16_LE").
    pub format: String,
    /// Threshold to start playback, in frames.
    pub start_threshold: Option<u32>,
    /// Threshold to stop playback (underrun), in frames.
    pub stop_threshold: Option<u32>,
    /// Threshold to silence underrun, in frames.
    pub silence_threshold: Option<u32>,
    /// Size of silence to fill during underrun, in frames.
    pub silence_size: Option<u32>,
    /// Minimum available frames to wake up.
    pub avail_min: Option<u32>,
}

/// Lower-level ALSA driver coordinates and hardware configurations.
#[derive(Deserialize, Clone, Debug)]
pub struct PlatformAudioDeviceJson {
    /// ALSA sound card index.
    pub card_number: u32,
    /// ALSA device index on the sound card.
    pub device_number: u32,
    /// Configured PCM parameters.
    pub pcm_config: PcmConfigJson,
    /// Optional volume control details.
    pub volume_control: Option<VolumeControlJson>,
    /// Optional spatialization control details.
    pub spatialization_control: Option<SpatializationControlJson>,
}

/// JSON configuration entry representing a logical audio device.
#[derive(Deserialize, Clone, Debug)]
pub struct AudioDeviceJson {
    /// Identifier string for the audio device (e.g. "default_device").
    pub id: String,
    /// The backing hardware and driver properties.
    pub platform_audio_device: PlatformAudioDeviceJson,
}

/// Configuration structure representing the parsed audio devices config file.
#[derive(Deserialize, Clone, Debug)]
pub struct AudioDevicesConfig {
    /// List of configured audio devices.
    pub audio_devices: Vec<AudioDeviceJson>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_embedded_config() {
        let config_json = include_str!("cuttlefish-audio-device-config.json");
        let config: Result<AudioDevicesConfig, _> = serde_json::from_str(config_json);
        assert!(
            config.is_ok(),
            "Failed to parse cuttlefish-audio-device-config.json: {:?}",
            config.err()
        );

        let config = config.unwrap();
        assert!(!config.audio_devices.is_empty(), "Configuration should contain audio devices");

        // Assert we have the three standard devices
        let ids: Vec<&str> = config.audio_devices.iter().map(|d| d.id.as_str()).collect();
        assert!(ids.contains(&"default_device"));
        assert!(ids.contains(&"safety"));
        assert!(ids.contains(&"external"));
    }
}
