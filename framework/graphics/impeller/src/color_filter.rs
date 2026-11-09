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

use impeller_rs_bindgen::ImpellerBlendMode;
use impeller_rs_bindgen::ImpellerColor;
use impeller_rs_bindgen::ImpellerColorFilter;
use impeller_rs_bindgen::ImpellerColorFilterCreateBlendNew;
use impeller_rs_bindgen::ImpellerColorFilterCreateColorMatrixNew;
use impeller_rs_bindgen::ImpellerColorFilterRelease;
use impeller_rs_bindgen::ImpellerColorFilterRetain;
use impeller_rs_bindgen::ImpellerColorMatrix;

/// Color filters are functions that take two colors and mix them to produce a
/// single color. This color is then merged with the destination during
/// blending.
pub struct ColorFilter {
    color_filter: ImpellerColorFilter,
}

impl ColorFilter {
    /// Create a color filter that performs blending of pixel values independently.
    pub fn create_blend(color: &ImpellerColor, blend_mode: ImpellerBlendMode) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let color_filter =
                ImpellerColorFilterCreateBlendNew(color as *const ImpellerColor, blend_mode);
            ColorFilter { color_filter }
        }
    }

    /// Create a color filter that transforms pixel color values independently.
    pub fn create_color_matrix(color_matrix: &ImpellerColorMatrix) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let color_filter =
                ImpellerColorFilterCreateColorMatrixNew(color_matrix as *const ImpellerColorMatrix);
            ColorFilter { color_filter }
        }
    }

    /// Create a `ColorFilter` instance from a raw `ImpellerColorFilter` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `ImpellerColorFilter` pointer is a valid
    /// ImpellerColorFilter pointer that was properly obtained from Impeller.
    pub unsafe fn from_impeller(color_filter: ImpellerColorFilter) -> Self {
        // SAFETY: The caller has guaranteed that the `color_filter` pointer is a valid
        // Impeller pointer, and this call to `ImpellerColorFilterRetain` will properly
        // increment the reference count.
        unsafe {
            ImpellerColorFilterRetain(color_filter);
        }
        ColorFilter { color_filter }
    }

    /// Returns the raw `ImpellerColorFilter` pointer from this `ColorFilter`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_color_filter(&self) -> ImpellerColorFilter {
        self.color_filter
    }
}

impl Drop for ColorFilter {
    fn drop(&mut self) {
        // SAFETY: The internal `color_filter` reference is maintained properly by this
        // implementation, and it is safe to release.
        unsafe {
            ImpellerColorFilterRelease(self.color_filter);
        }
    }
}

/// SAFETY: Concurrent mutable access is prohibited by the API.
unsafe impl Send for ColorFilter {}
