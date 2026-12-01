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

//! Standalone Audio Vendor Daemon implementing the IHarAudioVendor AIDL HAL interface.

use binder::{BinderFeatures, ProcessState};
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::IHarAudioVendor::BnHarAudioVendor;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

mod alsa;
mod config;
mod device;
mod service;
mod utils;

use config::AudioDevicesConfig;
use device::HarAudioDevice;
use service::HarAudioVendorService;
use utils::{init_android_logging, to_tinyalsa_config};

fn main() {
    init_android_logging("har_audio");
    let config_path = "/vendor/etc/displaysafety/audio_device_config.json";
    let config_json_fallback = include_str!("cuttlefish-audio-device-config.json");
    let config_json = match std::fs::read_to_string(config_path) {
        Ok(content) => {
            log::info!("Loaded audio config from {}", config_path);
            content
        }
        Err(e) => {
            log::warn!("Failed to read {}, using embedded config. Error: {:?}", config_path, e);
            config_json_fallback.to_string()
        }
    };

    let config: AudioDevicesConfig =
        serde_json::from_str(&config_json).expect("Failed to parse audio device config JSON");

    let mut devices = HashMap::new();
    let mut default_device = None;

    for dev_json in config.audio_devices {
        let p_dev = dev_json.platform_audio_device;
        let tinyalsa_config = to_tinyalsa_config(&p_dev.pcm_config);
        let device = Arc::new(HarAudioDevice {
            card_number: p_dev.card_number,
            device_number: p_dev.device_number,
            pcm_config: tinyalsa_config,
            volume_control: p_dev.volume_control,
            spatialization_control: p_dev.spatialization_control,
            pcm_ptr: Mutex::new(None),
            closer: Mutex::new(None),
            last_volume_millibel_setting: std::sync::atomic::AtomicI32::new(0),
        });

        if dev_json.id == "default_device" {
            default_device = Some(Arc::clone(&device));
        }
        devices.insert(dev_json.id, device);
    }

    let default_device = default_device.expect("Config missing 'default_device' definition");

    let service =
        HarAudioVendorService { devices, mixers: Mutex::new(HashMap::new()), default_device };

    let binder_service = BnHarAudioVendor::new_binder(service, BinderFeatures::default());

    binder::add_service(
        "com.google.displaysafety.audio.IHarAudioVendor/default",
        binder_service.as_binder(),
    )
    .expect("Failed to register com.google.displaysafety.audio.IHarAudioVendor/default");

    log::info!("HarAudioVendorService registered successfully. Joining thread pool...");
    ProcessState::join_thread_pool();
}
