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

use std::ffi::CString;

use impeller_rs_bindgen::ImpellerFontStyle;
use impeller_rs_bindgen::ImpellerFontWeight;
use impeller_rs_bindgen::ImpellerParagraphStyle;
use impeller_rs_bindgen::ImpellerParagraphStyleNew;
use impeller_rs_bindgen::ImpellerParagraphStyleRelease;
use impeller_rs_bindgen::ImpellerParagraphStyleRetain;
use impeller_rs_bindgen::ImpellerParagraphStyleSetBackground;
use impeller_rs_bindgen::ImpellerParagraphStyleSetEllipsis;
use impeller_rs_bindgen::ImpellerParagraphStyleSetFontFamily;
use impeller_rs_bindgen::ImpellerParagraphStyleSetFontSize;
use impeller_rs_bindgen::ImpellerParagraphStyleSetFontStyle;
use impeller_rs_bindgen::ImpellerParagraphStyleSetFontWeight;
use impeller_rs_bindgen::ImpellerParagraphStyleSetForeground;
use impeller_rs_bindgen::ImpellerParagraphStyleSetHeight;
use impeller_rs_bindgen::ImpellerParagraphStyleSetLocale;
use impeller_rs_bindgen::ImpellerParagraphStyleSetMaxLines;
use impeller_rs_bindgen::ImpellerParagraphStyleSetTextAlignment;
use impeller_rs_bindgen::ImpellerParagraphStyleSetTextDecoration;
use impeller_rs_bindgen::ImpellerParagraphStyleSetTextDirection;
use impeller_rs_bindgen::ImpellerTextAlignment;
use impeller_rs_bindgen::ImpellerTextDirection;

use crate::Paint;
use crate::TextDecoration;

/// Specified when building a paragraph, paragraph styles are managed in a stack
/// with specify text properties to apply to text that is added to the paragraph
/// builder.
pub struct ParagraphStyle {
    paragraph_style: ImpellerParagraphStyle,
}

impl Default for ParagraphStyle {
    fn default() -> Self {
        Self::new()
    }
}

impl ParagraphStyle {
    /// Creates a new paragraph style.
    pub fn new() -> Self {
        // # Safety: Simple FFI call with no parameters.
        unsafe {
            let paragraph_style = ImpellerParagraphStyleNew();
            ParagraphStyle { paragraph_style }
        }
    }

    /// Creates a new paragraph style from an existing raw `ImpellerParagraphStyle` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `paragrah_style` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(paragraph_style: ImpellerParagraphStyle) -> Self {
        // # Safety: The caller has ensured that the provided `paragraph_style` is a valid pointer
        // obtained from Impeller. This function calls `ImpellerParagraphStyleRetain` to increment
        // the reference count of the provided pointer, which is safe.
        unsafe {
            ImpellerParagraphStyleRetain(paragraph_style);
        }
        ParagraphStyle { paragraph_style }
    }

    /// Sets the paint used to render the text glyph contents.
    pub fn set_foreground(&mut self, paint: &Paint) {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetForeground(self.paragraph_style, paint.as_impeller_paint());
        }
    }

    /// Sets the paint used to render the background of the text glyph contents.
    pub fn set_background(&mut self, paint: &Paint) {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetBackground(self.paragraph_style, paint.as_impeller_paint());
        }
    }

    /// Sets the weight of the font to select when rendering glyphs.
    pub fn set_font_weight(&mut self, weight: ImpellerFontWeight) {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetFontWeight(self.paragraph_style, weight);
        }
    }

    /// Sets whether glyphs should be rendered in bold or italic.
    pub fn set_font_style(&mut self, style: ImpellerFontStyle) {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetFontStyle(self.paragraph_style, style);
        }
    }

    /// Sets the font family to use when rendering glyphs.
    pub fn set_font_family(&mut self, family_name: &str) {
        // # Safety: Provided `family_name` is checked for C compatibility before passing
        // it to the FFI call.
        unsafe {
            let family_name_cstring = CString::new(family_name).unwrap();
            ImpellerParagraphStyleSetFontFamily(
                self.paragraph_style,
                family_name_cstring.as_ptr() as *const std::ffi::c_char,
            );
        }
    }

    /// Sets the size of the font to use when rendering glyphs.
    pub fn set_font_size(&mut self, size: f32) {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetFontSize(self.paragraph_style, size);
        }
    }

    /// Sets the height of the text as a multiple of text size.
    ///
    /// When height is 0.0, the line height will be determined by the
    /// font's metrics directly, which may differ from the font size.
    /// Otherwise the line height of the text will be a multiple of font
    /// size, and be exactly fontSize * height logical pixels tall.
    pub fn set_height(&mut self, height: f32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetHeight(self.paragraph_style, height);
        }
    }

    /// Sets the alignment of the text within the paragraph.
    pub fn set_text_alignment(&mut self, align: ImpellerTextAlignment) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetTextAlignment(self.paragraph_style, align);
        }
    }

    /// Sets the directionality of the text within the paragraph.
    pub fn set_text_direction(&mut self, direction: ImpellerTextDirection) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetTextDirection(self.paragraph_style, direction);
        }
    }

    /// Sets the text decoration for the paragraph.
    pub fn set_text_decoration(&mut self, decoration: &TextDecoration) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let ffi_decoration = decoration.as_impeller_text_decoration();
            ImpellerParagraphStyleSetTextDecoration(self.paragraph_style, &ffi_decoration);
        }
    }

    /// Sets the maximum number of lines of text to render within the current
    /// paragraph.
    pub fn set_max_lines(&mut self, max_lines: u32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphStyleSetMaxLines(self.paragraph_style, max_lines);
        }
    }

    /// Sets the locale of the paragraph.
    pub fn set_locale(&mut self, locale: &str) {
        // SAFETY: The provided `locale` string slice is checked for C
        // compatibility before passing it to Impeller.
        unsafe {
            let locale_cstring = CString::new(locale).unwrap();
            ImpellerParagraphStyleSetLocale(
                self.paragraph_style,
                locale_cstring.as_ptr() as *const std::ffi::c_char,
            );
        }
    }

    /// Sets the ellipsis string to use when text overflows.
    pub fn set_ellipsis(&mut self, ellipsis: &str) {
        // SAFETY: The provided `ellipsis` string slice is checked for C
        // compatibility before passing it to Impeller.
        unsafe {
            let ellipsis_cstring = CString::new(ellipsis).unwrap();
            ImpellerParagraphStyleSetEllipsis(
                self.paragraph_style,
                ellipsis_cstring.as_ptr() as *const std::ffi::c_char,
            );
        }
    }

    /// Returns the raw `ImpellerParagraphStyle` pointer from this `ParagraphStyle`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_paragraph_style(&self) -> ImpellerParagraphStyle {
        self.paragraph_style
    }
}

impl Drop for ParagraphStyle {
    fn drop(&mut self) {
        // SAFETY: The internal `paragraph_style` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerParagraphStyleRelease(self.paragraph_style);
        }
    }
}

// SAFETY: ParagraphStyle instances are thread-compatible.
unsafe impl Send for ParagraphStyle {}
