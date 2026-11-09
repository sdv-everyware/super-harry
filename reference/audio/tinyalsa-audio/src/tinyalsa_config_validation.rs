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

use crate::mixer::TinyalsaMixerPointer;
use crate::tinyalsa_config_parser;
use crate::TinyalsaAudioDevice;
use har_platform_api::audio::v2::audio_api::BaseAudioDevice;
use har_platform_api::error::Error;

/// Validates a config string, making sure it's valid JSON and that listed devices exist.
pub fn validate_config(config: &str) -> Result<(), Error> {
    let config = tinyalsa_config_parser::parse_json_string(config)?;
    for device in config {
        // SAFETY: pcm_params_get will return a null pointer
        // If invalid card and device values are passed to it,
        // So it's safe to call with any values.
        let device_params = unsafe {
            tinyalsa_rs::pcm_params_get(
                device.platform_audio_device.card_number,
                device.platform_audio_device.device_number,
                tinyalsa_rs::PCM_OUT,
            )
        };
        if device_params.is_null() {
            return Err(Error::from(format!(
                "Device {}, {} does not exist",
                device.platform_audio_device.card_number,
                device.platform_audio_device.device_number
            )));
        }
        // SAFETY: The `device_params` pointer has been checked to be non-null,
        // which upholds the safety contract of `verify_param_in_range`.
        unsafe {
            if let Err(err) = verify_param_in_range(
                device_params,
                tinyalsa_rs::pcm_param_PCM_PARAM_CHANNELS,
                device.platform_audio_device.pcm_config.channels,
            ) {
                return Err(Error::from(format!("PCM Channels outside supported range {:?}", err)));
            }
            if let Err(err) = verify_param_in_range(
                device_params,
                tinyalsa_rs::pcm_param_PCM_PARAM_RATE,
                device.platform_audio_device.pcm_config.rate,
            ) {
                return Err(Error::from(format!("PCM Rate outside supported range {:?}", err)));
            }
            if let Err(err) = verify_param_in_range(
                device_params,
                tinyalsa_rs::pcm_param_PCM_PARAM_PERIOD_SIZE,
                device.platform_audio_device.pcm_config.period_size,
            ) {
                return Err(Error::from(format!(
                    "PCM Period size outside supported range {:?}",
                    err
                )));
            }
            if let Err(err) = verify_param_in_range(
                device_params,
                tinyalsa_rs::pcm_param_PCM_PARAM_PERIODS,
                device.platform_audio_device.pcm_config.period_count,
            ) {
                return Err(Error::from(format!(
                    "PCM Period count outside supported range {:?}",
                    err
                )));
            }
        }
        if let Err(err) = validate_volume_control(&device.platform_audio_device) {
            return Err(Error::from(format!("Volume control failed validation {:?}", err)));
        }
    }
    Ok(())
}

/// # Safety
///
/// The caller must make sure that device_params is a valid structure
/// returned from pcm_params_get.
unsafe fn verify_param_in_range(
    device_params: *const tinyalsa_rs::pcm_params,
    param: tinyalsa_rs::pcm_param,
    value: u32,
) -> Result<(), Error> {
    // SAFETY: The caller ensures that device_params is passed to this function after retrieving the value from
    // pcm_params_get and a subsequent check against a null value.
    // Should device_params still be invalid, pcm_params_get_min will return 0 indicating an error
    let min_value = unsafe { tinyalsa_rs::pcm_params_get_min(device_params, param) };
    // SAFETY: device_params is passed to theis function after retrieving the value from
    // pcm_params_get and a subsequent check against a null value.
    // Should device_params still be invalid, pcm_params_get_min will return 0 indicating an error
    let max_value = unsafe { tinyalsa_rs::pcm_params_get_max(device_params, param) };

    if min_value == 0 && max_value == 0 {
        return Err(Error::from("PCM device is not valid!".to_string()));
    }

    if value < min_value || value > max_value {
        return Err(Error::from(format!(
            "Value {:?} outside allowed range [{:?} - {:?}]",
            value, min_value, max_value
        )));
    }
    Ok(())
}

fn validate_volume_control(audio_device: &TinyalsaAudioDevice) -> Result<(), Error> {
    if !audio_device.has_volume_control() {
        return Ok(());
    }
    // Mixer exists.
    let mixer = TinyalsaMixerPointer::open(&audio_device.card_number)?;
    let mixer_ptr = mixer.raw_ptr();

    // Control exists.
    // SAFETY: TinyalsaMixerPointer::open is guaranteed to return a valid mixer_ptr.
    // The returned pointer is also checked for null.
    let control =
        unsafe { tinyalsa_rs::mixer_get_ctl(mixer_ptr, audio_device.volume_control.control_id) };
    if control.is_null() {
        return Err(Error::Msg(format!(
            "Unable to get mixer control id {} on card {}",
            audio_device.volume_control.control_id, audio_device.card_number
        )));
    }
    // Control values in mapping within bounds of allowed values.
    let Some((config_control_min, config_control_max)) =
        audio_device.volume_control.control_value_bounds()
    else {
        return Err(Error::from("missing mapping between millibel and control"));
    };
    // SAFETY: control is valid here as it was just returned from mixer_get_ctl and
    // Checked for null.
    let control_min = unsafe { tinyalsa_rs::mixer_ctl_get_range_min(control) as u32 };
    // SAFETY: control is valid here as it was just returned from mixer_get_ctl and
    // Checked for null.
    let control_max = unsafe { tinyalsa_rs::mixer_ctl_get_range_max(control) as u32 };
    if config_control_min < control_min {
        return Err(Error::from(format!(
            "Invalid millibel mapping, minimum control ({}) outside allowed range, [{}, {}]",
            config_control_min, control_min, control_max
        )));
    }
    if config_control_max > control_max {
        return Err(Error::from(format!(
            "Invalid millibel mapping, maximum control ({}) outside allowed range, [{}, {}]",
            config_control_min, control_min, control_max
        )));
    }

    // Config control numbers exist.
    // SAFETY: control is valid here as it was just returned from mixer_get_ctl and
    // Checked for null.
    let control_numbers = unsafe { tinyalsa_rs::mixer_ctl_get_num_values(control) };
    for control_number in audio_device.volume_control.control_numbers.iter() {
        if *control_number >= control_numbers {
            return Err(Error::from(format!(
                "Invalid control number {:?} out of max {:?}",
                control_number,
                control_numbers - 1
            )));
        }
    }

    // No need to explicitly close the mixer, it will be dropped at the end of the function.
    Ok(())
}
