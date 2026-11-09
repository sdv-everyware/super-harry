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

use std::collections::VecDeque;
use std::sync::Arc;

use gl::types::GLuint;

use crate::egl::display::Display;
use crate::egl::error::gl_check_error;
use crate::ErrorKind;
use crate::HarGlError;
use crate::EGL;
use crate::GLEXT;

/// An OpenGL ES rendering surface consisting of a texture object and an EGLImage.
///
/// The image data from a LocalSurface can be transferred by creating a SharedSurface, which
/// transfers ownership of the EGLImage to a SharedSurface.  This SharedSurface can be passed to
/// another thread, where it can be converted back to a LocalSurface
#[derive(Hash, Eq, PartialEq)]
pub struct LocalSurface {
    texture: GLuint,
    image: Option<khronos_egl::Image>,
}

impl LocalSurface {
    /// Binds this surface to the given OpenGL ES framebuffer object for rendering.
    ///
    /// # Safety
    ///
    /// Requires a valid context to be current on the calling thread.
    pub unsafe fn bind_to_fb(&self, fbo: GLuint) -> Result<(), HarGlError> {
        // SAFETY: The caller ensures that a valid OpenGL ES context is current on the
        // calling thread.
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl_check_error()?;

            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                self.texture,
                0,
            );
            gl_check_error()?;
        }
        Ok(())
    }
}

/// An rendering surface that can be shared among rendering contexts.
///
/// The contents of the surface can be sent to other contexts, but any given context must import
/// it by providing a texture object to target with the underlying EGLImage.
#[derive(Debug, Hash, Eq, PartialEq)]
pub struct SharedSurface {
    image: khronos_egl::Image,
    width: usize,
    height: usize,
}

impl SharedSurface {
    /// Returns the width of this surface.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Returns the height of this surface.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Associates the EGLImage for this surface with the texture that is currently bound as
    /// the TEXTURE_2D target of the current OpenGL ES context.
    ///
    /// # Safety
    ///
    /// Requires a valid context to be current on the calling thread.
    pub unsafe fn bind_to_current_texture(&self) -> Result<(), HarGlError> {
        // SAFETY: The caller ensures that a valid OpenGL ES context is current on the
        // calling thread.
        unsafe {
            GLEXT.egl_image_target_texture_2d_oes(gl::TEXTURE_2D, self.image);
            gl_check_error()?;
        }
        Ok(())
    }
}

impl Default for SharedSurface {
    fn default() -> Self {
        // SAFETY: This is the default EGLImage, which points to no image at all.
        let no_image = unsafe { khronos_egl::Image::from_ptr(khronos_egl::NO_IMAGE) };
        SharedSurface { image: no_image, width: 0, height: 0 }
    }
}

// # Safety: EGLImages are not thread-specific and are safe to use across threads.
unsafe impl Send for SharedSurface {}

/// A pool of OpenGL ES rendering surfaces that can be shared among rendering contexts.
pub struct SurfacePool {
    /// EGL Display used to create and manage shared surfaces.
    display: Arc<Display>,

    /// Queue of surfaces available to be used for rendering.
    surface_queue: VecDeque<LocalSurface>,

    /// Surfaces that are currently shared to other threads.
    shared_local_surfaces: VecDeque<LocalSurface>,

    /// Requested width of each surface.
    width: usize,

    /// Requested height of each surface.
    height: usize,
}

impl SurfacePool {
    /// Creates a new SurfacePool with the given number of surfaces at the given dimensions.
    pub fn new(
        display: Arc<Display>,
        context: &khronos_egl::Context,
        width: usize,
        height: usize,
        count: usize,
    ) -> Result<SurfacePool, HarGlError> {
        let mut pool = SurfacePool {
            display,
            surface_queue: VecDeque::new(),
            shared_local_surfaces: VecDeque::new(),
            width,
            height,
        };
        pool.create_surfaces(context, width, height, count)?;
        Ok(pool)
    }

    /// Creates `count` surfaces of size `width` x `height` identified by `tag`.
    ///
    /// The surfaces will be generated and placed in the internal surface queue.
    fn create_surfaces(
        &mut self,
        context: &khronos_egl::Context,
        width: usize,
        height: usize,
        count: usize,
    ) -> Result<(), HarGlError> {
        EGL.make_current(self.display.as_egl_display(), None, None, Some(*context))?;

        log::trace!("display: {:?}", self.display.as_egl_display());
        log::trace!("context: {:?}", context);

        // Create a set of GL texture objects.
        let mut textures: Vec<GLuint> = vec![0; count];

        // # Safety: The context is made current above.
        unsafe {
            gl::GenTextures(count as i32, textures.as_mut_ptr());
            gl_check_error()?;
            log::trace!("textures: {:?}", textures);
        }

        for texture in textures.iter().take(count) {
            let image: khronos_egl::Image;

            // # Safety: The context is made current and `count` texture objects
            // were generated above.
            unsafe {
                log::trace!("Binding texture {:?} to GL_TEXTURE_2D", texture);
                gl::BindTexture(gl::TEXTURE_2D, *texture);
                gl_check_error()?;

                // Clear texture memory.
                log::trace!("Clearing texture {:?}", texture);
                gl::TexImage2D(
                    gl::TEXTURE_2D,
                    0,
                    gl::RGBA8 as i32,
                    width as i32,
                    height as i32,
                    0,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    std::ptr::null(),
                );
                gl_check_error()?;

                // Set to no wrapping and no filtering, as we're just using this texture as a
                // framebuffer.
                log::trace!("Setting params for texture {:?}", texture);
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
                gl_check_error()?;
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
                gl_check_error()?;
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
                gl_check_error()?;
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
                gl_check_error()?;

                // Create an EGLImage to enable sharing of the texture with other contexts.
                let buffer =
                    khronos_egl::ClientBuffer::from_ptr(*texture as khronos_egl::EGLClientBuffer);
                image = EGL
                    .create_image(
                        self.display.as_egl_display(),
                        *context,
                        khronos_egl::GL_TEXTURE_2D as khronos_egl::Enum,
                        buffer,
                        &[khronos_egl::ATTRIB_NONE],
                    )
                    .map_err(HarGlError::prefixed_with(
                        "Failed to create EGL image from texture",
                    ))?;
                log::debug!("Created EGLImage {:?} for texture {:?}", image, texture);
            }

            log::trace!("Queueing surface for texture {:?}", texture);
            self.surface_queue.push_back(LocalSurface { texture: *texture, image: Some(image) });
        }
        Ok(())
    }

    /// Indicates whether there is an available surface in the pool.
    pub fn has_available_surface(&self) -> bool {
        !self.surface_queue.is_empty()
    }

    /// Fetches the next surface from the pool.
    ///
    /// Returns None if the pool is empty.
    pub fn get_surface(&mut self) -> Option<LocalSurface> {
        self.surface_queue.pop_front()
    }

    /// Converts the given LocalSurface into a SharedSurface for sharing across threads.
    pub fn share_surface(&mut self, mut local_surface: LocalSurface) -> SharedSurface {
        let image =
            local_surface.image.take().expect("Tried to share surface that's already shared");

        let shared_surface = SharedSurface { image, width: self.width, height: self.height };
        self.shared_local_surfaces.push_back(local_surface);

        shared_surface
    }

    /// Reclaims a previously shared surface as a local surface.
    ///
    /// # Safety
    ///
    /// Requires that the OpenGL ES context that generated this pool's internal
    /// surfaces is current on this thread.
    pub unsafe fn unshare_surface(
        &mut self,
        shared_surface: SharedSurface,
    ) -> Result<(), HarGlError> {
        if let Some(mut local_surface) = self.shared_local_surfaces.pop_front() {
            // SAFETY: The caller ensures that a valid OpenGL ES context is current on the
            // calling thread.
            unsafe {
                gl::BindTexture(gl::TEXTURE_2D, local_surface.texture);
                GLEXT.egl_image_target_texture_2d_oes(gl::TEXTURE_2D, shared_surface.image);
            }

            // SAFETY: The caller ensures that a valid OpenGL ES context is current on the
            // calling thread.
            match unsafe { gl_check_error() } {
                Ok(_) => {
                    // Reclaim the EGLImage from the shared surface.
                    local_surface.image = Some(shared_surface.image);

                    // Return the surface to the pool for later use.
                    self.surface_queue.push_back(local_surface);
                    return Ok(());
                }
                Err(e) => {
                    // Failed to reclaim the surface, leave it in the shared queue.
                    self.shared_local_surfaces.push_front(local_surface);
                    return Err(e)
                        .map_err(HarGlError::prefixed_with("Failed to reclaim shared surface"));
                }
            };
        }
        Err(HarGlError::new(ErrorKind::Unknown, "No shared surfaces available to reclaim"))
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::egl::error::gl_check_error;
    use crate::egl::test_utils::setup;

    const WIDTH: usize = 640;
    const HEIGHT: usize = 480;

    // The following tests require a graphical environment and will fail with segmentation faults
    #[test]
    pub fn surface_pool_creates_surfaces() {
        let mut egl_context = setup();
        let pool = SurfacePool::new(egl_context.display(), egl_context.context(), WIDTH, HEIGHT, 3)
            .expect("Failed to create SurfacePool");
        assert_eq!(pool.surface_queue.len(), 3);
    }

    #[test]
    pub fn surface_pool_surfaces_are_valid() {
        let mut egl_context = setup();
        let mut pool =
            SurfacePool::new(egl_context.display(), egl_context.context(), WIDTH, HEIGHT, 3)
                .expect("Failed to create SurfacePool");
        let surface = pool.get_surface().expect("Failed to get a surface from the pool.");

        assert_eq!(pool.surface_queue.len(), 2);
        assert_ne!(surface.texture, 0);
        assert_ne!(surface.image, None);
        assert!(!surface.image.unwrap().as_ptr().is_null());
    }

    #[test]
    pub fn local_surface_binds_to_framebuffer() -> Result<(), HarGlError> {
        let mut egl_context = setup();
        let mut pool =
            SurfacePool::new(egl_context.display(), egl_context.context(), WIDTH, HEIGHT, 3)
                .expect("Failed to create SurfacePool");
        let surface = pool.get_surface().expect("Failed to get surface from pool");

        // # Safety: The setup() function creates the GL context and makes it
        unsafe {
            let mut fbo: GLuint = 0;
            gl::GenFramebuffers(1, &mut fbo);
            gl_check_error()?;
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl_check_error()?;

            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                gl::NONE,
                0,
            );

            assert_ne!(gl::CheckFramebufferStatus(gl::FRAMEBUFFER), gl::FRAMEBUFFER_COMPLETE);
            surface.bind_to_fb(fbo)?;
            assert_eq!(gl::CheckFramebufferStatus(gl::FRAMEBUFFER), gl::FRAMEBUFFER_COMPLETE);
        }
        Ok(())
    }

    #[test]
    pub fn surface_pool_shares_surfaces() {
        let mut egl_context = setup();
        let mut pool =
            SurfacePool::new(egl_context.display(), egl_context.context(), WIDTH, HEIGHT, 3)
                .expect("Failed to create SurfacePool");
        let surface = pool.get_surface().expect("Failed to get surface from pool");

        let shared_surface = pool.share_surface(surface);
        assert_eq!(pool.shared_local_surfaces.len(), 1);
        assert_ne!(pool.shared_local_surfaces[0].texture, 0);
        assert_eq!(pool.shared_local_surfaces[0].image, None);
        assert!(!shared_surface.image.as_ptr().is_null());
    }

    #[test]
    pub fn unshare_surface_reclaims_prior_shared_surface() {
        let mut egl_context = setup();
        let mut pool =
            SurfacePool::new(egl_context.display(), egl_context.context(), WIDTH, HEIGHT, 3)
                .expect("Failed to create SurfacePool");

        // Grab a surface and remember the texture and image handles.
        let surface = pool.get_surface().expect("Failed to get surface from pool");
        let local_tex = surface.texture;
        let local_img = surface.image.unwrap();

        // Share the surface, then unshare it.
        let shared_surface = pool.share_surface(surface);

        // Safety: The GL context is created and made current in setup(), so it's safe to
        // unshare the surface here.
        unsafe {
            pool.unshare_surface(shared_surface).expect("Failed to unshare shared surface");
        }

        // The surface at the back of the queue should be exactly the same as the original
        // local surface.
        let local_surface = pool.surface_queue.back().unwrap();
        assert_eq!(local_tex, local_surface.texture);
        assert_eq!(local_img, local_surface.image.unwrap());
    }
}
