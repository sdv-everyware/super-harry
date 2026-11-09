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

use impeller_rs_bindgen::ImpellerGlyphInfo;
use impeller_rs_bindgen::ImpellerGlyphInfoGetGraphemeClusterBounds;
use impeller_rs_bindgen::ImpellerGlyphInfoGetGraphemeClusterCodeUnitRangeBegin;
use impeller_rs_bindgen::ImpellerGlyphInfoGetGraphemeClusterCodeUnitRangeEnd;
use impeller_rs_bindgen::ImpellerGlyphInfoGetTextDirection;
use impeller_rs_bindgen::ImpellerGlyphInfoIsEllipsis;
use impeller_rs_bindgen::ImpellerGlyphInfoRelease;
use impeller_rs_bindgen::ImpellerGlyphInfoRetain;
use impeller_rs_bindgen::ImpellerRect;
use impeller_rs_bindgen::ImpellerTextDirection;

/// Provides information about a glyph in a paragraph.
pub struct GlyphInfo {
    glyph_info: ImpellerGlyphInfo,
}

impl GlyphInfo {
    /// Creates a `GlyphInfo` from a raw `ImpellerGlyphInfo` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `glyph_info` is a valid
    /// pointer properly obtained from Impeller.
    pub unsafe fn from_impeller(glyph_info: ImpellerGlyphInfo) -> Self {
        // SAFETY: The caller has ensured that the provided `display_list` is a
        // valid pointer properly obtained from Impeller. This function calls
        // `ImpellerGlyphInfoRetain` to increment the reference count of the
        // provided pointer, which is safe.
        unsafe {
            ImpellerGlyphInfoRetain(glyph_info);
            Self { glyph_info }
        }
    }

    /// Fetches the start index in the buffer of UTF-16 code units used to
    /// represent the grapheme cluster for a glyph.
    pub fn get_grapheme_cluster_code_unit_range_begin(&self) -> usize {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerGlyphInfoGetGraphemeClusterCodeUnitRangeBegin(self.glyph_info) }
    }

    /// Fetches the end index in the buffer of UTF-16 code units used to
    /// represent the grapheme cluster for a glyph.
    pub fn get_grapheme_cluster_code_unit_range_end(&self) -> usize {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerGlyphInfoGetGraphemeClusterCodeUnitRangeEnd(self.glyph_info) }
    }

    /// Fetches the bounds of the grapheme cluster for the glyph in the
    /// coordinate space of the paragraph.
    pub fn get_grapheme_cluster_bounds(&self) -> ImpellerRect {
        let mut bounds = ImpellerRect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };

        // SAFETY: The `bounds` parameter is properly initialized above and ready
        // to receive the output of the FFI call.
        unsafe {
            ImpellerGlyphInfoGetGraphemeClusterBounds(self.glyph_info, &mut bounds);
        }
        bounds
    }

    /// Returns true if the glyph represents an ellipsis.
    pub fn is_ellipsis(&self) -> bool {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerGlyphInfoIsEllipsis(self.glyph_info) }
    }

    /// Returns the direction of the run that contains the glyph.
    pub fn get_text_direction(&self) -> ImpellerTextDirection {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerGlyphInfoGetTextDirection(self.glyph_info) }
    }
}

impl Drop for GlyphInfo {
    fn drop(&mut self) {
        // SAFETY: The internal `glyph_info` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerGlyphInfoRelease(self.glyph_info);
        }
    }
}
