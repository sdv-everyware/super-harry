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

use impeller_rs_bindgen::ImpellerImageFilter;
use impeller_rs_bindgen::ImpellerImageFilterCreateBlurNew;
use impeller_rs_bindgen::ImpellerImageFilterCreateComposeNew;
use impeller_rs_bindgen::ImpellerImageFilterCreateDilateNew;
use impeller_rs_bindgen::ImpellerImageFilterCreateErodeNew;
use impeller_rs_bindgen::ImpellerImageFilterCreateFragmentProgramNew;
use impeller_rs_bindgen::ImpellerImageFilterCreateMatrixNew;
use impeller_rs_bindgen::ImpellerImageFilterRelease;
use impeller_rs_bindgen::ImpellerImageFilterRetain;
use impeller_rs_bindgen::ImpellerMatrix;
use impeller_rs_bindgen::ImpellerTextureSampling;
use impeller_rs_bindgen::ImpellerTileMode;

use crate::Context;
use crate::FragmentProgram;
use crate::Texture;

/// Image filters are functions that are applied regions of a texture to produce
/// a single color. Contrast this with color filters that operate independently
/// on a per-pixel basis. The generated color is then merged with the
/// destination during blending.
pub struct ImageFilter {
    image_filter: ImpellerImageFilter,
}

impl ImageFilter {
    /// Creates an image filter that applies a Gaussian blur.
    ///
    /// The Gaussian blur applied may be an approximation for
    /// performance.
    ///
    /// Parameters:
    ///   x_sigma:   The sigma (spread) in the X direction.
    ///   y_sigma:   The sigma (spread) in the Y direction.
    ///   tile_mode: The tile mode.
    pub fn create_blur(x_sigma: f32, y_sigma: f32, tile_mode: ImpellerTileMode) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let image_filter = ImpellerImageFilterCreateBlurNew(x_sigma, y_sigma, tile_mode);
            ImageFilter { image_filter }
        }
    }

    /// Creates an image filter that enhances the per-channel pixel values to
    /// the maximum value in a circle around the pixel.
    pub fn create_dilate(x_radius: f32, y_radius: f32) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let image_filter = ImpellerImageFilterCreateDilateNew(x_radius, y_radius);
            ImageFilter { image_filter }
        }
    }

    /// Creates an image filter that dampens the per-channel pixel values to
    /// the minimum value in a circle around the pixel.
    pub fn create_erode(x_radius: f32, y_radius: f32) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let image_filter = ImpellerImageFilterCreateErodeNew(x_radius, y_radius);
            ImageFilter { image_filter }
        }
    }

    /// Creates an image filter that applies a transformation matrix to
    /// the underlying image.
    ///
    /// Parameters:
    ///   matrix:    The transformation matrix to apply.
    ///   sampling:  The image sampling mode.
    pub fn create_matrix(matrix: &ImpellerMatrix, sampling: ImpellerTextureSampling) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let image_filter =
                ImpellerImageFilterCreateMatrixNew(matrix as *const ImpellerMatrix, sampling);
            ImageFilter { image_filter }
        }
    }

    /// Create an image filter where each pixel is shaded by a fragment
    /// program.
    ///
    /// See https://docs.flutter.dev/ui/design/graphics/fragment-shaders for more details.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the `fragment_program` and `samplers` were created
    /// in the provided `context`. The caller must also ensure that the `data` slice
    /// contains valid uniform data that is compatible with the expectations of the
    /// `fragment_program`.
    pub unsafe fn create_fragment_program(
        context: &Context,
        fragment_program: &FragmentProgram,
        samplers: &[Texture],
        data: &[u8],
    ) -> Self {
        // SAFETY: The caller guarantees that the `fragment_program` and `samplers`
        // were created in the provided `context`, and that the `data` slice is valid
        // for the given fragment program.
        unsafe {
            let mut impeller_textures: Vec<impeller_rs_bindgen::ImpellerTexture> =
                samplers.iter().map(|s| s.as_impeller_texture()).collect();
            let image_filter = ImpellerImageFilterCreateFragmentProgramNew(
                context.as_impeller_context(),
                fragment_program.as_impeller_fragment_program(),
                impeller_textures.as_mut_ptr(),
                samplers.len(),
                data.as_ptr(),
                data.len(),
            );
            ImageFilter { image_filter }
        }
    }

    /// Creates a composed filter that when applied is identical to
    /// subsequently applying the inner and then the outer filters.
    ///
    /// E.g.: result = outer_filter(inner_filter(source))
    ///
    pub fn create_compose(outer: &ImageFilter, inner: &ImageFilter) -> Self {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            let image_filter = ImpellerImageFilterCreateComposeNew(
                outer.as_impeller_image_filter(),
                inner.as_impeller_image_filter(),
            );
            ImageFilter { image_filter }
        }
    }

    /// Creates a new `ImageFilter` from the given raw `ImpellerImageFilter` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `image_filter` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(image_filter: ImpellerImageFilter) -> Self {
        // SAFETY: The caller guarantees that the provided `image_filter` is a valid pointer
        // obtained from Impeller. The `ImpellerImageFilterRetain` call will increment the
        // reference count of the object, ensuring that it will not be deallocated while
        // it is being used by this `ImageFilter` instance.
        unsafe {
            ImpellerImageFilterRetain(image_filter);
        }

        ImageFilter { image_filter }
    }

    /// Returns the raw `ImpellerImageFilter` pointer from this `ImageFilter`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_image_filter(&self) -> ImpellerImageFilter {
        self.image_filter
    }
}

impl Drop for ImageFilter {
    fn drop(&mut self) {
        // SAFETY: The internal `image_filter` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerImageFilterRelease(self.image_filter);
        }
    }
}
