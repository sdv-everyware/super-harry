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

use std::fmt;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;
use std::sync::Mutex;

use har_platform_api::error::Error;
use log::warn;

use crate::mixer::SpatializationControl;
use crate::mixer::VolumeControl;
use har_platform_api::audio::v2::audio_api::BaseAudioDevice;
use log::error;
use std::os::raw::c_ulong;

/// Struct that represents a Tinyalsa audio device.
#[derive(Debug)]
pub struct TinyalsaPCMPointer(*mut tinyalsa_rs::pcm);

impl TinyalsaPCMPointer {
    /// Returns the raw pointer to the underlying tinyalsa pcm.
    pub fn raw_ptr(&self) -> *mut tinyalsa_rs::pcm {
        if self.0.is_null() {
            warn!("Getting pointer to non opened Tinyalsa PCM, make sure to call pcm_open");
        }
        self.0
    }

    /// Updates the PCM pointer with a new value.
    pub fn update(&mut self, pcm: *mut tinyalsa_rs::pcm) {
        self.0 = pcm;
    }

    /// Returns whether the underlying PCM stream is currently open.
    pub fn is_open(&self) -> bool {
        !self.0.is_null()
    }
}

/// FFI Pointers can never safely implement Send or Sync, so access should always
/// be wrapped in Arc<Mutex to protect it from some of the evils in the world.
// SAFETY: TinyalsaPCMPointer is a wrapper around a raw pointer. Thread safety is ensured by wrapping it in an Arc<Mutex<...>> which guarantees exclusive access.
unsafe impl Send for TinyalsaPCMPointer {}
// SAFETY: TinyalsaPCMPointer is a wrapper around a raw pointer. Thread safety is ensured by wrapping it in an Arc<Mutex<...>> which guarantees exclusive access.
unsafe impl Sync for TinyalsaPCMPointer {}

/// Struct that represents a Tinyalsa audio device.
pub struct TinyalsaAudioDevice {
    /// PCM pointer to the opened audio device.
    pub pcm_pointer: Arc<Mutex<TinyalsaPCMPointer>>,
    /// Card number of the PCM.
    pub card_number: u32,
    /// Device number of the PCM.
    pub device_number: u32,
    /// PCM configuration for the audio device.
    pub pcm_config: tinyalsa_rs::pcm_config,
    /// Volume control for the audio device.
    pub volume_control: VolumeControl,
    /// Spatialization control for the audio device.
    pub spatialization_control: SpatializationControl,
    /// Last volume millibel setting.
    pub last_volume_millibel_setting: AtomicU32,
    // TODO: Cache the last spatialization command to not re-issue already set values.
    // pub last_spatialization_setting: Mutex<Option<Spatialization>>,
}

impl Drop for TinyalsaAudioDevice {
    fn drop(&mut self) {
        if let Err(err) = self.close_device() {
            error!("Failed to close Tinyalsa PCM device {:?}", err);
        }
    }
}

impl TinyalsaAudioDevice {
    /// Parses a TinyalsaAudioDevice from JSON.
    /// Example input JSON:
    /// {
    ///     "card_number": 0,
    ///     "device_number": 0,
    ///     "pcm_config": {
    ///         "channels": 2,
    ///         "rate": 48000,
    ///         "period_size": 3072,
    ///         "period_count": 2,
    ///         "format": "PCM_FORMAT_S16_LE"
    ///     },
    ///     "volume_control": {
    ///         "control_id": 9,
    ///         "millibel_control_index": [
    ///             {
    ///                 "volume_millibel": 0,
    ///                 "volume_control": 0
    ///             },
    ///             {
    ///                 "volume_millibel": 13000,
    ///                 "volume_control": 255
    ///             }
    ///         ]
    ///     },
    ///     "spatialization_control": {
    ///         "control_id": 123
    ///     }
    /// }
    pub fn from_json(json: &serde_json::Value) -> Result<Self, Error> {
        Ok(TinyalsaAudioDevice {
            pcm_pointer: Arc::new(Mutex::new(TinyalsaPCMPointer(std::ptr::null_mut()))),
            card_number: json["card_number"]
                .as_u64()
                .ok_or(Error::Msg("Audio Device missing \"card_number\"".to_string()))?
                as u32,
            device_number: json["device_number"]
                .as_u64()
                .ok_or(Error::Msg("Audio Device missing \"device_number\"".to_string()))?
                as u32,
            pcm_config: parse_pcm_config(&json["pcm_config"])?,
            volume_control: VolumeControl::from_json(&json["volume_control"])?,
            spatialization_control: SpatializationControl::from_json(
                &json["spatialization_control"],
            )?,
            last_volume_millibel_setting: AtomicU32::new(0),
        })
    }
}

impl BaseAudioDevice for TinyalsaAudioDevice {
    /// Returns whether the audio device has volume control or not.
    fn has_volume_control(&self) -> bool {
        self.volume_control.control_id > 0
    }
    /// Returns whether the audio device has spatialization control or not.
    fn has_spatialization_control(&self) -> bool {
        self.spatialization_control.control_id > 0
    }
    /// Closes the PCM device and clears the pointer.
    fn close_device(&self) -> Result<(), Error> {
        let mut pcm_pointer = self.pcm_pointer.lock()?;
        if !pcm_pointer.0.is_null() {
            // SAFETY: pcm_pointer.0 is checked for nullity. It is assumed to be a valid pointer
            // to an opened PCM stream if not null, and pcm_close is the correct function to release it.
            unsafe { tinyalsa_rs::pcm_close(pcm_pointer.0) };
            pcm_pointer.0 = std::ptr::null_mut();
        }
        Ok(())
    }
}

impl fmt::Debug for TinyalsaAudioDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TinyalsaAudioDevice")
            .field(
                "PCM",
                &format!("card: {:?}, device: {:?}", self.card_number, self.device_number),
            )
            .field(
                "Config",
                &format!(
                    "channels: {:?}, buffer: {:?} x {:?} bytes, rate: {:?}Hz",
                    self.pcm_config.channels,
                    self.pcm_config.period_count,
                    self.pcm_config.period_size,
                    self.pcm_config.rate
                ),
            )
            .field(
                "Volume",
                &format!(
                    "control: {:?}, control_numbers: {:?}",
                    self.volume_control.control_id, self.volume_control.control_numbers
                ),
            )
            .field(
                "Spatialization",
                &format!("control: {:?}", self.spatialization_control.control_id),
            )
            .finish_non_exhaustive()
    }
}

/// Parses tinyalsa PCM config from JSON.
fn parse_pcm_config(json: &serde_json::Value) -> Result<tinyalsa_rs::pcm_config, Error> {
    Ok(tinyalsa_rs::pcm_config {
        channels: json["channels"]
            .as_u64()
            .ok_or(Error::Msg("Audio device config missing \"channels\"".to_string()))?
            as u32,
        rate: json["rate"]
            .as_u64()
            .ok_or(Error::Msg("Audio device config missing \"rate\"".to_string()))?
            as u32,
        period_size: json["period_size"]
            .as_u64()
            .ok_or(Error::Msg("Audio device config missing \"period_size\"".to_string()))?
            as u32,
        period_count: json["period_count"]
            .as_u64()
            .ok_or(Error::Msg("Audio device config missing \"period_count\"".to_string()))?
            as u32,
        format: get_pcm_format(
            json["format"]
                .as_str()
                .ok_or(Error::Msg("Audio device config missing \"format\"".to_string()))?,
        )?,
        start_threshold: json["start_threshold"].as_u64().unwrap_or(0) as c_ulong,
        stop_threshold: json["stop_threshold"].as_u64().unwrap_or(0) as c_ulong,
        silence_threshold: json["silence_threshold"].as_u64().unwrap_or(0) as c_ulong,
        silence_size: json["silence_size"].as_u64().unwrap_or(0) as c_ulong,
        avail_min: json["avail_min"].as_u64().unwrap_or(0) as c_ulong,
    })
}

fn get_pcm_format(format_string: &str) -> Result<tinyalsa_rs::pcm_format, Error> {
    match format_string {
        "PCM_FORMAT_S16_LE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE),
        "PCM_FORMAT_S32_LE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S32_LE),
        "PCM_FORMAT_S8" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S8),
        "PCM_FORMAT_S24_LE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S24_LE),
        "PCM_FORMAT_S24_3LE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S24_3LE),
        "PCM_FORMAT_S16_BE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S16_BE),
        "PCM_FORMAT_S24_BE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S24_BE),
        "PCM_FORMAT_S24_3BE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S24_3BE),
        "PCM_FORMAT_S32_BE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_S32_BE),
        "PCM_FORMAT_FLOAT_LE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_FLOAT_LE),
        "PCM_FORMAT_FLOAT_BE" => Ok(tinyalsa_rs::pcm_format_PCM_FORMAT_FLOAT_BE),
        _ => Err(Error::Msg("Invalid PCM format".to_string())),
    }
}

#[cfg(test)]
mod tinyalsa_audio_audio_device_tests {
    use super::*;

    #[test]
    fn from_json_parses_json_message() {
        let json: serde_json::Value = serde_json::from_str(
            "{
                \"card_number\": 1,
                \"device_number\": 2,
                \"pcm_config\": {
                    \"channels\": 2,
                    \"rate\": 48000,
                    \"period_size\": 3072,
                    \"period_count\": 2,
                    \"format\": \"PCM_FORMAT_S16_LE\",
                    \"start_threshold\": 10,
                    \"stop_threshold\": 11,
                    \"silence_threshold\": 12,
                    \"silence_size\": 13,
                    \"avail_min\": 14
                },
                \"volume_control\": {
                    \"control_id\": 96,
                    \"millibel_control_index\": [
                        {
                            \"volume_millibel\": 0,
                            \"volume_control\": 0
                        },
                        {
                            \"volume_millibel\": 13000,
                            \"volume_control\": 255
                        }
                    ]
                },
                \"spatialization_control\": {
                    \"control_id\": 123
                }
            }",
        )
        .unwrap();
        let parsed = TinyalsaAudioDevice::from_json(&json).expect("Failed to parse audio device");

        assert_eq!(parsed.card_number, 1);
        assert_eq!(parsed.device_number, 2);
        assert_eq!(parsed.pcm_config.channels, 2);
        assert_eq!(parsed.pcm_config.rate, 48_000);
        assert_eq!(parsed.pcm_config.period_size, 3072);
        assert_eq!(parsed.pcm_config.period_count, 2);
        assert_eq!(parsed.pcm_config.format, tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE);
        assert_eq!(parsed.pcm_config.start_threshold, 10);
        assert_eq!(parsed.pcm_config.stop_threshold, 11);
        assert_eq!(parsed.pcm_config.silence_threshold, 12);
        assert_eq!(parsed.pcm_config.silence_size, 13);
        assert_eq!(parsed.pcm_config.avail_min, 14);

        assert_eq!(parsed.volume_control.control_id, 96);
        assert_eq!(parsed.volume_control.control_value_bounds(), Some((0, 255)));

        assert_eq!(parsed.spatialization_control.control_id, 123);
    }

    #[test]
    fn from_json_with_invalid_input_returns_error() {
        let json: serde_json::Value = serde_json::from_str("{}").unwrap();
        let parsed = TinyalsaAudioDevice::from_json(&json);

        assert!(parsed.is_err());
    }
}
