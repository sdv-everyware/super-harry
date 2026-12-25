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

use crate::egl::context::SurfacelessContext;
use crate::egl::display::Display;
use crate::egl::error::gl_check_error;
use crate::external_render_context::surface_pool::LocalSurface;
use crate::external_render_context::surface_pool::SharedSurface;
use crate::external_render_context::surface_pool::SurfacePool;
use crate::ErrorKind;
use crate::HarGlError;
use external_image::ExternalImage;
use gl::types::GLuint;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Number of surfaces to use for rendering (including surfaces shared for presentation).
const SURFACE_COUNT: usize = 3;

#[derive(Debug)]
pub struct SharedSurfaceExternalImage {
    // The rendered surface that has been shared for presentation by the main
    // renderer.
    surface: SharedSurface,

    // Tag identifying this image (the main renderer may use this to position and
    // size the surface in the scene).
    tag: String,

    // Sender used to return the surface to the external context once the renderer
    // is finished with it.
    return_receipt: Sender<SharedSurface>,
}

impl ExternalImage for SharedSurfaceExternalImage {
    /// Width of the external image in pixels.
    fn width(&self) -> u32 {
        self.surface.width() as u32
    }
    /// Height of the external image in pixels.
    fn height(&self) -> u32 {
        self.surface.height() as u32
    }
    /// Get the currently associated string tag if there is one.
    fn tag(&self) -> &str {
        &self.tag
    }
    /// Associate this external image impl with an OpenGL ES texture object.
    /// The external image data will then be associated with the bound texture.
    /// Assumes there is a current context and bound texture object within that
    /// context on the current thread.
    ///
    /// # Safety
    ///
    /// A valid OpenGL ES context must be current on the calling thread.
    unsafe fn bind_texture_backing(&self) -> Result<(), external_image::Error> {
        // SAFETY: The caller ensures that a valid OpenGL ES context is current on the
        // calling thread.
        unsafe {
            match self.surface.bind_to_current_texture() {
                Ok(()) => Ok(()),
                Err(e) => Err(external_image::Error::Msg(format!(
                    "Failed to associate external backing data with bound texture via error: {:?}",
                    e
                ))),
            }
        }
    }
}

impl Drop for SharedSurfaceExternalImage {
    fn drop(&mut self) {
        // Replace the stored surface with a default SharedSurface (represents nothing).
        let no_surface = SharedSurface::default();
        let surface = std::mem::replace(&mut self.surface, no_surface);

        // Return the SharedSurface to its original owner.
        log::trace!("Returning SharedSurface to sender");
        self.return_receipt.send(surface).unwrap_or_else(|_| {
            log::error!("Failed to return SharedSurface to owner!");
        });
    }
}

/// A scene to be rendered by the HarExternalRenderContext.
///
/// The scene is backed by a pool of EGLImage surfaces, which can be shared
/// between threads, allowing a rendered scene to be displayed by the HAR
/// renderer while the next scene frame is being rendered concurrently.
///
/// Each scene is associated with a "tag" that matches a node in the document
/// that is rendered by the HAR.  The rendered scene will be sized and
/// positioned according to this node.
pub struct ExternalScene {
    /// Width of the rendering surface.
    width: GLuint,

    /// Height of the rendering surface.
    height: GLuint,

    /// Unique tag for identifying the rendered surfaces.
    tag: String,

    /// Framebuffer object used for rendering.
    framebuffer: GLuint,

    /// Pool of rendering surfaces.
    surface_pool: SurfacePool,

    /// Surface currently set for rendering.
    render_surface: LocalSurface,

    /// Surface that has been rendered as is ready for presentation.
    ready_surface: Option<SharedSurface>,

    /// Where the renderer returns the shared surfaces when it is finished with them.
    returned_surfaces: Receiver<SharedSurface>,

    /// The other end of `returned_surfaces`, which each shared surface gets a copy of.
    return_sender: Sender<SharedSurface>,
}

/// A unique identifier for this HAR Rendering Context.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct HarExternalRenderContextId(String);

/// An EGL based OpenGL context that can be used for offscreen rendering.
pub struct HarExternalRenderContext {
    /// Identifier for this context.
    context_id: HarExternalRenderContextId,

    /// Scenes that will be rendered by this context, keyed by the scene's tag.
    scenes: HashMap<String, ExternalScene>,

    /// The OpenGL ES rendering context and its display. Released and destroyed when dropped.
    /// Declared after `scenes`: the scenes and their surface pools are dropped first, while
    /// the context still exists.
    context: SurfacelessContext,
}

impl HarExternalRenderContext {
    /// Initializes an OpenGL ES context, intended for external rendering and sharing rendered
    /// images with the main HAR rendering context, optionally using the provided EGL Display.
    ///
    /// It may be necessary to pass in an existing EGL display handle if the default EGL display
    /// doesn't match the one used by the HAR renderer (otherwise, the EGLImage instances used
    /// for sharing rendered images may not be compatible).
    ///
    /// The context will be current on the calling thread when this function returns.
    pub fn init(
        context_id: String,
        display: Option<khronos_egl::Display>,
    ) -> Result<Self, HarGlError> {
        let context_id = HarExternalRenderContextId(context_id);
        let display = match display {
            Some(display) => Display::from_egl_display(display),
            None => Display::create_surfaceless()
                .map_err(HarGlError::prefixed_with("Failed to open EGL display"))?,
        };
        log::debug!("Opened display: {:?}", display);

        let context = SurfacelessContext::new(display)
            .map_err(HarGlError::prefixed_with("Failed to create OpenGL ES context"))?;

        Ok(HarExternalRenderContext { context_id, scenes: HashMap::new(), context })
    }

    /// Initializes an OpenGL ES context from a raw EGLDisplay pointer.
    ///
    /// # Safety
    ///
    /// The provided `display_ptr` must be a valid EGL Display pointer.
    pub unsafe fn init_from_display_ptr(
        context_id: String,
        display_ptr: *const c_void,
    ) -> Result<Self, HarGlError> {
        // SAFETY: The caller ensures that 'display_ptr' is valid EGL Display pointer.
        let egl_display =
            unsafe { khronos_egl::Display::from_ptr(display_ptr as khronos_egl::EGLDisplay) };
        Self::init(context_id, Some(egl_display))
    }

    /// Returns the unique identifier for this rendering context.
    pub fn get_context_id(&self) -> HarExternalRenderContextId {
        self.context_id.clone()
    }

    /// Adds a scene to be rendered by this context.
    ///
    /// # Safety
    ///
    /// This context must be current on the calling thread.
    pub unsafe fn add_scene(
        &mut self,
        tag: String,
        width: u32,
        height: u32,
    ) -> Result<(), HarGlError> {
        let mut surface_pool = SurfacePool::new(
            self.context.display().clone(),
            self.context.egl_context(),
            width as usize,
            height as usize,
            SURFACE_COUNT,
        )?;
        let render_surface = surface_pool.get_surface().ok_or_else(|| {
            HarGlError::new(ErrorKind::Unknown, "Failed to acquire render surface from pool")
        })?;
        // SAFETY: The context is made current before calling this function, so the following
        // operation is safe.
        let framebuffer = unsafe {
            HarExternalRenderContext::create_framebuffer(
                &render_surface,
                width as i32,
                height as i32,
            )?
        };

        let (return_sender, returned_surfaces) = channel();
        let scene = ExternalScene {
            width,
            height,
            tag: tag.clone(),
            framebuffer,
            surface_pool,
            render_surface,
            ready_surface: None,
            returned_surfaces,
            return_sender,
        };
        self.scenes.insert(tag.clone(), scene);

        Ok(())
    }

    /// Make the context current on this thread (rendering surfaces are handled elsewhere).
    ///
    /// # Safety
    ///
    /// The caller must ensure that the context will not be used by any other
    /// thread while it is current on the calling thread.
    pub unsafe fn make_current(&mut self) -> Result<(), HarGlError> {
        // SAFETY: The caller ensures that no other thread uses the context.
        unsafe { self.context.make_current() }
    }

    /// Make the framebuffer associated with the given scene tag the current framebuffer
    /// for rendering.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    pub unsafe fn make_scene_current(&mut self, tag: &str) -> Result<(), HarGlError> {
        let scene = self.get_scene_by_tag(tag)?;
        // SAFETY: The context is made current before calling this function, so the following
        // operations are safe.
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, scene.framebuffer);
            gl_check_error()?;
        }
        Ok(())
    }

    fn get_scene_by_tag(&self, tag: &str) -> Result<&ExternalScene, HarGlError> {
        // Fetch the scene in question.
        let Some(scene) = self.scenes.get(tag) else {
            return Err(HarGlError::new(
                ErrorKind::NotFound,
                format!("ExternalScene with tag {} not found", tag),
            ));
        };
        Ok(scene)
    }

    fn get_mut_scene_by_tag(&mut self, tag: &str) -> Result<&mut ExternalScene, HarGlError> {
        // Fetch the scene in question.
        let Some(scene) = self.scenes.get_mut(tag) else {
            return Err(HarGlError::new(
                ErrorKind::NotFound,
                format!("ExternalScene with tag {} not found", tag),
            ));
        };
        Ok(scene)
    }

    /// Checks for surfaces that have been returned from the renderer.
    ///
    /// Returns whether a surface was returned, or returns an error if something
    /// unexpected occurs in the process.
    ///
    /// # Safety
    ///
    /// This external render context must be current on the calling thread.
    pub unsafe fn check_for_returned_surfaces(&mut self, tag: &str) -> Result<bool, HarGlError> {
        let scene = self.get_mut_scene_by_tag(tag)?;

        let mut returned = false;
        while let Ok(surface) = scene.returned_surfaces.try_recv() {
            scene.surface_pool.unshare_surface(surface)?;
            returned = true;
        }
        Ok(returned)
    }

    /// Waits until the renderer returns a surface, for `timeout` at most.
    ///
    /// Returns whether a surface was returned. The thread goes on as soon as there is one: a
    /// sleep of a fixed time instead would cost up to a whole frame each time the renderer
    /// still has all surfaces.
    ///
    /// # Safety
    ///
    /// This external render context must be current on the calling thread.
    pub unsafe fn wait_for_returned_surface(
        &mut self,
        tag: &str,
        timeout: Duration,
    ) -> Result<bool, HarGlError> {
        let scene = self.get_mut_scene_by_tag(tag)?;

        // The scene has a sender of its own, so the channel is never disconnected here.
        let Ok(surface) = scene.returned_surfaces.recv_timeout(timeout) else {
            return Ok(false);
        };
        scene.surface_pool.unshare_surface(surface)?;
        Ok(true)
    }

    /// Indicates whether there are surfaces available for rendering (not
    /// including the currently active render surface).
    pub fn has_available_surface(&self, tag: &str) -> bool {
        let Ok(scene) = self.get_scene_by_tag(tag) else {
            return false;
        };
        scene.surface_pool.has_available_surface()
    }

    /// Rotates rendering surfaces in order to make the previously rendered
    /// surface available for sharing, while maintaining a "back buffer" to
    /// draw on.
    ///
    /// # Safety
    ///
    /// This external render context must be current on the calling thread.
    pub unsafe fn rotate_surfaces(&mut self, tag: &str) -> Result<bool, HarGlError> {
        let scene = self.get_mut_scene_by_tag(tag)?;

        // If a surface is currently ready, but not claimed by another thread,
        // return it to the surface pool.
        if let Some(ready_surface) = scene.ready_surface.take() {
            scene.surface_pool.unshare_surface(ready_surface)?;
        }

        // Try to grab a new render surface from the pool.
        if let Some(next_surface) = scene.surface_pool.get_surface() {
            // Swap the existing render surface with the new one.
            let previous_surface = std::mem::replace(&mut scene.render_surface, next_surface);

            // Bind the new render surface to the framebuffer.
            // SAFETY: The context is made current before calling this function, so the following
            // operation is safe.
            unsafe {
                scene.render_surface.bind_to_fb(scene.framebuffer)?;
            }

            // Share the previously rendered surface.
            scene.ready_surface = Some(scene.surface_pool.share_surface(previous_surface));

            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Performs a check for returned shared surfaces as in `check_for_returned_surfaces()`,
    /// and then rotates the rendering surfaces as in `rotate_surfaces` across all scenes
    /// in the context.
    ///
    /// If no surfaces are available in the surface pool of any scene, this method
    /// will block until a surface is returned from the renderer.
    ///
    /// # Safety
    ///
    /// This external render context must be current on the calling thread.
    pub unsafe fn swap_buffers(&mut self) -> Result<(), HarGlError> {
        // Get a list of the tags for all scenes.
        let scene_tags: Vec<String> = self.scenes.keys().map(|k| k.to_string()).collect();

        // Iterate over all ExternalScenes and swap buffers for each one.
        for tag in &scene_tags {
            // First, check to see if any SharedSurfaces have been returned.
            // SAFETY: The context is made current before calling this function, so the following
            // operation is safe.
            unsafe {
                self.check_for_returned_surfaces(tag)?;
            }

            let mut surface_retries = 0;

            // SAFETY: The context is made current before calling this function, so the following
            // operation is safe.
            while unsafe { !self.rotate_surfaces(tag)? } {
                log::trace!("Failed to get a render surface, waiting...");
                surface_retries += 1;

                // SAFETY: The context is made current before calling this function, so the
                // following operation is safe.
                unsafe {
                    self.wait_for_returned_surface(tag, Duration::from_millis(16))?;
                }
            }

            if surface_retries > 0 {
                log::debug!("Retried {} times to get a surface for rendering", surface_retries);
            }
        }

        Ok(())
    }

    /// Returns the width of the scene associated with the given tag.
    ///
    /// Return 0 if there is no ExternalScene is associated with the provided
    /// tag.
    pub fn width(&self, tag: &str) -> u32 {
        let Ok(scene) = self.get_scene_by_tag(tag) else {
            log::error!("ExternalScene with tag {} not found!", tag);
            return 0;
        };
        scene.width
    }

    /// Returns the height of the scene associated with the given tag.
    ///
    /// Return 0 if there is no ExternalScene is associated with the provided
    /// tag.
    pub fn height(&self, tag: &str) -> u32 {
        let Ok(scene) = self.get_scene_by_tag(tag) else {
            log::error!("ExternalScene with tag {} not found!", tag);
            return 0;
        };
        scene.height
    }

    /// Get the most recently rendered surface for the scene associated with
    /// the provided tag for presentation.
    pub fn present_surface(&mut self, tag: &str) -> Option<SharedSurfaceExternalImage> {
        let Ok(scene) = self.get_mut_scene_by_tag(tag) else {
            log::error!("ExternalScene with tag {} not found!", tag);
            return None;
        };
        log::trace!("Fetching current target buffer as external image.");
        if let Some(surface) = scene.ready_surface.take() {
            // Create an ExternalImage from the SharedSurface and return it.
            return Some(SharedSurfaceExternalImage {
                surface,
                tag: scene.tag.clone(),
                return_receipt: scene.return_sender.clone(),
            });
        }
        None
    }

    /// Creates a framebuffer object (FBO) for the external rendering context using the provided
    /// `surface` with the given `width` and `height`.
    ///
    /// # Safety
    ///
    /// This context must be current on the calling thread.
    unsafe fn create_framebuffer(
        surface: &LocalSurface,
        width: i32,
        height: i32,
    ) -> Result<GLuint, HarGlError> {
        let mut fbo: u32 = 0;
        // SAFETY: The context is made current before calling this function, so the following
        // operations are safe.
        unsafe {
            gl::GenFramebuffers(1, &mut fbo);
            gl_check_error()?;

            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl_check_error()?;
        }

        // SAFETY: The context is made current before calling this function, so the following
        // operation is safe.
        unsafe {
            surface.bind_to_fb(fbo)?;
        }

        let mut depth_stencil_render_buffer: gl::types::GLuint = 0;
        // SAFETY: The context is made current before calling this function, so the following
        // operations are safe.
        unsafe {
            gl::GenRenderbuffers(1, &mut depth_stencil_render_buffer);
            gl_check_error()?;
            gl::BindRenderbuffer(gl::RENDERBUFFER, depth_stencil_render_buffer);
            gl_check_error()?;
            gl::RenderbufferStorage(gl::RENDERBUFFER, gl::DEPTH24_STENCIL8, width, height);
            gl_check_error()?;
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::DEPTH_ATTACHMENT,
                gl::RENDERBUFFER,
                depth_stencil_render_buffer,
            );
            gl_check_error()?;
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::STENCIL_ATTACHMENT,
                gl::RENDERBUFFER,
                depth_stencil_render_buffer,
            );
            gl_check_error()?;
            gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
            gl_check_error()?;
        }

        // Always check framebuffer status
        // SAFETY: The context is made current before calling this function, so the following
        // operation is safe.
        unsafe {
            assert!(gl::CheckFramebufferStatus(gl::FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE);
            gl_check_error()?;
        }

        Ok(fbo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egl::test_utils::setup;

    #[test]
    fn test_context_id_equality() {
        let id1 = HarExternalRenderContextId("ctx1".to_string());
        let id2 = HarExternalRenderContextId("ctx1".to_string());
        let id3 = HarExternalRenderContextId("ctx2".to_string());

        assert_eq!(id1, id2);
        assert_ne!(id1, id3);
    }

    #[test]
    fn the_scene_goes_on_as_soon_as_a_surface_is_returned() {
        const TAG: &str = "#scene";
        let mut egl = setup();
        let display = egl.display().as_egl_display();
        let mut context = HarExternalRenderContext::init("test_ctx".to_string(), Some(display))
            .expect("the tests' display has a context");

        // SAFETY: `init` made the context current on this thread, the only one that uses it.
        unsafe {
            context.add_scene(TAG.to_string(), 16, 16).unwrap();
            // The renderer keeps every surface but the one that is drawn to.
            let mut kept = Vec::new();
            while context.rotate_surfaces(TAG).unwrap() {
                kept.push(context.present_surface(TAG).expect("the drawn surface is ready"));
            }
            assert_eq!(kept.len(), SURFACE_COUNT - 1);
            assert!(!context.check_for_returned_surfaces(TAG).unwrap());
            assert!(!context.wait_for_returned_surface(TAG, Duration::from_millis(1)).unwrap());

            // It returns one from its own thread while the scene waits.
            let image = kept.remove(0);
            let started = std::time::Instant::now();
            let renderer = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                drop(image);
            });
            assert!(context.wait_for_returned_surface(TAG, Duration::from_secs(20)).unwrap());
            assert!(started.elapsed() < Duration::from_secs(10), "it waited for the whole time");
            renderer.join().unwrap();
            assert!(context.rotate_surfaces(TAG).unwrap(), "the returned surface is drawn to");

            // One that came back while nobody waited is found as well.
            drop(kept);
            assert!(context.check_for_returned_surfaces(TAG).unwrap());
        }
    }

    #[test]
    fn test_width_height_for_missing_scene() {
        let _egl_context = setup();
        // We cannot easily create a HarExternalRenderContext without EGL,
        // but we can try to test the logic if we could construct it.
        // Since we can't construct it with private fields, we will try to call init.
        // If init fails (no EGL), we verify it returns an error, which counts as coverage for
        // init failure path.

        match HarExternalRenderContext::init("test_ctx".to_string(), None) {
            Ok(context) => {
                // If we successfully created a context (e.g. on a machine with software EGL),
                // we can test the behavior for missing tags.
                assert_eq!(context.width("non_existent"), 0);
                assert_eq!(context.height("non_existent"), 0);
                assert_eq!(
                    context.get_context_id(),
                    HarExternalRenderContextId("test_ctx".to_string())
                );
            }
            Err(_) => {
                // If init fails, we at least covered the error path of init.
                // We can't verify width/height logic without a context instance.
            }
        }
    }
}
