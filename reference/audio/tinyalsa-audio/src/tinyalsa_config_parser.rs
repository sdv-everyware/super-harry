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

use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::error::Error;

use crate::TinyalsaAudioDevice;

/// Parses a JSON String to a list of Tinyalsa Audio Devices.
pub fn parse_json_string<S: Into<String>>(
    json_string: S,
) -> Result<Vec<AudioDevice<TinyalsaAudioDevice>>, Error> {
    let json_object: serde_json::Value = serde_json::from_str(json_string.into().as_str())?;

    match &json_object["audio_devices"] {
        serde_json::Value::Array(devices_json) => {
            let mut devices = Vec::new();
            for device_json in devices_json {
                devices.push(AudioDevice::from_json(device_json, TinyalsaAudioDevice::from_json)?);
            }
            Ok(devices)
        }
        _ => Err(Error::Msg(
            "Tinyalsa device config missing key \"audio_devices\" of type Array".to_string(),
        )),
    }
}
