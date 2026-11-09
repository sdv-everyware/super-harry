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
use impeller_rs_bindgen::ImpellerDrawStyle;
use impeller_rs_bindgen::ImpellerPaint;
use impeller_rs_bindgen::ImpellerPaintNew;
use impeller_rs_bindgen::ImpellerPaintRelease;
use impeller_rs_bindgen::ImpellerPaintRetain;
use impeller_rs_bindgen::ImpellerPaintSetBlendMode;
use impeller_rs_bindgen::ImpellerPaintSetColor;
use impeller_rs_bindgen::ImpellerPaintSetColorFilter;
use impeller_rs_bindgen::ImpellerPaintSetColorSource;
use impeller_rs_bindgen::ImpellerPaintSetDrawStyle;
use impeller_rs_bindgen::ImpellerPaintSetImageFilter;
use impeller_rs_bindgen::ImpellerPaintSetMaskFilter;
use impeller_rs_bindgen::ImpellerPaintSetStrokeCap;
use impeller_rs_bindgen::ImpellerPaintSetStrokeJoin;
use impeller_rs_bindgen::ImpellerPaintSetStrokeMiter;
use impeller_rs_bindgen::ImpellerPaintSetStrokeWidth;
use impeller_rs_bindgen::ImpellerStrokeCap;
use impeller_rs_bindgen::ImpellerStrokeJoin;

use crate::ColorFilter;
use crate::ColorSource;
use crate::ImageFilter;
use crate::MaskFilter;

/// Paints control the behavior of draw calls encoded in a display list.
///
/// Like display lists, paints are context-agnostic.
pub struct Paint {
    paint: ImpellerPaint,
}

impl Default for Paint {
    fn default() -> Self {
        Self::new()
    }
}

impl Paint {
    /// Creates a new paint with default values.
    pub fn new() -> Self {
        // SAFETY: Simple FFI call with no input parameters.
        unsafe {
            let paint = ImpellerPaintNew();
            Paint { paint }
        }
    }

    /// Creates a new paint from the given raw `ImpellerPaint` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `paint` is a valid
    /// pointer properly obtained from Impeller.
    pub unsafe fn from_impeller(paint: ImpellerPaint) -> Self {
        // SAFETY: The caller guarantees that the provided `paint` is a valid
        // pointer obtained from Impeller. The `ImpellerPaintRetain` call
        // increments the reference count of the object, ensuring that it
        // will not be deallocated while it is being used by this `Paint`
        // instance.
        unsafe {
            ImpellerPaintRetain(paint);
        }
        Paint { paint }
    }

    /// Sets the color of the paint.
    pub fn set_color(&mut self, color: &ImpellerColor) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetColor(self.paint, color as *const ImpellerColor);
        }
    }

    /// Sets the blend mode of the paint. The blend mode controls how the new
    /// paints contents are mixed with the values already drawn using previous
    /// draw calls.
    ///
    /// See https://api.flutter.dev/flutter/dart-ui/BlendMode.html for an
    /// explanation of the various blend modes.
    pub fn set_blend_mode(&mut self, mode: ImpellerBlendMode) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetBlendMode(self.paint, mode);
        }
    }

    /// Sets the paint draw style. The style controls if the closed
    /// shapes are filled and/or stroked.
    pub fn set_draw_style(&mut self, style: ImpellerDrawStyle) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetDrawStyle(self.paint, style);
        }
    }

    /// Sets how strokes rendered using this paint are capped.
    pub fn set_stroke_cap(&mut self, cap: ImpellerStrokeCap) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetStrokeCap(self.paint, cap);
        }
    }

    /// Sets how adjacent strokes rendered using this paint are joined.
    pub fn set_stroke_join(&mut self, join: ImpellerStrokeJoin) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetStrokeJoin(self.paint, join);
        }
    }

    /// Sets the width of the strokes rendered using this paint.
    pub fn set_stroke_width(&mut self, width: f32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetStrokeWidth(self.paint, width);
        }
    }

    /// Sets the miter limit of the strokes rendered using this paint.
    ///
    /// See https://api.flutter.dev/flutter/dart-ui/Paint/strokeMiterLimit.html
    /// for details on how miter limit works.
    pub fn set_stroke_miter(&mut self, miter: f32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetStrokeMiter(self.paint, miter);
        }
    }

    /// Sets the color filter of the paint.
    ///
    /// Color filters are functions that take two colors and mix them to
    /// produce a single color. This color is then usually merged with
    /// the destination during blending.
    pub fn set_color_filter(&mut self, color_filter: &ColorFilter) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetColorFilter(self.paint, color_filter.as_impeller_color_filter());
        }
    }

    /// Sets the color source of the paint.
    ///
    /// Color sources are functions that generate colors for each surface
    /// element covered by a draw call.
    pub fn set_color_source(&mut self, color_source: &ColorSource) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetColorSource(self.paint, color_source.as_impeller_color_source());
        }
    }

    /// Sets the image filter of the paint.
    ///
    /// Image filters are functions that are applied to regions of a texture to
    /// produce a single color.
    pub fn set_image_filter(&mut self, image_filter: &ImageFilter) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetImageFilter(self.paint, image_filter.as_impeller_image_filter());
        }
    }

    /// Sets the mask filter of the paint.
    ///
    /// Mask filters are functions that are applied over a shape after it has
    /// been drawn but before it has been blended into the final image.
    pub fn set_mask_filter(&mut self, mask_filter: &MaskFilter) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPaintSetMaskFilter(self.paint, mask_filter.as_impeller_mask_filter());
        }
    }

    /// Returns the raw `ImpellerPaint` pointer from this `Paint`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_paint(&self) -> ImpellerPaint {
        self.paint
    }
}

impl Drop for Paint {
    fn drop(&mut self) {
        // SAFETY: The internal `paint` reference is maintained properly by this implementation
        // and is safe to release.
        unsafe {
            ImpellerPaintRelease(self.paint);
        }
    }
}

/// SAFETY: Paints are context-agnostic and thread-safe.
unsafe impl Send for Paint {}
