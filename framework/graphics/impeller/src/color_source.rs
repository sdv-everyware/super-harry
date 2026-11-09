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

use impeller_rs_bindgen::ImpellerColor;
use impeller_rs_bindgen::ImpellerColorSource;
use impeller_rs_bindgen::ImpellerColorSourceCreateConicalGradientNew;
use impeller_rs_bindgen::ImpellerColorSourceCreateFragmentProgramNew;
use impeller_rs_bindgen::ImpellerColorSourceCreateImageNew;
use impeller_rs_bindgen::ImpellerColorSourceCreateLinearGradientNew;
use impeller_rs_bindgen::ImpellerColorSourceCreateRadialGradientNew;
use impeller_rs_bindgen::ImpellerColorSourceCreateSweepGradientNew;
use impeller_rs_bindgen::ImpellerColorSourceRelease;
use impeller_rs_bindgen::ImpellerColorSourceRetain;
use impeller_rs_bindgen::ImpellerMatrix;
use impeller_rs_bindgen::ImpellerPoint;
use impeller_rs_bindgen::ImpellerTextureSampling;
use impeller_rs_bindgen::ImpellerTileMode;

use crate::Context;
use crate::FragmentProgram;
use crate::Texture;

/// Color sources are functions that generate colors for each texture element
/// covered by a draw call. The colors for each element can be generated using a
/// mathematical function (to produce gradients for example) or sampled from a
/// texture.
pub struct ColorSource {
    color_source: ImpellerColorSource,
}

impl ColorSource {
    /// Creates a color source that forms a linear gradient.
    ///
    /// Parameters:
    ///   start_point:    Position of the start of the gradient
    ///   end_point:      Position of the end of the gradient
    ///   stop_count:     Number of color stops in the gradient
    ///   colors:         List of the colors at each color stop
    ///   stops:          List of the points of each color stop (between 0.0 and 1.0)
    ///   tile_mode:      Tiling mode of the gradient
    ///   transformation: Optional transform matrix for the gradient
    pub fn create_linear_gradient(
        start_point: &ImpellerPoint,
        end_point: &ImpellerPoint,
        stop_count: u32,
        colors: &[ImpellerColor],
        stops: &[f32],
        tile_mode: ImpellerTileMode,
        transformation: Option<&ImpellerMatrix>,
    ) -> Self {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            let color_source = ImpellerColorSourceCreateLinearGradientNew(
                start_point as *const ImpellerPoint,
                end_point as *const ImpellerPoint,
                stop_count,
                colors.as_ptr(),
                stops.as_ptr(),
                tile_mode,
                transformation.map_or(std::ptr::null(), |v| v as *const ImpellerMatrix),
            );
            ColorSource { color_source }
        }
    }

    /// Creates a color source that forms a radial gradient.
    ///
    /// Parameters:
    ///   center:         Position of the center of the gradient
    ///   radius:         Radius of the gradient
    ///   stop_count:     Number of color stops in the gradient
    ///   colors:         List of the colors at each color stop
    ///   stops:          List of the points of each color stop (between 0.0 and 1.0)
    ///   tile_mode:      Tiling mode of the gradient
    ///   transformation: Optional transform matrix for the gradient
    pub fn create_radial_gradient(
        center: &ImpellerPoint,
        radius: f32,
        stop_count: u32,
        colors: &[ImpellerColor],
        stops: &[f32],
        tile_mode: ImpellerTileMode,
        transformation: Option<&ImpellerMatrix>,
    ) -> Self {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            let color_source = ImpellerColorSourceCreateRadialGradientNew(
                center as *const ImpellerPoint,
                radius,
                stop_count,
                colors.as_ptr(),
                stops.as_ptr(),
                tile_mode,
                transformation.map_or(std::ptr::null(), |v| v as *const ImpellerMatrix),
            );
            ColorSource { color_source }
        }
    }

    /// Creates a color source that forms a conical gradient. This is similar to the
    /// conical gradient in Skia (see https://skia.org/docs/dev/design/conical/).
    ///
    /// Parameters:
    ///   start_center:   Position of the center of the start of the gradient
    ///   start_radius:   Radius of the start of the gradient
    ///   end_center:     Position of the center of the end of the gradient
    ///   end_radius:     Radius of the end of the gradient
    ///   stop_count:     Number of color stops in the gradient
    ///   colors:         List of the colors at each color stop
    ///   stops:          List of the points of each color stop (between 0.0 and 1.0)
    ///   tile_mode:      Tiling mode of the gradient
    ///   transformation: Optional transform matrix for the gradient
    #[allow(clippy::too_many_arguments)]
    pub fn create_conical_gradient(
        start_center: &ImpellerPoint,
        start_radius: f32,
        end_center: &ImpellerPoint,
        end_radius: f32,
        stop_count: u32,
        colors: &[ImpellerColor],
        stops: &[f32],
        tile_mode: ImpellerTileMode,
        transformation: Option<&ImpellerMatrix>,
    ) -> Self {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            let color_source = ImpellerColorSourceCreateConicalGradientNew(
                start_center as *const ImpellerPoint,
                start_radius,
                end_center as *const ImpellerPoint,
                end_radius,
                stop_count,
                colors.as_ptr(),
                stops.as_ptr(),
                tile_mode,
                transformation.map_or(std::ptr::null(), |v| v as *const ImpellerMatrix),
            );
            ColorSource { color_source }
        }
    }

    /// Creates a color source that forms a sweep or angular gradient.
    ///
    /// Parameters:
    ///   center:         Position of the center of the gradient
    ///   start:          Starting angle of the gradient (in degres)
    ///   end:            Ending angle of the gradient (in degrees)
    ///   stop_count:     Number of color stops in the gradient
    ///   colors:         List of the colors at each color stop
    ///   stops:          List of the points of each color stop (between 0.0 and 1.0)
    ///   tile_mode:      Tiling mode of the gradient
    ///   transformation: Optional transform matrix for the gradient
    #[allow(clippy::too_many_arguments)]
    pub fn create_sweep_gradient(
        center: &ImpellerPoint,
        start: f32,
        end: f32,
        stop_count: u32,
        colors: &[ImpellerColor],
        stops: &[f32],
        tile_mode: ImpellerTileMode,
        transformation: Option<&ImpellerMatrix>,
    ) -> Self {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            let color_source = ImpellerColorSourceCreateSweepGradientNew(
                center as *const ImpellerPoint,
                start,
                end,
                stop_count,
                colors.as_ptr(),
                stops.as_ptr(),
                tile_mode,
                transformation.map_or(std::ptr::null(), |v| v as *const ImpellerMatrix),
            );
            ColorSource { color_source }
        }
    }

    /// Create a color source that samples from an image.
    ///
    /// image:                `Texture` containing the image.
    /// horizontal_tile_mode: Horizontal tile mode for the image.
    /// vertical_tile_mode:   Vertical tile mode for the image.
    /// sampling:             Sampling mode for the image.
    /// transformation:       Optional transformation matrix for the image.
    pub fn create_image(
        image: &Texture,
        horizontal_tile_mode: ImpellerTileMode,
        vertical_tile_mode: ImpellerTileMode,
        sampling: ImpellerTextureSampling,
        transformation: Option<&ImpellerMatrix>,
    ) -> Self {
        // # Safety: Simple FFI call with safe input parameters.
        unsafe {
            let color_source = ImpellerColorSourceCreateImageNew(
                image.as_impeller_texture(),
                horizontal_tile_mode,
                vertical_tile_mode,
                sampling,
                transformation.map_or(std::ptr::null(), |v| v as *const ImpellerMatrix),
            );
            ColorSource { color_source }
        }
    }

    /// Create a color source whose pixels are shaded by a fragment
    /// program.
    ///
    /// See https://docs.flutter.dev/ui/design/graphics/fragment-shaders for more details.
    ///
    /// TODO(b/440154773): Utilize the shader metadata provided by impellerc to
    /// provide a more intutive API for the uniform data (rather than just a raw
    /// `data` slice of bytes).
    ///
    /// # Safety
    ///
    /// The caller must ensure that the `data` slice contains valid uniform data that is
    /// compatible with the expectations of the `fragment_program`.  The `fragment_program`
    /// and `samplers` must also have been created within the given `context`.
    pub unsafe fn create_fragment_program(
        context: &Context,
        fragment_program: &FragmentProgram,
        samplers: &[Texture],
        data: &[u8],
    ) -> Self {
        // SAFETY: The caller guarantees that the `data` slice is valid for the given
        // fragment program.
        unsafe {
            let mut impeller_textures: Vec<impeller_rs_bindgen::ImpellerTexture> =
                samplers.iter().map(|s| s.as_impeller_texture()).collect();
            let color_source = ImpellerColorSourceCreateFragmentProgramNew(
                context.as_impeller_context(),
                fragment_program.as_impeller_fragment_program(),
                impeller_textures.as_mut_ptr(),
                samplers.len(),
                data.as_ptr(),
                data.len(),
            );
            ColorSource { color_source }
        }
    }

    /// Creates a `ColorSource` from a raw `ImpellerColorSource` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided ImpellerColorSource pointer
    /// is a valid pointer properly obtained from Impeller.
    pub unsafe fn from_impeller(color_source: ImpellerColorSource) -> Self {
        // SAFETY: The caller guarantees that the provided `color_source` is a valid
        // pointer obtained from Impeller. The call to `ImpellerColorSourceRetain`
        // increments the reference count of the object, ensuring that it will not
        // be deallocated while it is being used by this `ColorSource` instance.
        unsafe {
            ImpellerColorSourceRetain(color_source);
        }
        ColorSource { color_source }
    }

    /// Returns the raw `ImpellerColorSource` pointer for this `ColorSource`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_color_source(&self) -> ImpellerColorSource {
        self.color_source
    }
}

impl Drop for ColorSource {
    fn drop(&mut self) {
        // SAFETY: The internal `color_source` reference is maintained properly by this
        // implementation, and it is safe to release.
        unsafe {
            ImpellerColorSourceRelease(self.color_source);
        }
    }
}
