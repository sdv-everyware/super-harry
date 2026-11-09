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

use std::sync::Arc;

use crate::egl::context::create_pbuffer_context;
use crate::egl::display::Display;
use crate::get_gl_proc_address;
use crate::har_gl_error::HarGlError;

use crate::HarGlContext;
use crate::EGL;
use gl::types::GLuint;
use har_platform_api::graphics::GLContext;
use har_platform_api::graphics::GLContextError;
use har_platform_api::graphics::HarPbufferSurfaceContextId;
use log::error;

#[cfg(test)]
use mockall::*;

/// A "headless" GLES context which can be used in production (CI)
/// where window systems may not be available.
///
/// This is meant as a simple solution that avoids the
/// use of DRM or GBM.
///
pub struct HarPbufferSurfaceContext {
    width: GLuint,
    height: GLuint,

    // EGL Context.
    display: Arc<Display>,
    context: khronos_egl::Context,
    surface: khronos_egl::Surface,
}

impl Drop for HarPbufferSurfaceContext {
    fn drop(&mut self) {
        let egl_display = self.display.as_egl_display();
        match EGL.make_current(egl_display, None, None, None) {
            Ok(()) => {}
            Err(error) => error!("Failed to clear current EGL context, {}", error),
        }
        match EGL.destroy_surface(egl_display, self.surface) {
            Ok(()) => {}
            Err(error) => error!("Failed to destroy EGL pbuffer surface, {}", error),
        }
        match EGL.destroy_context(egl_display, self.context) {
            Ok(()) => {}
            Err(error) => error!("Failed to destroy EGL Context, {}", error),
        }
    }
}

#[cfg_attr(test, automock)]
impl HarPbufferSurfaceContext {
    /// Initializes a HAR PBuffer based GLES Context.
    /// Uses the default device.
    ///
    pub fn init(context_id: &HarPbufferSurfaceContextId) -> Result<Self, HarGlError> {
        let display = Display::create_surfaceless()
            .map_err(HarGlError::prefixed_with("Failed to open EGL display"))?;

        let (context, surface) =
            create_pbuffer_context(&display, context_id.width as i32, context_id.height as i32)
                .map_err(HarGlError::prefixed_with(
                    "Failed to create OpenGL ES pbuffer context.",
                ))?;

        EGL.make_current(display.as_egl_display(), Some(surface), Some(surface), Some(context))
            .map_err(HarGlError::prefixed_with("Failed to make context current"))?;

        load_gl_fns();

        Ok(HarPbufferSurfaceContext {
            width: context_id.width as GLuint,
            height: context_id.height as GLuint,
            display,
            context,
            surface,
        })
    }

    /// Wrapper for init to simplify mocking.
    pub fn init_boxed(
        context_id: &HarPbufferSurfaceContextId,
    ) -> Result<Box<dyn GLContext>, HarGlError> {
        Ok(Box::new(Self::init(context_id)?))
    }
}

// SAFETY: See implementation safety notes on the individual methods below.
unsafe impl GLContext for HarPbufferSurfaceContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL
    // library function, or null if the requested function isn't found.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        crate::get_gl_proc_address(name)
    }

    /// Attach EGL surfaces to the EGL rendering context.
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

    /// Swaps buffer visible on the "display".
    ///
    /// # Safety
    ///
    /// This context must be current on the current thread.
    unsafe fn swap_buffers(&mut self) -> bool {
        if let Err(e) = EGL.swap_buffers(self.display.as_egl_display(), self.surface) {
            log::error!("Failed to swap buffers: {:?}", e);
            return false;
        }
        true
    }

    // SAFETY: The Display maintained by the context is held in an Arc, which will only be
    // dropped when all contexts relying on that display are also dropped. Hence, the
    // returned HarGlDisplay pointer will be valid for at least as long as this context is valid.
    fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay> {
        Some(har_platform_api::looper::HarGlDisplay::from_ptr(
            self.display.as_egl_display().as_ptr(),
        ))
    }
}

impl HarGlContext for HarPbufferSurfaceContext {
    /// Gets the display width the context is initialized with.
    fn width(&self) -> u32 {
        self.width
    }

    /// Gets the display height the context is initialized with.
    fn height(&self) -> u32 {
        self.height
    }
}

fn load_gl_fns() {
    gl::BindFramebuffer::load_with(get_gl_proc_address);
    gl::BindTexture::load_with(get_gl_proc_address);
    gl::CheckFramebufferStatus::load_with(get_gl_proc_address);
    gl::Finish::load_with(get_gl_proc_address);
    gl::FramebufferTexture2D::load_with(get_gl_proc_address);
    gl::GenFramebuffers::load_with(get_gl_proc_address);
    gl::GenTextures::load_with(get_gl_proc_address);
    gl::Viewport::load_with(get_gl_proc_address);
    gl::GenRenderbuffers::load_with(get_gl_proc_address);
    gl::BindRenderbuffer::load_with(get_gl_proc_address);
    gl::RenderbufferStorage::load_with(get_gl_proc_address);
    gl::FramebufferRenderbuffer::load_with(get_gl_proc_address);
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::egl::test_utils::setup;

    #[test]
    fn surfaceless_test() -> Result<(), HarGlError> {
        let _egl_context = setup();
        // The setup itself tests display creation
        Ok(())
    }

    #[test]
    fn surfaceless_init_test() -> Result<(), HarGlError> {
        let mut egl_context = setup();
        let display = egl_context.display();

        let version = EGL.version();
        log::info!("Using EGL display {:?} with EGL version {:?}", display, version);
        Ok(())
    }

    #[test]
    fn creates_pbuffer_context() -> Result<(), HarGlError> {
        let mut egl_context = setup();
        let display = egl_context.display();
        let (context, surface) = create_pbuffer_context(&display, 640, 480)
            .map_err(HarGlError::prefixed_with("Failed to create pbuffer context"))?;

        assert_ne!(context.as_ptr(), khronos_egl::NO_CONTEXT);
        assert_ne!(surface.as_ptr(), khronos_egl::NO_SURFACE);

        Ok(())
    }
}
