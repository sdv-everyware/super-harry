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

use crate::egl::display::find_config;
use crate::egl::display::Display;
use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;
use crate::EGL;
use std::sync::Arc;

#[rustfmt::skip]
const EGL_CONTEXT_ATTRS: [khronos_egl::Int; 3] = [
    khronos_egl::CONTEXT_MAJOR_VERSION, 3,
    khronos_egl::NONE,
];

/// The EGL extension that lets a context be current without a surface.
const SURFACELESS_CONTEXT_EXTENSION: &str = "EGL_KHR_surfaceless_context";

/// Creates an OpenGL ES context on the given display, with no native surface.
///
/// A framebuffer must be created manually using a Texture, Renderbuffer, and/or EGLImage in order
/// to render anything). Requires the EGL_KHR_surfaceless_context and GL_OES_surfaceless_context
/// extensions to be supported by the platform.
///
/// The provided display must be properly opened and initialized. Every context made with
/// this function on one display uses the display's one config (`Display::context_config`).
pub fn create_surfaceless_context(display: &Display) -> Result<khronos_egl::Context, HarGlError> {
    let egl_config = display.context_config()?;
    let egl_context = EGL
        .create_context(display.as_egl_display(), egl_config, None, &EGL_CONTEXT_ATTRS)
        .map_err(HarGlError::prefixed_with("Error creating OpenGL ES context"))?;

    Ok(egl_context)
}

/// A GLES 3 context with no EGL surface, owning its EGLContext.
///
/// This is the building block of every context kind of this crate: it draws into
/// framebuffer objects that the owner makes. It keeps its display alive, and it destroys its
/// EGLContext when dropped, releasing it first if it is current on the calling thread.
pub struct SurfacelessContext {
    display: Arc<Display>,
    context: khronos_egl::Context,
}

impl SurfacelessContext {
    /// Creates the context on `display` and makes it current on the calling thread.
    ///
    /// Also loads the GL entry points if this is the first context of the process.
    pub fn new(display: Arc<Display>) -> Result<Self, HarGlError> {
        let context = create_surfaceless_context(&display)?;
        let surfaceless = SurfacelessContext { display, context };
        // SAFETY: The context was just created, no other thread knows it.
        unsafe { surfaceless.make_current()? };
        crate::load_gl_entry_points()?;
        Ok(surfaceless)
    }

    /// Makes the context current on the calling thread, with no draw or read surface.
    ///
    /// # Safety
    ///
    /// The context must not be current on another thread.
    pub unsafe fn make_current(&self) -> Result<(), HarGlError> {
        EGL.make_current(self.display.as_egl_display(), None, None, Some(self.context)).map_err(
            |error| {
                if self.display.has_extension(SURFACELESS_CONTEXT_EXTENSION) {
                    HarGlError::new(
                        ErrorKind::Egl,
                        format!("Failed to make OpenGL ES context current: {}", error),
                    )
                } else {
                    HarGlError::new(
                        ErrorKind::NotFound,
                        format!(
                            "Failed to make a context current without a surface ({}), the \
                            display does not support {}",
                            error, SURFACELESS_CONTEXT_EXTENSION
                        ),
                    )
                }
            },
        )
    }

    /// Whether the context is current on the calling thread.
    pub fn is_current(&self) -> bool {
        EGL.get_current_context() == Some(self.context)
    }

    /// The display the context is made on.
    pub fn display(&self) -> &Arc<Display> {
        &self.display
    }

    /// The EGLContext handle.
    pub fn egl_context(&self) -> khronos_egl::Context {
        self.context
    }
}

impl Drop for SurfacelessContext {
    fn drop(&mut self) {
        let egl_display = self.display.as_egl_display();
        // Releasing only this context leaves another display's context current, if it is.
        if self.is_current() {
            if let Err(error) = EGL.make_current(egl_display, None, None, None) {
                log::error!("Failed to release the OpenGL ES context: {}", error);
            }
        }
        if let Err(error) = EGL.destroy_context(egl_display, self.context) {
            log::error!("Failed to destroy the OpenGL ES context: {}", error);
        }
    }
}

/// Attributes for a framebuffer config that requires support for a Pbuffer surface, along with
/// 32 bit RGBA color and 24 bit depth buffers with OpenGL ES 3.x, including MSAA.
#[rustfmt::skip]
const EGL_PBUFFER_CONFIG_ATTRS_MSAA: [khronos_egl::Int; 21] = [
    khronos_egl::SURFACE_TYPE, khronos_egl::PBUFFER_BIT,
    khronos_egl::RENDERABLE_TYPE, khronos_egl::OPENGL_ES3_BIT,
    khronos_egl::RED_SIZE, 8,
    khronos_egl::GREEN_SIZE, 8,
    khronos_egl::BLUE_SIZE, 8,
    khronos_egl::ALPHA_SIZE, 8,
    khronos_egl::DEPTH_SIZE, 24,
    khronos_egl::STENCIL_SIZE, 8,
    khronos_egl::SAMPLE_BUFFERS, 1,
    khronos_egl::SAMPLES, 4,
    khronos_egl::NONE,
];

/// Attributes for a framebuffer config that requires support for a Pbuffer surface, along with
/// 32 bit RGBA color and 24 bit depth buffers with OpenGL ES 3.x, excluding MSAA.
#[rustfmt::skip]
const EGL_PBUFFER_CONFIG_ATTRS_NO_MSAA: [khronos_egl::Int; 17] = [
    khronos_egl::SURFACE_TYPE, khronos_egl::PBUFFER_BIT,
    khronos_egl::RENDERABLE_TYPE, khronos_egl::OPENGL_ES3_BIT,
    khronos_egl::RED_SIZE, 8,
    khronos_egl::GREEN_SIZE, 8,
    khronos_egl::BLUE_SIZE, 8,
    khronos_egl::ALPHA_SIZE, 8,
    khronos_egl::DEPTH_SIZE, 24,
    khronos_egl::STENCIL_SIZE, 8,
    khronos_egl::NONE,
];

/// Generates a set of Attributes for a Pbuffer surface of the given size.
fn make_pbuffer_surface_attrs(width: i32, height: i32) -> Vec<khronos_egl::Int> {
    #[rustfmt::skip]
    let options =vec![
        khronos_egl::WIDTH, width as khronos_egl::Int,
        khronos_egl::HEIGHT, height as khronos_egl::Int,
        khronos_egl::NONE,
    ];
    options
}

/// Creates an EGL pixel buffer (Pbuffer) surface of the specified size along with an OpenGL ES 3.x
/// context to render to it.
///
/// The provided display must be properly opened and initialized.
pub fn create_pbuffer_context(
    display: &Display,
    width: i32,
    height: i32,
) -> Result<(khronos_egl::Context, khronos_egl::Surface), HarGlError> {
    let egl_display = display.as_egl_display();
    let egl_config = find_config(display, &EGL_PBUFFER_CONFIG_ATTRS_MSAA)
        .or_else(|_| find_config(display, &EGL_PBUFFER_CONFIG_ATTRS_NO_MSAA))?;

    let surface = EGL.create_pbuffer_surface(
        egl_display,
        egl_config,
        make_pbuffer_surface_attrs(width, height).as_slice(),
    )?;
    let egl_context = EGL
        .create_context(display.as_egl_display(), egl_config, None, &EGL_CONTEXT_ATTRS)
        .map_err(HarGlError::prefixed_with("Error creating EGL Context"))?;

    Ok((egl_context, surface))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egl::test_utils::setup;

    #[test]
    fn a_surfaceless_context_is_current_after_creation() {
        let _gl = setup();
        let display = Display::create_surfaceless().expect("Failed to open display");
        let context = SurfacelessContext::new(display.clone()).expect("Failed to create context");
        assert!(context.is_current());
        assert!(Arc::ptr_eq(context.display(), &display));
    }

    #[test]
    fn dropping_a_current_context_releases_it() {
        let _gl = setup();
        let display = Display::create_surfaceless().expect("Failed to open display");
        let context = SurfacelessContext::new(display).expect("Failed to create context");
        let handle = context.egl_context();
        drop(context);
        assert_ne!(EGL.get_current_context(), Some(handle));
    }

    #[test]
    fn dropping_a_context_leaves_another_one_current() {
        let _gl = setup();
        let display = Display::create_surfaceless().expect("Failed to open display");
        let first = SurfacelessContext::new(display.clone()).expect("Failed to create context");
        let second = SurfacelessContext::new(display).expect("Failed to create context");
        drop(first);
        assert!(second.is_current());
    }
}
