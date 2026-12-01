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

use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};
use std::sync::{Arc, Mutex};

use binder::{ExceptionCode, Interface, Result as BinderResult, Status};
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::AudioUsage::AudioUsage;
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::IHarAudioVendor::IHarAudioVendor;
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::PcmFormat::PcmFormat as AidlPcmFormat;
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::PlaybackMode::PlaybackMode as AidlPlaybackMode;

use crate::device::{HarAudioDevice, MixerDevice};
use crate::utils::{
    bytes_per_sample, convert_control_to_millibel_value, convert_millibel_to_control_value,
    upmix_mono_to_channels,
};

/// AIDL HAL Binder implementation for the hardware audio vendor service.
pub struct HarAudioVendorService {
    /// Map of logical device identifiers to audio devices.
    pub devices: HashMap<String, Arc<HarAudioDevice>>,
    /// Cached open mixer interfaces, indexed by card number.
    pub mixers: Mutex<HashMap<u32, Arc<Mutex<MixerDevice>>>>,
    /// Default audio device fallback.
    pub default_device: Arc<HarAudioDevice>,
}

impl Interface for HarAudioVendorService {}

impl HarAudioVendorService {
    /// Helper to retrieve or lazily open the ALSA mixer interface for a sound card.
    fn get_mixer(&self, card: u32) -> Result<Arc<Mutex<MixerDevice>>, String> {
        let mut mixers = self.mixers.lock().unwrap();
        if let Some(mixer) = mixers.get(&card) {
            return Ok(Arc::clone(mixer));
        }

        // SAFETY: card is a valid sound card ID. mixer_open checks hardware availability and returns null on failure.
        let ptr = unsafe { tinyalsa_rs::mixer_open(card) };
        if ptr.is_null() {
            return Err(format!("Failed to open mixer for card {}", card));
        }

        let mixer = Arc::new(Mutex::new(MixerDevice(ptr)));
        mixers.insert(card, Arc::clone(&mixer));
        Ok(mixer)
    }

    /// Maps a Binder HAL `AudioUsage` to the corresponding local physical device identifier.
    fn get_device(&self, usage: AudioUsage) -> Arc<HarAudioDevice> {
        let device_id_str = match usage {
            AudioUsage::SAFETY_CHIME => "safety",
            AudioUsage::SYSTEM_SOUND => "external",
            _ => "default_device",
        };
        self.devices.get(device_id_str).cloned().unwrap_or_else(|| Arc::clone(&self.default_device))
    }

    /// Helper to enforce that a device is open before executing operations.
    fn check_device_open(&self, usage: AudioUsage) -> BinderResult<()> {
        let device = self.get_device(usage);
        let pcm_opt = device.pcm_ptr.lock().unwrap();
        if pcm_opt.is_none() {
            return Err(Status::new_exception_str(
                ExceptionCode::ILLEGAL_STATE,
                Some("Device is not open"),
            ));
        }
        Ok(())
    }
}

impl IHarAudioVendor for HarAudioVendorService {
    fn getPlaybackMode(&self) -> BinderResult<AidlPlaybackMode> {
        Ok(AidlPlaybackMode::BLOCKING)
    }

    fn hasVolumeControl(&self, usage: AudioUsage) -> BinderResult<bool> {
        let device = self.get_device(usage);
        Ok(device.volume_control.is_some())
    }

    fn hasSpatializationControl(&self, usage: AudioUsage) -> BinderResult<bool> {
        let device = self.get_device(usage);
        Ok(device.spatialization_control.is_some())
    }

    fn openDevice(&self, usage: AudioUsage) -> BinderResult<()> {
        log::info!("openDevice called on HarAudioVendorService for usage {:?}", usage);
        let device = self.get_device(usage);
        let mut pcm_opt = device.pcm_ptr.lock().unwrap();
        if pcm_opt.is_some() {
            return Ok(());
        }

        let flags = tinyalsa_rs::PCM_OUT;
        // SAFETY: card_number and device_number are validated by the json configuration.
        // pcm_config structure matches tinyalsa expectations.
        let ptr = unsafe {
            crate::alsa::pcm_open(
                device.card_number,
                device.device_number,
                flags,
                &device.pcm_config,
            )
        };

        let is_ready = if !ptr.is_null() {
            // SAFETY: ptr is checked for nullity. pcm_is_ready checks if ALSA stream is configured.
            unsafe { crate::alsa::pcm_is_ready(ptr) != 0 }
        } else {
            false
        };

        if !is_ready {
            let err_msg = if !ptr.is_null() {
                // SAFETY: ptr is non-null open ALSA device pointer.
                let err = unsafe { crate::alsa::pcm_get_error(ptr) };
                let msg = if !err.is_null() {
                    // SAFETY: err is a valid C-string pointer returned by pcm_get_error.
                    unsafe { CStr::from_ptr(err).to_string_lossy().into_owned() }
                } else {
                    "Unknown PCM error".to_string()
                };
                // SAFETY: ptr is non-null open ALSA device pointer being closed on error.
                unsafe { crate::alsa::pcm_close(ptr) };
                msg
            } else {
                "Failed to open PCM".to_string()
            };
            log::warn!(
                "Physical ALSA device open failed ({}). Falling back to virtual PCM sink mode.",
                err_msg
            );
            *pcm_opt = Some(crate::device::PcmDevice(std::ptr::null_mut()));
            drop(pcm_opt);
            device.ensure_closer_running();
            return Ok(());
        }

        *pcm_opt = Some(crate::device::PcmDevice(ptr));
        drop(pcm_opt);
        device.ensure_closer_running();
        Ok(())
    }

    fn closeDevice(&self, usage: AudioUsage) -> BinderResult<()> {
        log::info!("closeDevice called on HarAudioVendorService for usage {:?}", usage);
        let device = self.get_device(usage);
        let mut pcm = device.pcm_ptr.lock().unwrap();
        *pcm = None; // Automatically drops and closes PCM handle!
        drop(pcm);

        let closer_opt = device.closer.lock().unwrap();
        if let Some(control) = closer_opt.as_ref() {
            *control.last_write.lock().unwrap() =
                std::time::Instant::now() - std::time::Duration::from_secs(10);
            control.condvar.notify_one();
        }
        Ok(())
    }

    fn getBufferSizeBytes(&self, usage: AudioUsage) -> BinderResult<i32> {
        self.check_device_open(usage)?;
        let device = self.get_device(usage);
        let bytes = device.pcm_config.period_size * bytes_per_sample(device.pcm_config.format);
        Ok(bytes as i32)
    }

    fn getPlaybackRate(&self, usage: AudioUsage) -> BinderResult<f64> {
        self.check_device_open(usage)?;
        let device = self.get_device(usage);
        let bytes_per_sec =
            device.pcm_config.rate as f64 * bytes_per_sample(device.pcm_config.format) as f64;
        Ok(bytes_per_sec)
    }

    fn getPcmFormat(&self, usage: AudioUsage) -> BinderResult<AidlPcmFormat> {
        self.check_device_open(usage)?;
        Ok(AidlPcmFormat::PCM_FORMAT_S16_LE)
    }

    fn queuePlayBytes(&self, usage: AudioUsage, bytes: &[u8]) -> BinderResult<i32> {
        log::info!("queuePlayBytes received {} bytes for usage {:?}", bytes.len(), usage);
        self.check_device_open(usage)?;
        let device = self.get_device(usage);
        let pcm_opt = device.pcm_ptr.lock().unwrap();
        device.ensure_closer_running();

        let pcm = pcm_opt.as_ref().unwrap();

        if pcm.0.is_null() {
            return Ok(bytes.len() as i32);
        }

        let pcm_bytes = upmix_mono_to_channels(bytes, device.pcm_config.channels);
        let bytes_per_frame = device.pcm_config.channels * 2; // S16_LE assumed
        let frames_to_write = pcm_bytes.len() / bytes_per_frame as usize;

        // SAFETY: pcm.0 is verified as open. pcm_bytes buffer is valid,
        // frames_to_write corresponds to size.
        let res = unsafe {
            tinyalsa_rs::pcm_writei(
                pcm.0,
                pcm_bytes.as_ptr() as *const c_void,
                frames_to_write as u32,
            )
        };

        if res < 0 {
            // SAFETY: pcm.0 is a valid open PCM pointer.
            let err = unsafe { crate::alsa::pcm_get_error(pcm.0) };
            let err_msg = if !err.is_null() {
                // SAFETY: err is a valid C-string pointer returned by pcm_get_error.
                unsafe { CStr::from_ptr(err).to_string_lossy().into_owned() }
            } else {
                "pcm_writei failed".to_string()
            };
            log::error!("pcm_writei failed: {}", err_msg);
            return Err(Status::new_service_specific_error(
                3,
                Some(&CString::new(err_msg).unwrap()),
            ));
        }

        let frames_accepted = res as usize;
        let played_device_bytes = frames_accepted * (device.pcm_config.channels as usize * 2);
        let played_mono_bytes = played_device_bytes / device.pcm_config.channels as usize;
        Ok(played_mono_bytes as i32)
    }

    fn isReadyForMoreBytes(&self, usage: AudioUsage, _timeout_nanos: i64) -> BinderResult<bool> {
        self.check_device_open(usage)?;
        Ok(true)
    }

    fn getBytesPendingPlayback(&self, usage: AudioUsage) -> BinderResult<i32> {
        self.check_device_open(usage)?;
        Ok(0)
    }

    fn flushRemainingBytes(&self, usage: AudioUsage, _timeout_nanos: i64) -> BinderResult<i64> {
        self.check_device_open(usage)?;
        Ok(0)
    }

    fn hasFlushCompleted(&self, usage: AudioUsage, _completion_token: i64) -> BinderResult<bool> {
        self.check_device_open(usage)?;
        Ok(true)
    }

    fn stopFlush(&self, usage: AudioUsage) -> BinderResult<()> {
        self.check_device_open(usage)?;
        Ok(())
    }

    fn setVolumeMillibel(&self, usage: AudioUsage, volume: i32) -> BinderResult<()> {
        let device = self.get_device(usage);
        let Some(volume_control) = &device.volume_control else {
            return Err(Status::new_service_specific_error(
                4,
                Some(&CString::new("Volume control not supported").unwrap()),
            ));
        };

        let card = device.card_number;
        let mixer = self
            .get_mixer(card)
            .map_err(|e| Status::new_service_specific_error(5, Some(&CString::new(e).unwrap())))?;

        let val = convert_volume_millibel_to_control_value(volume_control, volume)
            .map_err(|e| Status::new_service_specific_error(6, Some(&CString::new(e).unwrap())))?;

        let mixer_lock = mixer.lock().unwrap();
        // SAFETY: mixer_lock.0 is a valid open mixer pointer.
        let control =
            unsafe { tinyalsa_rs::mixer_get_ctl(mixer_lock.0, volume_control.control_id) };
        if control.is_null() {
            device.last_volume_millibel_setting.store(volume, std::sync::atomic::Ordering::Relaxed);
            return Ok(());
        }

        // SAFETY: control is verified as non-null.
        unsafe {
            tinyalsa_rs::mixer_ctl_set_value(control, 0, val as std::os::raw::c_int);
        }
        device.last_volume_millibel_setting.store(volume, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn getVolumeMillibel(&self, usage: AudioUsage) -> BinderResult<i32> {
        let device = self.get_device(usage);
        let Some(volume_control) = &device.volume_control else {
            return Err(Status::new_service_specific_error(
                4,
                Some(&CString::new("Volume control not supported").unwrap()),
            ));
        };

        let card = device.card_number;
        let mixer = self
            .get_mixer(card)
            .map_err(|e| Status::new_service_specific_error(5, Some(&CString::new(e).unwrap())))?;

        let mixer_lock = mixer.lock().unwrap();
        // SAFETY: mixer_lock.0 is a valid open mixer pointer.
        let control =
            unsafe { tinyalsa_rs::mixer_get_ctl(mixer_lock.0, volume_control.control_id) };
        if control.is_null() {
            return Ok(
                device.last_volume_millibel_setting.load(std::sync::atomic::Ordering::Relaxed)
                    as i32,
            );
        }

        // SAFETY: control is verified as non-null.
        let _val = unsafe { tinyalsa_rs::mixer_ctl_get_value(control, 0) } as u32;
        Ok(device.last_volume_millibel_setting.load(std::sync::atomic::Ordering::Relaxed) as i32)
    }

    fn setSpatialization(&self, usage: AudioUsage, spatialization: i32) -> BinderResult<()> {
        let device = self.get_device(usage);
        let Some(spatialization_control) = &device.spatialization_control else {
            return Ok(());
        };

        let card = device.card_number;
        let mixer = self
            .get_mixer(card)
            .map_err(|e| Status::new_service_specific_error(5, Some(&CString::new(e).unwrap())))?;

        let mixer_lock = mixer.lock().unwrap();
        // SAFETY: mixer_lock.0 is a valid open mixer pointer.
        let control =
            unsafe { tinyalsa_rs::mixer_get_ctl(mixer_lock.0, spatialization_control.control_id) };
        if control.is_null() {
            return Ok(());
        }

        let val = if spatialization == 1 { 0 } else { 1 };
        // SAFETY: control is verified as non-null.
        unsafe {
            tinyalsa_rs::mixer_ctl_set_value(control, 0, val);
        }
        Ok(())
    }

    fn setCustomParameter(
        &self,
        _usage: AudioUsage,
        _param_id: &str,
        _serialized_vehicle_data: &[u8],
    ) -> BinderResult<()> {
        Ok(())
    }

    fn getCustomParameter(&self, _usage: AudioUsage, _param_id: &str) -> BinderResult<Vec<u8>> {
        Ok(Vec::new())
    }
}

// Wrapper helpers to avoid mapping functions names conflicts
fn convert_volume_millibel_to_control_value(
    volume_control: &crate::config::VolumeControlJson,
    millibel: i32,
) -> Result<u32, String> {
    convert_millibel_to_control_value(volume_control, millibel)
}

#[allow(dead_code)]
fn convert_control_to_volume_millibel_value(
    volume_control: &crate::config::VolumeControlJson,
    control: u32,
) -> Result<i32, String> {
    convert_control_to_millibel_value(volume_control, control)
}
