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

use impeller_rs_bindgen::ImpellerClipOperation;
use impeller_rs_bindgen::ImpellerDisplayListBuilder;
use impeller_rs_bindgen::ImpellerDisplayListBuilderClipOval;
use impeller_rs_bindgen::ImpellerDisplayListBuilderClipPath;
use impeller_rs_bindgen::ImpellerDisplayListBuilderClipRect;
use impeller_rs_bindgen::ImpellerDisplayListBuilderClipRoundedRect;
use impeller_rs_bindgen::ImpellerDisplayListBuilderCreateDisplayListNew;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawDashedLine;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawDisplayList;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawLine;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawOval;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawPaint;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawParagraph;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawPath;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawRect;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawRoundedRect;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawRoundedRectDifference;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawShadow;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawTexture;
use impeller_rs_bindgen::ImpellerDisplayListBuilderDrawTextureRect;
use impeller_rs_bindgen::ImpellerDisplayListBuilderGetSaveCount;
use impeller_rs_bindgen::ImpellerDisplayListBuilderGetTransform;
use impeller_rs_bindgen::ImpellerDisplayListBuilderNew;
use impeller_rs_bindgen::ImpellerDisplayListBuilderRelease;
use impeller_rs_bindgen::ImpellerDisplayListBuilderResetTransform;
use impeller_rs_bindgen::ImpellerDisplayListBuilderRestore;
use impeller_rs_bindgen::ImpellerDisplayListBuilderRestoreToCount;
use impeller_rs_bindgen::ImpellerDisplayListBuilderRetain;
use impeller_rs_bindgen::ImpellerDisplayListBuilderRotate;
use impeller_rs_bindgen::ImpellerDisplayListBuilderSave;
use impeller_rs_bindgen::ImpellerDisplayListBuilderSaveLayer;
use impeller_rs_bindgen::ImpellerDisplayListBuilderScale;
use impeller_rs_bindgen::ImpellerDisplayListBuilderSetTransform;
use impeller_rs_bindgen::ImpellerDisplayListBuilderTransform;
use impeller_rs_bindgen::ImpellerDisplayListBuilderTranslate;
use impeller_rs_bindgen::ImpellerDisplayListRelease;
use impeller_rs_bindgen::ImpellerMatrix;
use impeller_rs_bindgen::ImpellerPoint;
use impeller_rs_bindgen::ImpellerRect;
use impeller_rs_bindgen::ImpellerRoundingRadii;
use impeller_rs_bindgen::ImpellerTextureSampling;

use crate::DisplayList;
use crate::ImageFilter;
use crate::Paint;
use crate::Paragraph;
use crate::Path;
use crate::Texture;

/// Display list builders allow for the incremental creation of display lists.
///
/// Display list builders are context-agnostic.
pub struct DisplayListBuilder {
    display_list_builder: ImpellerDisplayListBuilder,
}

impl DisplayListBuilder {
    /// Creates a new display list builder.
    ///
    /// An optional cull rectangle may be specified. Impeller is allowed
    /// to treat the contents outside this rectangle as being undefined.
    /// This may aid performance optimizations.
    ///
    /// Parameters:
    ///   cull_rect: The Optional cull rectangle or None.
    pub fn new(cull_rect: Option<&ImpellerRect>) -> Self {
        // SAFETY: Simple FFI call with safe input arguments. The `cull_rect` argument
        // is explicitly marked as NULLABLE by the Impeller C API.
        unsafe {
            let display_list_builder = ImpellerDisplayListBuilderNew(
                cull_rect.map_or(std::ptr::null(), |v| v as *const ImpellerRect),
            );
            DisplayListBuilder { display_list_builder }
        }
    }

    /// Creates a new display list builder from a raw `ImpellerDisplayListBuilder` pointer.
    ///
    /// # Safety
    ///
    /// The provided `display_list_builder` must be a valid pointer properly obtained
    /// from Impeller,
    pub unsafe fn from_impeller(display_list_builder: ImpellerDisplayListBuilder) -> Self {
        // SAFETY: The caller guarantees that the provided `display_list_builder` is a valid
        // pointer obtained from Impeller. This function calls `ImpellerDisplayListBuilderRetain`
        // to increment the reference count of the Impeller object, ensuring that it will remain
        // valid for the lifetime of the `DisplayListBuilder` struct.
        unsafe {
            ImpellerDisplayListBuilderRetain(display_list_builder);
        }
        DisplayListBuilder { display_list_builder }
    }

    /// Creates a new display list using the rendering intent already encoded
    /// in this builder.
    ///
    /// The builder is reset after this call.
    pub fn create_display_list(&self) -> DisplayList {
        // SAFETY: This makes an FFI call to Impeller with only the local Impeller object
        // reference. It then immediately wraps the returned pointer into another Rust struct
        // and manages the reference counts of the underlying Impeller object so that only the
        // reference held by the new Rust struct remains.
        unsafe {
            let display_list =
                ImpellerDisplayListBuilderCreateDisplayListNew(self.display_list_builder);

            // Create a Rust-side `DisplayList` from the result (this will retain a new
            // reference to the Impeller object).
            let dl = DisplayList::from_impeller(display_list);

            // Release the local reference on the display list before returning it.
            ImpellerDisplayListRelease(display_list);
            dl
        }
    }

    /// Stashes the current transformation and clip state onto a save stack.
    pub fn save(&mut self) {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe {
            ImpellerDisplayListBuilderSave(self.display_list_builder);
        }
    }

    /// Stashes the current transformation and clip state onto a save stack
    /// and creates an offscreen layer onto which subsequent rendering intent
    /// will be directed to.
    ///
    /// On the balancing call to `restore`, the supplied paints, filters, and
    /// blend modes will be used to composite the offscreen contents back onto
    /// the display display list.
    ///
    /// Parameters:
    ///   bounds:   The bounds of the new layer.
    ///   paint:    The paint used for compositing the new layer upon restore.
    ///   backdrop: The backdrop filter applied behind the layer upon restore.
    pub fn save_layer(
        &mut self,
        bounds: &ImpellerRect,
        paint: Option<&Paint>,
        backdrop: Option<&ImageFilter>,
    ) {
        // SAFETY: Simple FFI call. Both `paint` and `backdrop` are specified as NULLABLE
        // in the Impeller API.
        unsafe {
            ImpellerDisplayListBuilderSaveLayer(
                self.display_list_builder,
                bounds as *const ImpellerRect,
                paint.map_or(std::ptr::null_mut(), |v| v.as_impeller_paint()),
                backdrop.map_or(std::ptr::null_mut(), |v| v.as_impeller_image_filter()),
            );
        }
    }

    /// Pops the last entry that was pushed onto the save stack by a call to
    /// `save` or `save_layer`.
    pub fn restore(&mut self) {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe {
            ImpellerDisplayListBuilderRestore(self.display_list_builder);
        }
    }

    /// Applies a scale to the transformation matrix currently on top of the
    /// save stack.
    pub fn scale(&mut self, x_scale: f32, y_scale: f32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderScale(self.display_list_builder, x_scale, y_scale);
        }
    }

    /// Applies a clockwise rotation to the transformation matrix currently on
    /// top of the save stack.
    pub fn rotate(&mut self, angle_degrees: f32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderRotate(self.display_list_builder, angle_degrees);
        }
    }

    /// Applies a translation to the transformation matrix currently on top of
    /// the save stack.
    pub fn translate(&mut self, x_translation: f32, y_translation: f32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderTranslate(
                self.display_list_builder,
                x_translation,
                y_translation,
            );
        }
    }

    /// Applies the provided transformation to the transformation matrix
    /// currently on top of the save stack.
    pub fn transform(&mut self, transform: &ImpellerMatrix) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderTransform(
                self.display_list_builder,
                transform as *const ImpellerMatrix,
            );
        }
    }

    /// Clears the transformation on top of the save stack and replaces it
    /// with the given transformation matrix.
    pub fn set_transform(&mut self, transform: &ImpellerMatrix) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderSetTransform(
                self.display_list_builder,
                transform as *const ImpellerMatrix,
            );
        }
    }

    /// Fetches the transformation matrix currently on top of the save stack.
    pub fn get_transform(&self, out_transform: &mut ImpellerMatrix) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderGetTransform(
                self.display_list_builder,
                out_transform as *mut ImpellerMatrix,
            );
        }
    }

    /// Resets the transform currently on top of the save stack to identity.
    pub fn reset_transform(&mut self) {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe {
            ImpellerDisplayListBuilderResetTransform(self.display_list_builder);
        }
    }

    /// Returns the current size of the save stack.
    pub fn get_save_count(&self) -> u32 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerDisplayListBuilderGetSaveCount(self.display_list_builder) }
    }

    /// Effectively calls `restore` until the size of the save stack is less
    /// than or equal to the given count.
    pub fn restore_to_count(&mut self, count: u32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderRestoreToCount(self.display_list_builder, count);
        }
    }

    /// Reduces the current clip region by applying the given clip operation to
    /// the current clip region and the provided rectangle.
    pub fn clip_rect(&mut self, rect: &ImpellerRect, op: ImpellerClipOperation) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderClipRect(
                self.display_list_builder,
                rect as *const ImpellerRect,
                op,
            );
        }
    }

    /// Reduces the current clip region by applying the given clip operation to
    /// the current clip region and the oval (ellipse) specified by the given
    /// rectangle.
    pub fn clip_oval(&mut self, oval_bounds: &ImpellerRect, op: ImpellerClipOperation) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderClipOval(
                self.display_list_builder,
                oval_bounds as *const ImpellerRect,
                op,
            );
        }
    }

    /// Reduces the current clip region by applying the given clip operation to
    /// the current clip region and the given rounded rectangle.
    pub fn clip_rounded_rect(
        &mut self,
        rect: &ImpellerRect,
        radii: &ImpellerRoundingRadii,
        op: ImpellerClipOperation,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderClipRoundedRect(
                self.display_list_builder,
                rect as *const ImpellerRect,
                radii as *const ImpellerRoundingRadii,
                op,
            );
        }
    }

    /// Reduces the current clip region by applying the given clip operation to
    /// the current clip region and the given `Path`.
    pub fn clip_path(&mut self, path: &Path, op: ImpellerClipOperation) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderClipPath(
                self.display_list_builder,
                path.as_impeller_path(),
                op,
            );
        }
    }

    /// Fills the current clip region with the specified `Paint`.
    pub fn draw_paint(&mut self, paint: &Paint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawPaint(
                self.display_list_builder,
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws a line segment.
    ///
    /// Parameters:
    ///   from:  The starting point of the line
    ///   to:    The ending point of the line
    ///   paint: The paint used to draw the line
    pub fn draw_line(&mut self, from: &ImpellerPoint, to: &ImpellerPoint, paint: &Paint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawLine(
                self.display_list_builder,
                from as *const ImpellerPoint,
                to as *const ImpellerPoint,
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws a line segment.
    ///
    /// Parameters:
    ///   from:       The starting point of the line
    ///   to:         The ending point of the line
    ///   on_length:  The visible length of each dash on the line
    ///   off_length: The invisible length of each dash on the line
    ///   paint:      The paint used to draw the line
    pub fn draw_dashed_line(
        &mut self,
        from: &ImpellerPoint,
        to: &ImpellerPoint,
        on_length: f32,
        off_length: f32,
        paint: &Paint,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawDashedLine(
                self.display_list_builder,
                from as *const ImpellerPoint,
                to as *const ImpellerPoint,
                on_length,
                off_length,
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws the given rectangle using the given paint.
    pub fn draw_rect(&mut self, rect: &ImpellerRect, paint: &Paint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawRect(
                self.display_list_builder,
                rect as *const ImpellerRect,
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws the oval (ellipse) specified by the given rectangle using the
    /// given paint.
    pub fn draw_oval(&mut self, oval_bounds: &ImpellerRect, paint: &Paint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawOval(
                self.display_list_builder,
                oval_bounds as *const ImpellerRect,
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws the given rounded rectangle using the given paint.
    pub fn draw_rounded_rect(
        &mut self,
        rect: &ImpellerRect,
        radii: &ImpellerRoundingRadii,
        paint: &Paint,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawRoundedRect(
                self.display_list_builder,
                rect as *const ImpellerRect,
                radii as *const ImpellerRoundingRadii,
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws the given outer rounded rectangle using the given paint, after
    /// subtracting out the area of the given inner rectangle
    pub fn draw_rounded_rect_difference(
        &mut self,
        outer_rect: &ImpellerRect,
        outer_radii: &ImpellerRoundingRadii,
        inner_rect: &ImpellerRect,
        inner_radii: &ImpellerRoundingRadii,
        paint: &Paint,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawRoundedRectDifference(
                self.display_list_builder,
                outer_rect as *const ImpellerRect,
                outer_radii as *const ImpellerRoundingRadii,
                inner_rect as *const ImpellerRect,
                inner_radii as *const ImpellerRoundingRadii,
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws the given path with the given paint.
    pub fn draw_path(&mut self, path: &Path, paint: &Paint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawPath(
                self.display_list_builder,
                path.as_impeller_path(),
                paint.as_impeller_paint(),
            );
        }
    }

    /// Draws the given display list, using the specified opacity.
    pub fn draw_display_list(&mut self, display_list: &DisplayList, opacity: f32) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawDisplayList(
                self.display_list_builder,
                display_list.as_impeller_display_list(),
                opacity,
            );
        }
    }

    /// Draws the given paragraph at the given point.
    pub fn draw_paragraph(&mut self, paragraph: &Paragraph, point: &ImpellerPoint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawParagraph(
                self.display_list_builder,
                paragraph.as_impeller_paragraph(),
                point as *const ImpellerPoint,
            );
        }
    }

    /// Draws a shadow for the given path.
    ///
    /// Parameters:
    ///   path:                    The path that will be used to cast the shadow.
    ///   color:                   The color of the shadow.
    ///   elevation:               The elevation of the caster above the surface.
    ///   occluder_is_transparent: Whether the occluder is transparent.
    ///   device_pixel_ratio:      The device pixel ratio.
    pub fn draw_shadow(
        &mut self,
        path: &Path,
        color: &impeller_rs_bindgen::ImpellerColor,
        elevation: f32,
        occluder_is_transparent: bool,
        device_pixel_ratio: f32,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerDisplayListBuilderDrawShadow(
                self.display_list_builder,
                path.as_impeller_path(),
                color,
                elevation,
                occluder_is_transparent,
                device_pixel_ratio,
            );
        }
    }

    /// Draws the given texture at the given point, using the provided sampling.
    ///
    /// An optional Paint can be specified to alter how the image is drawn.
    pub fn draw_texture(
        &mut self,
        texture: &Texture,
        point: &ImpellerPoint,
        sampling: ImpellerTextureSampling,
        paint: Option<&Paint>,
    ) {
        // SAFETY: Simple FFI call with safe input parameters. The `paint`
        // parameter is specified as NULLABLE in the Impeller API.
        unsafe {
            ImpellerDisplayListBuilderDrawTexture(
                self.display_list_builder,
                texture.as_impeller_texture(),
                point as *const ImpellerPoint,
                sampling,
                paint.map_or(std::ptr::null_mut(), |v| v.as_impeller_paint()),
            );
        }
    }

    /// Draws a section of the given texture into a given area of the surface.
    ///
    /// The section of source texture is scaled to match the destination as
    /// required.
    ///
    /// An optional Paint can be specified to alter how the image is drawn.
    ///
    /// Parameters:
    ///   texture:   The texture to be referenced when drawing
    ///   src_rect:  Area of the source texture to be copied from
    ///   dest_rect: Area of the surface or layer to be copied to
    ///   sampling:  How to sample the texture
    ///   paint:     Optional paint to be used while drawing.
    pub fn draw_texture_rect(
        &mut self,
        texture: &Texture,
        src_rect: &ImpellerRect,
        dst_rect: &ImpellerRect,
        sampling: ImpellerTextureSampling,
        paint: Option<&Paint>,
    ) {
        // SAFETY: Simple FFI call with safe input parameters. The `paint`
        // parameter is specified as NULLABLE in the Impeller API.
        unsafe {
            ImpellerDisplayListBuilderDrawTextureRect(
                self.display_list_builder,
                texture.as_impeller_texture(),
                src_rect as *const ImpellerRect,
                dst_rect as *const ImpellerRect,
                sampling,
                paint.map_or(std::ptr::null_mut(), |v| v.as_impeller_paint()),
            );
        }
    }

    /// Returns the raw `ImpellerDisplayListBuilder` pointer from this `DisplayListBuilder`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_display_list_builder(&self) -> ImpellerDisplayListBuilder {
        self.display_list_builder
    }
}

impl Drop for DisplayListBuilder {
    fn drop(&mut self) {
        // SAFETY: The internal `display_list_builder` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerDisplayListBuilderRelease(self.display_list_builder);
        }
    }
}

/// SAFETY: DisplayListBuilders are context-agnostic and thread-compatible.
unsafe impl Send for DisplayListBuilder {}
