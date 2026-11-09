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

use impeller_rs_bindgen::ImpellerISize;
use impeller_rs_bindgen::ImpellerPixelFormat;
use impeller_rs_bindgen::ImpellerSurface;
use impeller_rs_bindgen::ImpellerSurfaceCreateWrappedFBONew;
use impeller_rs_bindgen::ImpellerSurfaceCreateWrappedMetalDrawableNew;
use impeller_rs_bindgen::ImpellerSurfaceDrawDisplayList;
use impeller_rs_bindgen::ImpellerSurfaceRelease;
use impeller_rs_bindgen::ImpellerSurfaceRetain;

use crate::Context;
use crate::DisplayList;

/// A surface represents a render target for Impeller to direct the rendering
/// intent specified the form of display lists to.
///
/// Render targets are how Impeller API users perform Window System Integration
/// (WSI). Users wrap swapchain images as surfaces and draw display lists onto
/// these surfaces to present content.
///
/// Creating surfaces is typically platform and client-rendering-API specific.
pub struct Surface {
    surface: ImpellerSurface,
}

impl Surface {
    /// Creates a new surface by wrapping an existing OpenGL or OpenGL ES
    /// framebuffer object (FBO).
    ///
    /// The framebuffer must be complete as determined by a call to
    /// `glCheckFramebufferStatus`.  The framebuffer is still owned by the
    /// caller and it must be collected once the Impeller surface is
    /// collected.
    ///
    /// Returns the new `Surface` if successful, or None upon failure.
    ///
    /// # Safety
    ///
    /// The provided `fbo` must be a valid OpenGL framebuffer object that was
    /// created in the same OpenGL context that is used by the Impeller `context`.
    pub unsafe fn create_wrapped_fbo(
        context: &Context,
        fbo: u64,
        format: ImpellerPixelFormat,
        size: &ImpellerISize,
    ) -> Option<Self> {
        // SAFETY: The FFI call is safe because:
        // - The `context` parameter is a valid pointer to an Impeller context.
        // - The `fbo` parameter is a valid OpenGL framebuffer object.
        // - The `format` parameter is a valid Impeller pixel format.
        // - The `size` parameter is a valid pointer to an ImpellerISize.
        unsafe {
            let surface = ImpellerSurfaceCreateWrappedFBONew(
                context.as_impeller_context(),
                fbo,
                format,
                size as *const ImpellerISize,
            );
            // Check the returned surface (NULL is returned on failure).
            if surface.is_null() {
                None
            } else {
                Some(Surface { surface })
            }
        }
    }

    /// Create a surface by wrapping a Metal drawable. This is useful
    /// during WSI when the drawable is the backing store of the Metal
    /// layer being drawn to.
    ///
    /// The Metal layer must be using the same device managed by the
    /// underlying context.
    ///
    /// Returns the new `Surface` if successful, or None upon failure.
    ///
    /// # Warning
    ///
    /// Metal support is experimental and untested.
    ///
    /// # Safety
    ///
    /// The provided `metal_drawable` must be a valid Metal drawable that was
    /// created in the same Metal device that is used by the Impeller `context`.
    pub unsafe fn create_wrapped_metal_drawable(
        context: &Context,
        metal_drawable: *mut std::ffi::c_void,
    ) -> Option<Self> {
        // SAFETY: The FFI call is safe because:
        // - The `context` parameter is a valid pointer to an Impeller context.
        // - The `metal_drawable` parameter is a valid Metal drawable.
        unsafe {
            let surface = ImpellerSurfaceCreateWrappedMetalDrawableNew(
                context.as_impeller_context(),
                metal_drawable,
            );
            // Check the returned surface (NULL is returned on failure).
            if surface.is_null() {
                None
            } else {
                Some(Surface { surface })
            }
        }
    }

    /// Creates a new surface using the given raw `ImpellerSurface` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `surface` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(surface: ImpellerSurface) -> Self {
        // # Safety: The caller guarantees that the `surface` pointer is a valid
        // Impeller object, and the FFI call `ImpellerSurfaceRetain` will
        // correctly increment the reference count of the object.
        unsafe {
            ImpellerSurfaceRetain(surface);
        }
        Surface { surface }
    }

    /// Draws a display list onto the surface. The same display list can
    /// be drawn multiple times to different surfaces.
    ///
    /// WARNING: In the OpenGL backend, Impeller will not make an effort to
    /// preserve the OpenGL state that is current in the context.  Embedders
    /// that perform additional OpenGL operations in the context should expect
    /// a default state after control transitions back to them. Key state to
    /// watch out for would be the viewports, stencil rects, test toggles,
    /// resource (texture, framebuffer, buffer) bindings, etc...
    pub fn draw_display_list(&mut self, display_list: &DisplayList) -> bool {
        // SAFETY: Simple FFI call with only the local Impeller object reference,
        // but see warning in the function documentation if also using unsafe GL
        // operations alongside Impeller.
        unsafe {
            ImpellerSurfaceDrawDisplayList(self.surface, display_list.as_impeller_display_list())
        }
    }

    /// Returns the raw `ImpellerSurface` pointer from this `Surface`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_surface(&self) -> ImpellerSurface {
        self.surface
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: The internal `surface` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerSurfaceRelease(self.surface);
        }
    }
}
