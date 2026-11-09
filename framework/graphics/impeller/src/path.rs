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

use impeller_rs_bindgen::ImpellerPath;
use impeller_rs_bindgen::ImpellerPathGetBounds;
use impeller_rs_bindgen::ImpellerPathRelease;
use impeller_rs_bindgen::ImpellerPathRetain;
use impeller_rs_bindgen::ImpellerRect;

/// Represents a two-dimensional path that is immutable and graphics context
/// agnostic.
///
/// Paths in Impeller consist of linear, cubic Bézier curve, and quadratic
/// Bézier curve segments. All other shapes are approximations using these
/// building blocks.
///
/// Paths are created using path builder that allow for the configuration of the
/// path segments, how they are filled, and/or stroked.
pub struct Path {
    path: ImpellerPath,
}

impl Path {
    /// Creates a new `Path` from the given raw `ImpellerPath` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `path` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(path: ImpellerPath) -> Self {
        // SAFETY: The caller guarantees that the provided `path` is a valid pointer
        // obtained from Impeller. This function calls `ImpellerPathRetain` to
        // increment the reference count of the provided pointer, ensuring that
        // the object is not deallocated while it is being used by this `Path`
        // instance.
        unsafe {
            ImpellerPathRetain(path);
        }
        Path { path }
    }

    /// Get the bounds of the path.
    ///
    /// The bounds are conservative. That is, they may be larger than
    /// the actual shape of the path and could include the control
    /// points and isolated calls to move the cursor.
    pub fn get_bounds(&self) -> ImpellerRect {
        let mut bounds = ImpellerRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };
        // SAFETY: The `bounds` parameter was properly constructed above and is ready
        // to receive the results of the FFI call.
        unsafe {
            ImpellerPathGetBounds(self.path, &mut bounds);
        }
        bounds
    }

    /// Returns the raw `ImpellerPath` pointer from this `Path`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_path(&self) -> ImpellerPath {
        self.path
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        // SAFETY: The internal `path` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerPathRelease(self.path);
        }
    }
}

/// SAFETY: Paths are immutable and thread-safe.
unsafe impl Send for Path {}
