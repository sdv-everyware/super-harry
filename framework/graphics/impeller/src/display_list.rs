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

use impeller_rs_bindgen::ImpellerDisplayList;
use impeller_rs_bindgen::ImpellerDisplayListRelease;
use impeller_rs_bindgen::ImpellerDisplayListRetain;

/// Display lists represent encoded rendering intent. These objects are
/// immutable, reusable, thread-safe, and context-agnostic.
///
/// While it is perfectly fine to create new display lists per frame, there may
/// be opportunities for optimization when display lists are reused multiple
/// times.
pub struct DisplayList {
    display_list: ImpellerDisplayList,
}

impl DisplayList {
    /// Creates a `DisplayList` from a raw `ImpellerDisplayList` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `display_list` is a
    /// valid pointer properly obtained from Impeller.
    pub unsafe fn from_impeller(display_list: ImpellerDisplayList) -> Self {
        // SAFETY: The caller has ensured that the provided `display_list` is a
        // valid pointer properly obtained from Impeller. This function calls
        // `ImpellerDisplayListRetain` to increment the reference count of the
        // provided pointer, which is safe.
        unsafe {
            ImpellerDisplayListRetain(display_list);
        }
        DisplayList { display_list }
    }

    /// Returns the raw `ImpellerDisplayList` pointer from this `DisplayList`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_display_list(&self) -> ImpellerDisplayList {
        self.display_list
    }
}

impl Drop for DisplayList {
    fn drop(&mut self) {
        // SAFETY: The internal `display_list` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerDisplayListRelease(self.display_list);
        }
    }
}

/// SAFETY: DisplayLists are immutable and thread-safe.
unsafe impl Send for DisplayList {}
