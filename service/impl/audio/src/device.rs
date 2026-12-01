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

use crate::config::{SpatializationControlJson, VolumeControlJson};
use std::sync::{Arc, Mutex};

/// Safe RAII wrapper for a raw tinyalsa `pcm` device handle.
pub struct PcmDevice(pub *mut tinyalsa_rs::pcm);
// SAFETY: The tinyalsa PCM handle is a thin wrapper around a POSIX file descriptor and
// memory-mapped buffers. It does not possess any thread-affinity or thread-local
// constraints, making it safe to transfer ownership across thread boundaries.
// Concurrency safety is enforced by protecting it inside a Mutex.
unsafe impl Send for PcmDevice {}

impl Drop for PcmDevice {
    fn drop(&mut self) {
        if !self.0.is_null() {
            log::info!("PCM handle dropped, closing ALSA device.");
            // SAFETY: self.0 is verified as non-null and is a valid open PCM pointer.
            unsafe { crate::alsa::pcm_close(self.0) };
        }
    }
}

/// Safe RAII wrapper for a raw tinyalsa `mixer` device handle.
pub struct MixerDevice(pub *mut tinyalsa_rs::mixer);
// SAFETY: The tinyalsa mixer handle is a thin wrapper around a POSIX file descriptor.
// It does not possess any thread-affinity or thread-local constraints, making it
// safe to transfer ownership across thread boundaries. Concurrency safety is
// enforced by protecting it inside a Mutex.
unsafe impl Send for MixerDevice {}

impl Drop for MixerDevice {
    fn drop(&mut self) {
        if !self.0.is_null() {
            log::info!("Mixer handle dropped, closing ALSA mixer.");
            // SAFETY: self.0 is verified as non-null and is a valid open mixer pointer.
            unsafe { tinyalsa_rs::mixer_close(self.0) };
        }
    }
}

/// Shared synchronization block for managing the background idle-closer thread.
pub struct CloserControl {
    /// Timestamp of the last successful audio write event.
    pub last_write: Mutex<std::time::Instant>,
    /// Condition variable to signal write events or wake up early for exit.
    pub condvar: std::sync::Condvar,
}

/// Abstraction representing a physical ALSA audio interface device.
pub struct HarAudioDevice {
    /// Sound card index.
    pub card_number: u32,
    /// Device index on the sound card.
    pub device_number: u32,
    /// Static PCM properties.
    pub pcm_config: tinyalsa_rs::pcm_config,
    /// Optional volume control config.
    pub volume_control: Option<VolumeControlJson>,
    /// Optional spatialization control config.
    pub spatialization_control: Option<SpatializationControlJson>,
    /// The backing open device handle, protected by a Mutex.
    pub pcm_ptr: Mutex<Option<PcmDevice>>,
    /// State of the background auto-closer thread.
    pub closer: Mutex<Option<Arc<CloserControl>>>,
    /// Cached volume setting in millibels.
    pub last_volume_millibel_setting: std::sync::atomic::AtomicI32,
}

impl HarAudioDevice {
    /// Launches or updates the background self-terminating idle-closer thread.
    ///
    /// It resets the idle timer and ensures that a background loop is actively waiting
    /// to release the ALSA PCM device handle once it stays idle for more than 300ms.
    pub fn ensure_closer_running(self: &Arc<Self>) {
        let mut closer_opt = self.closer.lock().unwrap();
        if let Some(control) = closer_opt.as_ref() {
            *control.last_write.lock().unwrap() = std::time::Instant::now();
            control.condvar.notify_one();
        } else {
            let control = Arc::new(CloserControl {
                last_write: Mutex::new(std::time::Instant::now()),
                condvar: std::sync::Condvar::new(),
            });
            *closer_opt = Some(Arc::clone(&control));

            let device_clone = Arc::clone(self);
            std::thread::spawn(move || {
                let mut last_write = control.last_write.lock().unwrap();
                loop {
                    let now = std::time::Instant::now();
                    let elapsed = now.duration_since(*last_write);
                    if elapsed >= std::time::Duration::from_millis(300) {
                        drop(last_write); // Release lock before pcm_ptr to avoid deadlock!

                        let mut pcm = device_clone.pcm_ptr.lock().unwrap();
                        if pcm.is_some() {
                            log::info!(
                                "Device (card {}, device {}) idle for >300ms, auto-closing",
                                device_clone.card_number,
                                device_clone.device_number
                            );
                            *pcm = None;
                        }
                        *device_clone.closer.lock().unwrap() = None;
                        break;
                    } else {
                        let timeout = std::time::Duration::from_millis(300) - elapsed;
                        let result = control.condvar.wait_timeout(last_write, timeout).unwrap();
                        last_write = result.0;
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn test_closer_thread_lifecycle() {
        crate::alsa::PCM_OPEN_COUNT.store(0, Ordering::SeqCst);
        crate::alsa::PCM_CLOSE_COUNT.store(0, Ordering::SeqCst);

        let pcm_config = tinyalsa_rs::pcm_config {
            channels: 2,
            rate: 48000,
            period_size: 1024,
            period_count: 4,
            format: tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE,
            start_threshold: 0,
            stop_threshold: 0,
            silence_threshold: 0,
            silence_size: 0,
            avail_min: 0,
        };

        let device = Arc::new(HarAudioDevice {
            card_number: 0,
            device_number: 0,
            pcm_config,
            volume_control: None,
            spatialization_control: None,
            pcm_ptr: Mutex::new(Some(PcmDevice(std::ptr::dangling_mut()))),
            closer: Mutex::new(None),
            last_volume_millibel_setting: std::sync::atomic::AtomicI32::new(0),
        });

        // 1. Trigger closer running
        device.ensure_closer_running();
        assert_eq!(crate::alsa::PCM_CLOSE_COUNT.load(Ordering::SeqCst), 0);

        // 2. Wait 150ms, keep alive write event
        std::thread::sleep(std::time::Duration::from_millis(150));
        device.ensure_closer_running();
        assert_eq!(crate::alsa::PCM_CLOSE_COUNT.load(Ordering::SeqCst), 0);

        // 3. Wait 200ms more (still under 300ms from keep alive)
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(crate::alsa::PCM_CLOSE_COUNT.load(Ordering::SeqCst), 0);

        // 4. Wait another 150ms (>300ms idle total from keep alive)
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(crate::alsa::PCM_CLOSE_COUNT.load(Ordering::SeqCst), 1);

        assert!(device.pcm_ptr.lock().unwrap().is_none());
    }
}
