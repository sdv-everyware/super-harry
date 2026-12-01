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

pub use imp::*;

#[cfg(not(test))]
mod imp {
    pub unsafe fn pcm_open(
        card: u32,
        device: u32,
        flags: u32,
        config: &tinyalsa_rs::pcm_config,
    ) -> *mut tinyalsa_rs::pcm {
        // SAFETY: Delegated to safety contract of tinyalsa_rs::pcm_open caller.
        unsafe { tinyalsa_rs::pcm_open(card, device, flags, config) }
    }

    pub unsafe fn pcm_close(pcm: *mut tinyalsa_rs::pcm) {
        // SAFETY: Delegated to safety contract of tinyalsa_rs::pcm_close caller.
        unsafe { tinyalsa_rs::pcm_close(pcm) };
    }

    pub unsafe fn pcm_is_ready(pcm: *mut tinyalsa_rs::pcm) -> i32 {
        // SAFETY: Delegated to safety contract of tinyalsa_rs::pcm_is_ready caller.
        unsafe { tinyalsa_rs::pcm_is_ready(pcm) }
    }

    pub unsafe fn pcm_get_error(pcm: *mut tinyalsa_rs::pcm) -> *const std::os::raw::c_char {
        // SAFETY: Delegated to safety contract of tinyalsa_rs::pcm_get_error caller.
        unsafe { tinyalsa_rs::pcm_get_error(pcm) }
    }
}

#[cfg(test)]
mod imp {
    use std::sync::atomic::{AtomicU32, Ordering};

    pub static PCM_OPEN_COUNT: AtomicU32 = AtomicU32::new(0);
    pub static PCM_CLOSE_COUNT: AtomicU32 = AtomicU32::new(0);

    pub unsafe fn pcm_open(
        _card: u32,
        _device: u32,
        _flags: u32,
        _config: &tinyalsa_rs::pcm_config,
    ) -> *mut tinyalsa_rs::pcm {
        PCM_OPEN_COUNT.fetch_add(1, Ordering::SeqCst);
        std::ptr::dangling_mut()
    }

    pub unsafe fn pcm_close(_pcm: *mut tinyalsa_rs::pcm) {
        PCM_CLOSE_COUNT.fetch_add(1, Ordering::SeqCst);
    }

    pub unsafe fn pcm_is_ready(_pcm: *mut tinyalsa_rs::pcm) -> i32 {
        1
    }

    pub unsafe fn pcm_get_error(_pcm: *mut tinyalsa_rs::pcm) -> *const std::os::raw::c_char {
        std::ptr::null()
    }
}
