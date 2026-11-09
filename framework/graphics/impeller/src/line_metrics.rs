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

use impeller_rs_bindgen::ImpellerLineMetrics;
use impeller_rs_bindgen::ImpellerLineMetricsGetAscent;
use impeller_rs_bindgen::ImpellerLineMetricsGetBaseline;
use impeller_rs_bindgen::ImpellerLineMetricsGetCodeUnitEndIndex;
use impeller_rs_bindgen::ImpellerLineMetricsGetCodeUnitEndIndexExcludingWhitespace;
use impeller_rs_bindgen::ImpellerLineMetricsGetCodeUnitEndIndexIncludingNewline;
use impeller_rs_bindgen::ImpellerLineMetricsGetCodeUnitStartIndex;
use impeller_rs_bindgen::ImpellerLineMetricsGetDescent;
use impeller_rs_bindgen::ImpellerLineMetricsGetHeight;
use impeller_rs_bindgen::ImpellerLineMetricsGetLeft;
use impeller_rs_bindgen::ImpellerLineMetricsGetUnscaledAscent;
use impeller_rs_bindgen::ImpellerLineMetricsGetWidth;
use impeller_rs_bindgen::ImpellerLineMetricsIsHardbreak;
use impeller_rs_bindgen::ImpellerLineMetricsRelease;
use impeller_rs_bindgen::ImpellerLineMetricsRetain;

/// Provides information about a line of text in a paragraph.
pub struct LineMetrics {
    line_metrics: ImpellerLineMetrics,
}

impl LineMetrics {
    /// Creates a `LineMetrics` from a raw `ImpellerLineMetrics` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `line_metrics` is a valid
    /// pointer properly obtained from Impeller.
    pub unsafe fn from_impeller(line_metrics: ImpellerLineMetrics) -> Self {
        // SAFETY: The caller ensures that the provided `line_metrics` is a
        // valid pointer properly obtained from Impeller.  The
        // ImpellerLineMetricsRetain method is called with that pointer to
        // increment the internal reference count to ensure that it remains
        // valid throughout the lifetime of this instance.
        unsafe {
            ImpellerLineMetricsRetain(line_metrics);
            Self { line_metrics }
        }
    }

    /// Fetches the rise from the baseline as calculated from the font and style
    /// for the line at the given zero-based `line` index, ignoring the height
    /// from the text style.
    pub fn get_unscaled_ascent(&self, line: usize) -> f64 {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetUnscaledAscent(self.line_metrics, line) }
    }

    /// Fetches the rise from the baseline as calculated from the font and style
    /// for the line at the given zero-based `line` index.
    pub fn get_ascent(&self, line: usize) -> f64 {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetAscent(self.line_metrics, line) }
    }

    /// Fetches the drop from the baseline as calculated from the font and style
    /// for the line at the given zero-based `line` index.
    pub fn get_descent(&self, line: usize) -> f64 {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetDescent(self.line_metrics, line) }
    }

    /// Fetches the y coordinate of the baseline for the line at the given
    /// zero-based `line` index, relative to the top of the paragraph.
    pub fn get_baseline(&self, line: usize) -> f64 {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetBaseline(self.line_metrics, line) }
    }

    /// Determines if the line at the given zero-based `line` index ends with an
    /// explicit line break (e.g. '\n') or is the end of the paragraph.
    pub fn is_hardbreak(&self, line: usize) -> bool {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsIsHardbreak(self.line_metrics, line) }
    }

    /// Fetches the width of the line at the given zero-based `line` index,
    /// from the left edge of the leftmost glyph to the right edge of the
    /// rightmost glyph.
    pub fn get_width(&self, line: usize) -> f64 {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetWidth(self.line_metrics, line) }
    }

    /// Fetches the total height of the line at the given zero-based `line`
    /// index, from its top edge to its bottom edge.
    pub fn get_height(&self, line: usize) -> f64 {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetHeight(self.line_metrics, line) }
    }

    /// Fetches the x coordinate of the left edge of the line at the given
    /// zero-based `line` index.
    pub fn get_left(&self, line: usize) -> f64 {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetLeft(self.line_metrics, line) }
    }

    /// Fetches the start index in the buffer of UTF-16 code units for the line
    /// at the given zero-based `line` index.
    pub fn get_code_unit_start_index(&self, line: usize) -> usize {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetCodeUnitStartIndex(self.line_metrics, line) }
    }

    /// Fetches the end index in the buffer of UTF-16 code units for the line at
    /// the given zero-based `line` index.
    pub fn get_code_unit_end_index(&self, line: usize) -> usize {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetCodeUnitEndIndex(self.line_metrics, line) }
    }

    /// Fetches the end index (excluding whitespace) in the buffer of UTF-16
    /// code units for the line at the given zero-based `line` index.
    pub fn get_code_unit_end_index_excluding_whitespace(&self, line: usize) -> usize {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerLineMetricsGetCodeUnitEndIndexExcludingWhitespace(self.line_metrics, line)
        }
    }

    /// Fetches the end index (including newlines) in the buffer of UTF-16 code
    /// units for the line at the given zero-based `line` index.
    pub fn get_code_unit_end_index_including_newline(&self, line: usize) -> usize {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe { ImpellerLineMetricsGetCodeUnitEndIndexIncludingNewline(self.line_metrics, line) }
    }
}

impl Drop for LineMetrics {
    fn drop(&mut self) {
        // SAFETY: The `self.line_metrics` pointer is guaranteed to be valid
        // for the lifetime of this `LineMetrics` instance.  This call is
        // necessary to release the underlying Impeller object and decrement
        // its internal reference count.
        unsafe {
            ImpellerLineMetricsRelease(self.line_metrics);
        }
    }
}
