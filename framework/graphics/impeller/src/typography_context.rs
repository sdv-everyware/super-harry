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

use impeller_rs_bindgen::ImpellerMapping;
use impeller_rs_bindgen::ImpellerTypographyContext;
use impeller_rs_bindgen::ImpellerTypographyContextNew;
use impeller_rs_bindgen::ImpellerTypographyContextRegisterFont;
// TODO: Re-enable when the issue below is fixed.
// use impeller_rs_bindgen::ImpellerTypographyContextRelease;
use impeller_rs_bindgen::ImpellerTypographyContextRetain;
use std::ffi::CString;

/// Typography contexts allow for the layout and rendering of text.
///
/// These are typically expensive to create and applications will only ever need
/// to create a single one of these during their lifetimes.
///
/// Typograhy contexts are must be collected on the same thread in which they
/// were created; however, they may be used across threads if externally
/// synchronized (e.g.: via a Mutex).
pub struct TypographyContext {
    typography_context: ImpellerTypographyContext,
}

impl Default for TypographyContext {
    fn default() -> Self {
        Self::new()
    }
}

impl TypographyContext {
    /// Creates a new TypographyContext.
    pub fn new() -> Self {
        // SAFETY: Simple FFI call with no parameters.
        unsafe {
            let typography_context = ImpellerTypographyContextNew();
            TypographyContext { typography_context }
        }
    }

    /// Creates a `TypographyContext` from a raw `ImpellerTypographyContext` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `typography_context` is a valid
    /// pointer properly obtained from Impeller.
    pub unsafe fn from_impeller(typography_context: ImpellerTypographyContext) -> Self {
        // SAFETY: The caller guarantees that the provided `typography_context` is a valid
        // pointer obtained from Impeller, and the call to `ImpellerTypographyContextRetain`
        // will properly increment the reference count of the object, ensuring that it
        // will not be deallocated while this `TypographyContext` exists.
        unsafe {
            ImpellerTypographyContextRetain(typography_context);
        }
        TypographyContext { typography_context }
    }

    /// Registers a custom font with this `TypographyContext`.
    ///
    /// The following font formats are supported:
    /// - OpenType font collections (.ttc extension)
    /// - TrueType fonts: (.ttf extension)
    /// - OpenType fonts: (.otf extension)
    ///
    /// WARNING: Web Open Font Formats (.woff and .woff2 extensions) are **not**
    ///          supported.
    ///
    /// The font data is specified as an `ImpellerMapping`. It is possible for
    /// the release callback of the mapping to not be called even past the
    /// destruction of the typography context. Care must be taken to not
    /// collect the mapping till the release callback is invoked by Impeller.
    ///
    /// The family alias name is Optional. If it is specified as `None`, the
    /// font family specified in paragraph styles must match the family that is
    /// specified in the font data.
    ///
    /// If the family name alias is not `None`, that family name must be used
    /// in the paragraph style to reference glyphs from this font instead of
    /// the one encoded in the font itself.
    ///
    /// Multiple fonts (with glyphs for different styles) can be specified with
    /// the same family.
    ///
    /// # Safety
    ///
    /// The provided `contents` must contain valid font data, the correct size of that
    /// data, and optionally a pointer to a valid callback function that will properly
    /// release the data when called. If `contents_on_release_user_data` is not null,
    /// it must point to a valid user data block that can be properly interpreted by
    /// the provided callback function, and that data must persist until the release
    /// callback is invoked.
    pub unsafe fn register_font(
        &mut self,
        contents: &ImpellerMapping,
        contents_on_release_user_data: *mut std::ffi::c_void,
        family_name_alias: Option<&str>,
    ) -> bool {
        // Map the family name alias Option<&str> to an Option<CString>, so that we can
        // map it again to the appropriate pointer value below, and be sure that the data lives
        // through the C function call.
        let name = family_name_alias.map(|name| CString::new(name).unwrap());

        // SAFETY: The caller guarantees that the provided `contents` contains
        // valid font data and the correct size of that data. If contents also contains a
        // valid callback function and user data, those will be used to release the data
        // when appropriate.
        unsafe {
            ImpellerTypographyContextRegisterFont(
                self.typography_context,
                contents as *const ImpellerMapping,
                contents_on_release_user_data,
                name.map_or(std::ptr::null(), |name| name.as_ptr() as *const std::ffi::c_char),
            )
        }
    }

    /// Returns the raw `ImpellerTypographyContext` pointer from this `TypographyContext`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_typography_context(&self) -> ImpellerTypographyContext {
        self.typography_context
    }
}

impl Drop for TypographyContext {
    // SAFETY: The internal `typography_context` reference is maintained properly by this
    // implementation and is safe to release.
    fn drop(&mut self) {
        // This is currently crashing on release (even when not multi-threading):
        // https://github.com/flutter/flutter/issues/157208
        // unsafe {
        //     ImpellerTypographyContextRelease(self.typography_context);
        // }
    }
}

/// SAFETY: Despite Impeller's header file docs, we've been told that it is safe
/// to send the TypographyContext between threads (as long as usage is Mutex-protected).
unsafe impl Send for TypographyContext {}
