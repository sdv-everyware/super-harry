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

use impeller_rs_bindgen::ImpellerBlurStyle;
use impeller_rs_bindgen::ImpellerMaskFilter;
use impeller_rs_bindgen::ImpellerMaskFilterCreateBlurNew;
use impeller_rs_bindgen::ImpellerMaskFilterRelease;
use impeller_rs_bindgen::ImpellerMaskFilterRetain;

/// Mask filters are functions that are applied over a shape after it has been
/// drawn but before it has been blended into the final image.
pub struct MaskFilter {
    mask_filter: ImpellerMaskFilter,
}

impl MaskFilter {
    /// Create a mask filter that blurs contents in the masked shape.
    ///
    /// Parameters:
    ///   style:  The blur style.
    ///   sigma:  The sigma (spread).
    pub fn create_blur(style: ImpellerBlurStyle, sigma: f32) -> Self {
        // SAFETY: Simple FFI call with safe parameters.
        unsafe {
            let mask_filter = ImpellerMaskFilterCreateBlurNew(style, sigma);
            MaskFilter { mask_filter }
        }
    }

    /// Creates a mask filter from the given raw `ImpellerMaskFilter` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `mask_filter` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(mask_filter: ImpellerMaskFilter) -> Self {
        // SAFETY: The caller guarantees that the provided `mask_filter` is a valid pointer
        // obtained from Impeller. The `ImpellerMaskFilterRetain` call will increment the
        // reference count of the object, ensuring that it will not be deallocated while
        // it is being used by this `MaskFilter` instance.
        unsafe {
            ImpellerMaskFilterRetain(mask_filter);
        }
        MaskFilter { mask_filter }
    }

    /// Returns the raw `ImpellerMaskFilter` pointer from this `MaskFilter`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_mask_filter(&self) -> ImpellerMaskFilter {
        self.mask_filter
    }
}

impl Drop for MaskFilter {
    fn drop(&mut self) {
        // SAFETY: The internal `mask_filter` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerMaskFilterRelease(self.mask_filter);
        }
    }
}

/// SAFETY: Mask filters are thread-compatible.
unsafe impl Send for MaskFilter {}
