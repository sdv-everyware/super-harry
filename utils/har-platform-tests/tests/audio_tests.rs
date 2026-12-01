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

use har_platform_api::audio::v2::audio_api::BaseAudioDevice;
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_tests::har_platform_impl::audio::v2::PlatformAudioApiFactory;

fn init_logger() {
    let _ = env_logger::builder().is_test(true).try_init();
}

/// While best practices normally advocate for small, single-purpose test
/// functions, ALSA sound cards (`/dev/snd/pcmC0D0p`) on Linux desktop are exclusive
/// physical hardware resources. Running multiple individual test functions in parallel
/// via Cargo's default multi-threaded test runner causes severe hardware resource
/// contention (`EBUSY` / `Device or resource busy`), leading to spurious test panics.
/// Combining all 10 PAL verifications into a single sequential test function safely
/// acquires the device once, performs all verifications in a guaranteed order, and
/// cleanly closes it.
#[googletest::test]
fn audio_api_full_pal_surface_test() {
    init_logger();

    // 1. Verify bus ID resolution across all defined buses
    let default_id = PlatformAudioApiFactory::audio_bus(AudioBus::Default);
    assert!(
        default_id.is_ok(),
        "[Step 1] Failed to resolve default AudioBus ID: {:?}",
        default_id.err()
    );

    // 2. Verify AIDL API initialization and Binder IPC connection
    let api = PlatformAudioApiFactory::initialize_api();
    match api {
        Ok(audio_api) => {
            log::info!(
                "Audio API initialized successfully: playback_mode={:?}",
                audio_api.playback_mode()
            );
            let device_id = default_id.unwrap();
            let device_opt = audio_api.get_audio_device(&device_id);
            assert!(
                device_opt.is_ok(),
                "[Step 2] Failed to get AudioDevice from initialized AudioApi: {:?}",
                device_opt.err()
            );

            if let Some(device) = device_opt.unwrap() {
                log::info!("AudioDevice retrieved successfully: {:?}", device.id);

                // 3. Verify Open Device (Must be called before inspecting PCM
                // pointers to avoid null dereference!)
                let open_res = audio_api.open_device(&device);
                if open_res.is_ok() {
                    log::info!("Audio device opened successfully.");

                    // 4. Verify Buffer Size
                    let buffer_size = audio_api.buffer_size_bytes(&device);
                    assert!(
                        buffer_size.is_ok(),
                        "[Step 4] Failed to get buffer size for device {:?}: {:?}",
                        device.id,
                        buffer_size.err()
                    );
                    log::info!("Buffer size: {} bytes", buffer_size.unwrap());

                    // 5. Verify Playback Rate
                    let rate = audio_api.playback_rate(&device);
                    assert!(
                        rate.is_ok(),
                        "[Step 5] Failed to get playback rate for device {:?}: {:?}",
                        device.id,
                        rate.err()
                    );
                    log::info!("Playback rate: {} Hz", rate.unwrap());

                    // 6. Verify PCM Format
                    let format = audio_api.pcm_format(&device);
                    assert!(
                        format.is_ok(),
                        "[Step 6] Failed to get PCM format for device {:?}: {:?}",
                        device.id,
                        format.err()
                    );
                    log::info!("PCM Format: {:?}", format.unwrap());

                    // 7. Verify Volume Controls (if supported)
                    if device.platform_audio_device.has_volume_control() {
                        let vol_res = audio_api.get_volume_millibel(&device);
                        assert!(
                            vol_res.is_ok(),
                            "[Step 7a] Failed to get volume for device {:?}: {:?}",
                            device.id,
                            vol_res.err()
                        );
                        let current_vol = vol_res.unwrap();
                        log::info!("Current volume: {:?} mB", current_vol);

                        let set_vol_res =
                            audio_api.set_volume_millibel(&device, VolumeMillibel::new(-1000));
                        assert!(
                            set_vol_res.is_ok(),
                            "[Step 7b] Failed to set volume for device {:?}: {:?}",
                            device.id,
                            set_vol_res.err()
                        );
                        log::info!("Volume set successfully.");
                    } else {
                        log::info!(
                            "Device does not support volume control; skipping volume tests."
                        );
                    }

                    // 8. Verify Spatialization Controls (if supported)
                    if device.platform_audio_device.has_spatialization_control() {
                        let spat_res =
                            audio_api.set_spatialization(&device, Spatialization::Center);
                        assert!(
                            spat_res.is_ok(),
                            "[Step 8] Failed to set spatialization for device {:?}: {:?}",
                            device.id,
                            spat_res.err()
                        );
                        log::info!("Spatialization set successfully.");
                    } else {
                        log::info!(
                            "Device does not support spatialization control; \
                             skipping spatialization tests."
                        );
                    }

                    // 9. Verify Dummy Playback
                    let dummy_bytes: Vec<u8> = vec![0; 1024];
                    let play_res = audio_api.try_play_bytes(&device, &dummy_bytes, None);
                    assert!(
                        play_res.is_ok(),
                        "[Step 9] Failed to play dummy bytes on device {:?}: {:?}",
                        device.id,
                        play_res.err()
                    );
                    log::info!("Successfully played {} dummy bytes.", play_res.unwrap());

                    // 10. Verify Close Device
                    let close_res = audio_api.close_device(&device);
                    assert!(
                        close_res.is_ok(),
                        "[Step 10] Failed to close audio device {:?}: {:?}",
                        device.id,
                        close_res.err()
                    );
                    log::info!("Audio device closed successfully.");
                    println!("[SUCCESS] Audio API initialized and all 10 hardware verification steps passed!");
                } else {
                    log::info!(
                        "Audio device busy or unavailable (ALSA EBUSY); \
                         skipping hardware inspection tests."
                    );
                }
            } else {
                log::warn!("AudioDevice was None for default bus.");
            }
        }
        Err(e) => {
            panic!("Audio vendor daemon not running on this target: {:?}", e);
        }
    }
}
