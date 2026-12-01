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

use std::sync::Arc;

use crate::egl::context::create_surfaceless_context;
use crate::egl::display::Display;
use crate::get_gl_proc_address;
use crate::har_gl_error::HarGlError;

use crate::HarGlContext;
use crate::EGL;
use gl::types::GLuint;
use har_platform_api::graphics::GLContext;
use har_platform_api::graphics::GLContextError;
use har_platform_api::graphics::HarSurfacelessContextId;
use log::error;

#[cfg(test)]
use mockall::*;

/// A headless, surfaceless GL context which renders to an offscreen
/// multisampled Framebuffer.
pub struct HarSurfacelessContext {
    width: GLuint,
    height: GLuint,

    // EGL Context.
    display: Arc<Display>,
    context: khronos_egl::Context,

    // Offscreen rendering targets.
    offscreen_fbo: GLuint,
    color_rb: GLuint,
    depth_stencil_rb: GLuint,
}

impl Drop for HarSurfacelessContext {
    fn drop(&mut self) {
        let egl_display = self.display.as_egl_display();

        // Make context current to delete GL objects.
        if EGL.make_current(egl_display, None, None, Some(self.context)).is_ok() {
            // SAFETY: The EGL context was successfully made current on the current thread,
            // so it is safe to issue GL object deletion commands.
            unsafe {
                gl::DeleteFramebuffers(1, &self.offscreen_fbo);
                gl::DeleteRenderbuffers(1, &self.color_rb);
                gl::DeleteRenderbuffers(1, &self.depth_stencil_rb);
            }
        }

        match EGL.make_current(egl_display, None, None, None) {
            Ok(()) => {}
            Err(error) => error!("Failed to clear current EGL context, {}", error),
        }
        match EGL.destroy_context(egl_display, self.context) {
            Ok(()) => {}
            Err(error) => error!("Failed to destroy EGL Context, {}", error),
        }
    }
}

#[cfg_attr(test, automock)]
impl HarSurfacelessContext {
    /// Initializes a surfaceless GL context and sets up an offscreen multisampled FBO.
    pub fn init(context_id: &HarSurfacelessContextId) -> Result<Self, HarGlError> {
        let display = Display::create_surfaceless()
            // SAFETY: `khronos_egl::DEFAULT_DISPLAY` is a valid EGL native display handle.
            .or_else(|_| unsafe { Display::create_native(khronos_egl::DEFAULT_DISPLAY) })
            .map_err(HarGlError::prefixed_with("Failed to open EGL display"))?;

        let context = create_surfaceless_context(&display)
            .map_err(HarGlError::prefixed_with("Failed to create surfaceless OpenGL ES context"))?;

        EGL.make_current(display.as_egl_display(), None, None, Some(context))
            .map_err(HarGlError::prefixed_with("Failed to make surfaceless context current"))?;

        load_gl_fns();

        let width = context_id.width;
        let height = context_id.height;

        let mut offscreen_fbo = 0;
        let mut color_rb = 0;
        let mut depth_stencil_rb = 0;

        // Create and bind the offscreen FBO with MSAA=4.
        // SAFETY: The context was made current above, so it's safe to call GL commands.
        unsafe {
            gl::GenFramebuffers(1, &mut offscreen_fbo);
            gl::BindFramebuffer(gl::FRAMEBUFFER, offscreen_fbo);

            gl::GenRenderbuffers(1, &mut color_rb);
            gl::BindRenderbuffer(gl::RENDERBUFFER, color_rb);
            gl::RenderbufferStorageMultisample(
                gl::RENDERBUFFER,
                4, // MSAA 4
                gl::RGBA8,
                width as i32,
                height as i32,
            );
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::RENDERBUFFER,
                color_rb,
            );

            gl::GenRenderbuffers(1, &mut depth_stencil_rb);
            gl::BindRenderbuffer(gl::RENDERBUFFER, depth_stencil_rb);
            gl::RenderbufferStorageMultisample(
                gl::RENDERBUFFER,
                4, // MSAA 4
                gl::DEPTH24_STENCIL8,
                width as i32,
                height as i32,
            );
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::DEPTH_ATTACHMENT,
                gl::RENDERBUFFER,
                depth_stencil_rb,
            );
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::STENCIL_ATTACHMENT,
                gl::RENDERBUFFER,
                depth_stencil_rb,
            );

            gl::BindRenderbuffer(gl::RENDERBUFFER, 0);

            let status = gl::CheckFramebufferStatus(gl::FRAMEBUFFER);
            if status != gl::FRAMEBUFFER_COMPLETE {
                gl::DeleteFramebuffers(1, &offscreen_fbo);
                gl::DeleteRenderbuffers(1, &color_rb);
                gl::DeleteRenderbuffers(1, &depth_stencil_rb);
                return Err(HarGlError::new(
                    crate::ErrorKind::Gl,
                    format!("Offscreen framebuffer is incomplete: status 0x{:X}", status),
                ));
            }
        }

        Ok(HarSurfacelessContext {
            width,
            height,
            display,
            context,
            offscreen_fbo,
            color_rb,
            depth_stencil_rb,
        })
    }

    /// Wrapper for init to simplify mocking.
    pub fn init_boxed(
        context_id: &HarSurfacelessContextId,
    ) -> Result<Box<dyn GLContext>, HarGlError> {
        Ok(Box::new(Self::init(context_id)?))
    }
}

// SAFETY: See individual methods for implementation safety notes.
unsafe impl GLContext for HarSurfacelessContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL
    // library function, or null if the requested function isn't found.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        crate::get_gl_proc_address(name)
    }

    /// Attach EGL surfaces (none) and our FBO to the EGL rendering context.
    ///
    /// # Safety
    ///
    /// Callers must make sure that no other thread will access this context
    /// while it is current and in use by the calling thread.
    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        EGL.make_current(self.display.as_egl_display(), None, None, Some(self.context))
            .map_err(|e| GLContextError::Egl(e.to_string()))?;

        // Direct GL draw calls to our offscreen FBO instead of the non-existent default surface.
        // SAFETY: The EGL context has been made current on the calling thread,
        // so it is safe to issue GL framebuffer binding commands.
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.offscreen_fbo);
        }
        Ok(())
    }

    /// Swaps buffers (no-op in surfaceless since there is no display window).
    ///
    /// # Safety
    ///
    /// This context must be current on the current thread.
    unsafe fn swap_buffers(&mut self) -> bool {
        // SAFETY: The caller guarantees this context is current on the current thread,
        // so calling GL finish is safe.
        unsafe {
            gl::Finish();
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

impl HarGlContext for HarSurfacelessContext {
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
    gl::CheckFramebufferStatus::load_with(get_gl_proc_address);
    gl::DeleteFramebuffers::load_with(get_gl_proc_address);
    gl::DeleteRenderbuffers::load_with(get_gl_proc_address);
    gl::Finish::load_with(get_gl_proc_address);
    gl::FramebufferRenderbuffer::load_with(get_gl_proc_address);
    gl::GenFramebuffers::load_with(get_gl_proc_address);
    gl::GenRenderbuffers::load_with(get_gl_proc_address);
    gl::RenderbufferStorageMultisample::load_with(get_gl_proc_address);
    gl::Viewport::load_with(get_gl_proc_address);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surfaceless_init_test() -> Result<(), HarGlError> {
        let context_id = HarSurfacelessContextId {
            unique_id: Some(String::from("test-surfaceless")),
            width: 256,
            height: 256,
        };
        let context = HarSurfacelessContext::init(&context_id)?;
        assert_eq!(context.width(), 256);
        assert_eq!(context.height(), 256);
        assert_ne!(context.offscreen_fbo, 0);
        Ok(())
    }
}
