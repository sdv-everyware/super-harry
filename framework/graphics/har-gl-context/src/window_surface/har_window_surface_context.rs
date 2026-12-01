/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! Encapsulates an EGL window surface context, keeping EGL/GLES logic contained.

use crate::egl::display::Display;
use crate::get_gl_proc_address;
use crate::har_gl_error::HarGlError;
use crate::HarGlContext;
use crate::EGL;
use gl::types::GLuint;
use har_platform_api::graphics::{DesktopBackend, GLContext, GLContextError, HarWindowContextId};
use log::error;
use std::sync::Arc;

/// EGL enum value for the X11 platform.
const EGL_PLATFORM_X11_KHR: GLuint = 0x31D5;

/// EGL enum value for the Wayland platform.
const EGL_PLATFORM_WAYLAND_KHR: GLuint = 0x31D8;

/// Encapsulates a native window-based GLES context.
pub struct HarWindowSurfaceContext {
    width: GLuint,
    height: GLuint,
    display: Arc<Display>,
    context: khronos_egl::Context,
    surface: khronos_egl::Surface,
}

impl Drop for HarWindowSurfaceContext {
    fn drop(&mut self) {
        let egl_display = self.display.as_egl_display();
        let _ = EGL.make_current(egl_display, None, None, None);
        let _ = EGL.destroy_surface(egl_display, self.surface);
        let _ = EGL.destroy_context(egl_display, self.context);
    }
}

impl HarWindowSurfaceContext {
    /// Initializes a window-based GLES context from a window ID.
    pub fn init(id: &HarWindowContextId) -> Result<Self, HarGlError> {
        let display = match id.backend {
            DesktopBackend::X11 => {
                Display::create_platform(EGL_PLATFORM_X11_KHR)
                    // SAFETY: The platform DEFAULT_DISPLAY constant represents the valid native
                    // display connection handle, fulfilling the contract for initializing the
                    // display handle.
                    .or_else(|_| unsafe { Display::create_native(khronos_egl::DEFAULT_DISPLAY) })?
            }
            DesktopBackend::Wayland => {
                let display_token = id
                    .surface
                    .display()
                    .unwrap_or(har_platform_api::graphics::HAR_GL_DEFAULT_DISPLAY);
                Display::create_platform_with_display(EGL_PLATFORM_WAYLAND_KHR, display_token)
                    .or_else(|_| {
                        // SAFETY: DEFAULT_DISPLAY is always a valid fallback connection handle.
                        unsafe { Display::create_native(khronos_egl::DEFAULT_DISPLAY) }
                    })?
            }
        };

        let egl_display = display.as_egl_display();

        #[rustfmt::skip]
        let config_attrs = [
            khronos_egl::SURFACE_TYPE, khronos_egl::WINDOW_BIT,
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

        let mut candidate_configs = Vec::with_capacity(16);
        EGL.choose_config(egl_display, &config_attrs, &mut candidate_configs)
            .map_err(HarGlError::prefixed_with("Failed to choose EGL config"))?;

        let config = candidate_configs.first().copied().ok_or_else(|| {
            HarGlError::new(crate::ErrorKind::Egl, "No matching EGL config found")
        })?;

        let context_attrs = [khronos_egl::CONTEXT_MAJOR_VERSION, 3, khronos_egl::NONE];

        let context = EGL
            .create_context(egl_display, config, None, &context_attrs)
            .map_err(HarGlError::prefixed_with("Failed to create EGL context"))?;

        let native_window = id.surface.window().as_ptr();

        // SAFETY: The caller provides `surface` as an unforgeable `HarGlSurface` token,
        // statically guaranteeing that `native_window` points to a valid platform window
        // created on this exact display connection.
        let surface = unsafe {
            EGL.create_window_surface(egl_display, config, native_window, None)
                .map_err(HarGlError::prefixed_with("Failed to create EGL window surface"))?
        };

        EGL.make_current(egl_display, Some(surface), Some(surface), Some(context))
            .map_err(HarGlError::prefixed_with("Failed to make context current"))?;
        let _ = EGL.swap_interval(egl_display, 1);

        load_gl_fns();

        Ok(HarWindowSurfaceContext {
            width: id.width as GLuint,
            height: id.height as GLuint,
            display,
            context,
            surface,
        })
    }

    /// Initializes and returns a boxed `GLContext`.
    pub fn init_boxed(id: &HarWindowContextId) -> Result<Box<dyn GLContext>, HarGlError> {
        Ok(Box::new(Self::init(id)?))
    }
}

// SAFETY: See individual methods for implementation safety notes.
unsafe impl GLContext for HarWindowSurfaceContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL
    // library function, or null if the requested function isn't found.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        crate::get_gl_proc_address(name)
    }

    /// Makes the EGL context current on the calling thread.
    ///
    /// # Safety
    ///
    /// Callers must make sure that no other thread will access this context
    /// while it is current and in use by the calling thread.
    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        EGL.make_current(
            self.display.as_egl_display(),
            Some(self.surface),
            Some(self.surface),
            Some(self.context),
        )
        .map_err(|e| GLContextError::Egl(e.to_string()))?;
        Ok(())
    }

    /// Swaps buffer visible on the display.
    ///
    /// # Safety
    ///
    /// This context must be current on the current thread before calling this
    /// function.
    unsafe fn swap_buffers(&mut self) -> bool {
        if let Err(e) = EGL.swap_buffers(self.display.as_egl_display(), self.surface) {
            error!("Failed to swap buffers: {:?}", e);
            return false;
        }
        true
    }

    // SAFETY: The Display maintained by the context is held in an Arc, which will only be
    // dropped when all contexts relying on that display are also dropped. Hence, the
    // returned HarGlDisplay will be valid for at least as long as this context is valid.
    fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay> {
        // SAFETY: The HarGlDisplay is created from the same display used by the context and
        // will be valid for at least as long as this context is valid.
        Some(unsafe {
            har_platform_api::looper::HarGlDisplay::from_ptr(self.display.as_egl_display().as_ptr())
        })
    }
}

impl HarGlContext for HarWindowSurfaceContext {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }
}

fn load_gl_fns() {
    gl::BindFramebuffer::load_with(get_gl_proc_address);
    gl::BindRenderbuffer::load_with(get_gl_proc_address);
    gl::BindTexture::load_with(get_gl_proc_address);
    gl::BlitFramebuffer::load_with(get_gl_proc_address);
    gl::CheckFramebufferStatus::load_with(get_gl_proc_address);
    gl::DeleteFramebuffers::load_with(get_gl_proc_address);
    gl::DeleteTextures::load_with(get_gl_proc_address);
    gl::Flush::load_with(get_gl_proc_address);
    gl::Finish::load_with(get_gl_proc_address);
    gl::FramebufferTexture2D::load_with(get_gl_proc_address);
    gl::FramebufferRenderbuffer::load_with(get_gl_proc_address);
    gl::GenFramebuffers::load_with(get_gl_proc_address);
    gl::GenRenderbuffers::load_with(get_gl_proc_address);
    gl::GenTextures::load_with(get_gl_proc_address);
    gl::GetString::load_with(get_gl_proc_address);
    gl::ReadPixels::load_with(get_gl_proc_address);
    gl::RenderbufferStorage::load_with(get_gl_proc_address);
    gl::RenderbufferStorageMultisample::load_with(get_gl_proc_address);
    gl::TexImage2D::load_with(get_gl_proc_address);
    gl::Viewport::load_with(get_gl_proc_address);
}
