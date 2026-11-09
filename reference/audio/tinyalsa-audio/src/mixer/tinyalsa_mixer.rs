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

use har_platform_api::error::Error;
use log::warn;

use crate::tinyalsa_audio_api::SoundCardNumber;

#[derive(Debug)]
pub struct TinyalsaMixerPointer(*mut tinyalsa_rs::mixer);

impl Drop for TinyalsaMixerPointer {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: This is called when the TinyalsaMixerPointer is dropped.
            // The pointer is guaranteed to be valid and non-null from the check.
            // It is safe to close the mixer handle at this point.
            unsafe { tinyalsa_rs::mixer_close(self.0) };
        }
    }
}

impl TinyalsaMixerPointer {
    pub fn open(sound_card_number: &SoundCardNumber) -> Result<Self, Error> {
        // SAFETY: This is a FFI call to the tinyalsa library. The returned pointer
        // is checked for null to ensure it is valid.
        let mixer_ptr: *mut tinyalsa_rs::mixer =
            unsafe { tinyalsa_rs::mixer_open(*sound_card_number) };
        if mixer_ptr.is_null() {
            return Err(Error::from(format!(
                "Unable to open mixer for sound card {}",
                sound_card_number
            )));
        }
        Ok(TinyalsaMixerPointer(mixer_ptr))
    }

    pub fn raw_ptr(&self) -> *mut tinyalsa_rs::mixer {
        if self.0.is_null() {
            warn!(
                "Getting pointer to non initialized Tinyalsa Mixer, make sure to call mixer_open"
            );
        }
        self.0
    }
}

/// FFI Pointers can never safely implement Send or Sync, so access should always
/// be wrapped in Arc<Mutex to protect it from some of the evils in the world.
// SAFETY: The underlying `tinyalsa` C library is assumed to be thread-safe in that
// a mixer handle can be used on any thread, provided that access to the handle is
// serialized. The `Mutex` that always wraps `TinyalsaMixerPointer` provides this
// serialization. This allows the pointer wrapper to be created on one thread,
// used on others, and eventually dropped (and the mixer closed) on another thread.
unsafe impl Send for TinyalsaMixerPointer {}
