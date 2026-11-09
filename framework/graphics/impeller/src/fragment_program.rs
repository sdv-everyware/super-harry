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

use impeller_rs_bindgen::ImpellerFragmentProgram;
use impeller_rs_bindgen::ImpellerFragmentProgramNew;
use impeller_rs_bindgen::ImpellerFragmentProgramRelease;
use impeller_rs_bindgen::ImpellerFragmentProgramRetain;
use impeller_rs_bindgen::ImpellerMapping;

/// A fragment program (also known as a fragment shader) is a program that
/// runs on the GPU for each pixel of a draw call.
///
/// See https://docs.flutter.dev/ui/design/graphics/fragment-shaders for more details.
pub struct FragmentProgram {
    fragment_program: ImpellerFragmentProgram,
}

impl FragmentProgram {
    /// Create a new fragment program using data obtained by compiling a
    /// GLSL shader with `impellerc`.
    ///
    /// WARNING: The data provided must be compiled by `impellerc`. Providing raw
    /// GLSL strings will lead to a `nullptr` return. Impeller does not
    /// compile shaders at runtime.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the `data` parameter contains a pointer to valid
    /// compiled shader data, the correct size for that data, and optionally a pointer
    /// to a valid callback function that will properly release the data when called.
    /// If `data_release_user_data` is not null, it must point to a valid user data
    /// block that can be properly interpreted by the provided callback function.
    pub unsafe fn new(
        data: &ImpellerMapping,
        data_release_user_data: *mut std::ffi::c_void,
    ) -> Option<Self> {
        // SAFETY: The caller ensures that the contents of the data parameter are valid and that
        // the data_release_user_data is either null or a pointer to a valid data block that
        // can be properly used by the release callback function provided in `data`.
        unsafe {
            let fragment_program =
                ImpellerFragmentProgramNew(data as *const ImpellerMapping, data_release_user_data);
            if fragment_program.is_null() {
                None
            } else {
                Some(Self { fragment_program })
            }
        }
    }

    /// Creates a `FragmentProgram` from a raw `ImpellerFragmentProgram` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `fragment_program` is a valid
    /// pointer properly obtained from Impeller.
    pub unsafe fn from_impeller(fragment_program: ImpellerFragmentProgram) -> Self {
        // SAFETY: The caller has ensured that the provided `display_list` is a
        // valid pointer properly obtained from Impeller. This function calls
        // `ImpellerFragmentProgramRetain` to increment the reference count of
        // the provided pointer, which is safe.
        unsafe {
            ImpellerFragmentProgramRetain(fragment_program);
            Self { fragment_program }
        }
    }

    /// Returns the raw `ImpellerFragmentProgram` pointer for this `FragmentProgram`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_fragment_program(&self) -> ImpellerFragmentProgram {
        self.fragment_program
    }
}

impl Drop for FragmentProgram {
    fn drop(&mut self) {
        // SAFETY: The internal `fragment_program` reference is maintained properly by this
        // implementation, and it is safe to release.
        unsafe {
            ImpellerFragmentProgramRelease(self.fragment_program);
        }
    }
}
