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

use impeller_rs_bindgen::ImpellerParagraphBuilder;
use impeller_rs_bindgen::ImpellerParagraphBuilderAddText;
use impeller_rs_bindgen::ImpellerParagraphBuilderBuildParagraphNew;
use impeller_rs_bindgen::ImpellerParagraphBuilderNew;
use impeller_rs_bindgen::ImpellerParagraphBuilderPopStyle;
use impeller_rs_bindgen::ImpellerParagraphBuilderPushStyle;
use impeller_rs_bindgen::ImpellerParagraphBuilderRelease;
use impeller_rs_bindgen::ImpellerParagraphBuilderRetain;
use impeller_rs_bindgen::ImpellerParagraphRelease;

use crate::Paragraph;
use crate::ParagraphStyle;
use crate::TypographyContext;

/// Paragraph builders allow for the creation of fully laid out paragraphs
/// (which themselves are immutable).
///
/// To build a paragraph, users push/pop paragraph styles onto a stack then add
/// UTF-8 encoded text. The properties on the top of paragraph style stack when
/// the text is added are used to layout and shape that subset of the paragraph.
pub struct ParagraphBuilder {
    paragraph_builder: ImpellerParagraphBuilder,
}

impl ParagraphBuilder {
    /// Creates a new `ParagraphBuilder` using the given `TypographyContext`.
    pub fn new(context: &TypographyContext) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let paragraph_builder =
                ImpellerParagraphBuilderNew(context.as_impeller_typography_context());
            ParagraphBuilder { paragraph_builder }
        }
    }

    /// Creates a new `ParagraphBuilder` from the given raw `ImpellerParagraphBuilder` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `paragraph_builder` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(paragraph_builder: ImpellerParagraphBuilder) -> Self {
        // SAFETY: The caller has ensured that the provided `paragraph_builder` is a valid
        // pointer obtained from Impeller. This function calls `ImpellerParagraphBuilderRetain`
        // to increment the reference count of the underlying Impeller object, which is safe
        // given the input pointer is valid.
        unsafe {
            ImpellerParagraphBuilderRetain(paragraph_builder);
        }
        ParagraphBuilder { paragraph_builder }
    }

    /// Lays out and builds a new paragraph using the specified width.
    ///
    /// The resulting paragraph is immutable. The paragraph builder must be
    /// discarded and a new one created to build more paragraphs.
    ///
    /// Returns the new Paragraph on success, or None on failure.
    pub fn build_paragraph(&self, width: f32) -> Option<Paragraph> {
        // SAFETY: This makes an FFI call to Impeller with safe input parameters, which returns
        // a new Impeller object pointer. It then immediately wraps the returned pointer into
        // another Rust struct and manages the reference counts of the underlying Impeller object
        // so that only the reference held by the new Rust struct remains.
        unsafe {
            // Create the new paragraph with the given width.
            let paragraph =
                ImpellerParagraphBuilderBuildParagraphNew(self.paragraph_builder, width);

            // Check if a paragraph was returned.
            if paragraph.is_null() {
                None
            } else {
                // Create the new Rust-side Paragraph (this will add a reference to the
                // ImpellerParagraph).
                let p = Paragraph::from_impeller(paragraph);

                // Release the local reference before returning the new paragraph.
                ImpellerParagraphRelease(paragraph);
                Some(p)
            }
        }
    }

    /// Pushes a new paragraph style onto the paragraph style stack
    /// managed by the paragraph builder.
    ///
    /// Not all paragraph styles can be combined. For instance, it does
    /// not make sense to mix text alignment for different text runs
    /// within a paragraph. In such cases, the preference of the first
    /// paragraph style on the style stack will take hold.
    ///
    /// If text is pushed onto the paragraph builder without a style
    /// previously pushed onto the stack, a default paragraph text style
    /// will be used. This may not always be desirable because some
    /// style element cannot be overridden. It is recommended that a
    /// default paragraph style always be pushed onto the stack before
    /// the addition of any text.
    pub fn push_style(&mut self, style: &ParagraphStyle) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerParagraphBuilderPushStyle(
                self.paragraph_builder,
                style.as_impeller_paragraph_style(),
            );
        }
    }

    /// Pops the most recent `ParagraphStyle` that was previously pushed onto
    /// the paragraph style stack.
    pub fn pop_style(&mut self) {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe {
            ImpellerParagraphBuilderPopStyle(self.paragraph_builder);
        }
    }

    /// Adds UTF-8 encoded text to the current paragraph.
    ///
    /// The text will be styled according to the paragraph style already on
    /// top of the paragraph style stack.
    pub fn add_text(&mut self, text: &str) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let data = text.as_ptr();
            let length = text.len() as u32;
            ImpellerParagraphBuilderAddText(self.paragraph_builder, data, length);
        }
    }

    /// Returns the raw `ImpellerParagraphBuilder` pointer from this paragraph builder.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_paragraph_builder(&self) -> ImpellerParagraphBuilder {
        self.paragraph_builder
    }
}

impl Drop for ParagraphBuilder {
    fn drop(&mut self) {
        // SAFETY: The internal `paragraph_builder` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerParagraphBuilderRelease(self.paragraph_builder);
        }
    }
}

/// SAFETY: Concurrent mutable access is prohibited by the API.
unsafe impl Send for ParagraphBuilder {}
