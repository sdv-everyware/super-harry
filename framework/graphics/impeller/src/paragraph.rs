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

use impeller_rs_bindgen::ImpellerParagraph;
use impeller_rs_bindgen::ImpellerParagraphCreateGlyphInfoAtCodeUnitIndexNew;
use impeller_rs_bindgen::ImpellerParagraphCreateGlyphInfoAtParagraphCoordinatesNew;
use impeller_rs_bindgen::ImpellerParagraphGetAlphabeticBaseline;
use impeller_rs_bindgen::ImpellerParagraphGetHeight;
use impeller_rs_bindgen::ImpellerParagraphGetIdeographicBaseline;
use impeller_rs_bindgen::ImpellerParagraphGetLineCount;
use impeller_rs_bindgen::ImpellerParagraphGetLineMetrics;
use impeller_rs_bindgen::ImpellerParagraphGetLongestLineWidth;
use impeller_rs_bindgen::ImpellerParagraphGetMaxIntrinsicWidth;
use impeller_rs_bindgen::ImpellerParagraphGetMaxWidth;
use impeller_rs_bindgen::ImpellerParagraphGetMinIntrinsicWidth;
use impeller_rs_bindgen::ImpellerParagraphGetWordBoundary;
use impeller_rs_bindgen::ImpellerParagraphRelease;
use impeller_rs_bindgen::ImpellerParagraphRetain;
use impeller_rs_bindgen::ImpellerRange;

use crate::GlyphInfo;
use crate::LineMetrics;

/// An immutable, fully laid out paragraph.
pub struct Paragraph {
    paragraph: ImpellerParagraph,
}

impl Paragraph {
    /// Creates a paragraph from the given raw `ImpellerParagraph` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `paragraph` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(paragraph: ImpellerParagraph) -> Self {
        // SAFETY: The provided `paragraph` pointer is assumed to be a valid pointer
        // obtained from Impeller. The `ImpellerParagraphRetain` call will increment the
        // reference count of the object, ensuring that it will not be deallocated while
        // this `Paragraph` instance exists.
        unsafe {
            ImpellerParagraphRetain(paragraph);
        }
        Paragraph { paragraph }
    }

    /// Returns the width provided to the `ParagraphBuilder` when this
    /// paragraph was built.
    ///
    /// This is the maximum width any line in the laid out paragraph can
    /// occupy. But, it is not necessarily the actual width of the paragraph
    /// after layout.
    pub fn get_max_width(&self) -> f32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetMaxWidth(self.paragraph) }
    }

    /// Returns the height of the laid out paragraph.
    ///
    /// This is **not** a tight bounding box and some glyphs may not reach the
    /// minimum location they are allowed to reach.
    pub fn get_height(&self) -> f32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetHeight(self.paragraph) }
    }

    /// Returns the length of the longest line in the paragraph.
    ///
    /// This is the horizontal distance between the left edge of the leftmost
    /// glyph and the right edge of the rightmost glyph, in the longest line
    /// in the paragraph.
    pub fn get_longest_line_width(&self) -> f32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetLongestLineWidth(self.paragraph) }
    }

    /// The actual width of the longest line in the paragraph after layout.
    ///
    /// This is expected to be less than or equal to
    /// `ImpellerParagraphGetMaxWidth`.
    pub fn get_min_intrinsic_width(&self) -> f32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetMinIntrinsicWidth(self.paragraph) }
    }

    /// Returns the width of the paragraph without line breaking.
    pub fn get_max_intrinsic_width(&self) -> f32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetMaxIntrinsicWidth(self.paragraph) }
    }

    /// Returns the distance from the top of th paragraph to the ideographic
    /// baseline of the first line when using ideographic fonts (Japanese,
    /// Korean, etc...).
    pub fn get_ideographic_baseline(&self) -> f32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetIdeographicBaseline(self.paragraph) }
    }

    /// Returns the distance from the top of the paragraph to the alphabetic
    /// baseline of the first line when using alphabetic fonts (A-Z, a-z,
    /// Greek, etc...).
    pub fn get_alphabetic_baseline(&self) -> f32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetAlphabeticBaseline(self.paragraph) }
    }

    /// Returns the number of lines visible in the paragraph after line
    /// breaking.
    pub fn get_line_count(&self) -> u32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerParagraphGetLineCount(self.paragraph) }
    }

    /// Get the range into the UTF-16 code unit buffer that represents
    /// the word at the specified caret location in the same buffer.
    ///
    /// Word boundaries are defined more precisely in
    /// http://www.unicode.org/reports/tr29/#Word_Boundaries
    pub fn get_word_boundary(&self, code_unit_index: usize) -> ImpellerRange {
        let mut range = ImpellerRange { start: 0, end: 0 };
        // SAFETY: The `range` parameter was properly constructed above and is
        // ready to receive the output of the FFI call. The other parameters are
        // safe.
        unsafe {
            ImpellerParagraphGetWordBoundary(self.paragraph, code_unit_index, &mut range);
        }
        range
    }

    /// Get the line metrics of this laid out paragraph. Calculating the
    /// line metrics is expensive. The first time line metrics are
    /// requested, they will be cached along with the paragraph (which
    /// is immutable).
    pub fn get_line_metrics(&self) -> Option<LineMetrics> {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        let line_metrics = unsafe { ImpellerParagraphGetLineMetrics(self.paragraph) };
        if line_metrics.is_null() {
            None
        } else {
            // SAFETY: The line_metrics is guaranteed to be valid if it's not null.
            Some(unsafe { LineMetrics::from_impeller(line_metrics) })
        }
    }

    /// Create a new instance of glyph info that can be queried for
    /// information about the glyph at the given UTF-16 code unit index.
    pub fn create_glyph_info_at_code_unit_index(
        &self,
        code_unit_index: usize,
    ) -> Option<GlyphInfo> {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        let glyph_info = unsafe {
            ImpellerParagraphCreateGlyphInfoAtCodeUnitIndexNew(self.paragraph, code_unit_index)
        };
        if glyph_info.is_null() {
            None
        } else {
            // SAFETY: The glyph_info result is guaranteed to be valid if not null.
            Some(unsafe { GlyphInfo::from_impeller(glyph_info) })
        }
    }

    /// Create a new instance of glyph info that can be queried for
    /// information about the glyph closest to the specified coordinates
    /// relative to the origin of the paragraph.
    pub fn create_glyph_info_at_paragraph_coordinates(&self, x: f64, y: f64) -> Option<GlyphInfo> {
        // SAFETY: Simple FFI call with safe input parameters.
        let glyph_info = unsafe {
            ImpellerParagraphCreateGlyphInfoAtParagraphCoordinatesNew(self.paragraph, x, y)
        };
        if glyph_info.is_null() {
            None
        } else {
            // SAFETY: The glyph_info result is guaranteed to be valid if not null.
            Some(unsafe { GlyphInfo::from_impeller(glyph_info) })
        }
    }

    /// Returns the raw `ImpellerParagraph` pointer from this `Paragraph`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_paragraph(&self) -> ImpellerParagraph {
        self.paragraph
    }
}

impl Drop for Paragraph {
    fn drop(&mut self) {
        // SAFETY: The internal `paragraph` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerParagraphRelease(self.paragraph);
        }
    }
}

/// SAFETY: Paragraphs are immutable and thread-safe.
unsafe impl Send for Paragraph {}
