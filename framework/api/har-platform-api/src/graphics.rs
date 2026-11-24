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

//! Graphics abstractions for the HAR platform API.

use crate::error::Error;
use crate::looper::HarGlDisplay;
use crate::resource_manager::ResourceManager;
use dc_bundle::design_compose_definition::DesignComposeDefinition;
use display_list::DisplayListEntry;
use external_image::ExternalImage;
use har_types::color_format::ColorFormat;
use har_types::resources::ResourceManagerMessage;
use std::collections::HashSet;
use std::sync::Arc;

/// A trait representing an OpenGL context.
///
/// This trait abstracts the operations needed to interact with an OpenGL
/// context, such as resolving symbols, making the context current, and
/// swapping buffers.
///
/// # Safety
///
/// Implementations of this trait must follow the "implementation safety"
/// requirements documented for each method.
pub unsafe trait GLContext {
    /// Resolves an OpenGL symbol by its name.
    ///
    /// Returns a raw pointer to the function or symbol if found.
    ///
    /// # Implementation Safety
    ///
    /// Implementors must ensure that the returned pointer (if not null) is a valid pointer
    /// to an OpenGL library function that corresponds to the provided function name.  The
    /// pointer must remain valid for the lifetime of the context.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void;

    /// Makes the OpenGL context current on the calling thread.
    /// This is optional as not all downstream context types require explicit activation.
    ///
    /// # Safety
    ///
    /// The caller must ensure that this context will not be in use by another
    /// thread while it is current on the calling thread.
    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        Ok(())
    }

    /// Swaps the front and back buffers of the OpenGL context, typically to display the
    /// rendered frame.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn swap_buffers(&mut self) -> bool;

    /// Returns the EGLDisplay handle associated with this context, if applicable.
    ///
    /// # Implementation Safety
    ///
    /// Implementors must ensure that the returned HarGlDisplay is a valid EGL Display
    /// pointer that will be valid for the lifetime of the context.
    fn get_egl_display(&self) -> Option<HarGlDisplay>;

    /// The size in pixels of what the context draws into, if the context knows it. It may
    /// differ from the size a looper asked for: a display mode, or a compositor that chose
    /// the size.
    fn size(&self) -> Option<(u32, u32)> {
        None
    }

    /// Returns true if the framebuffer the context draws into still holds the last frame
    /// after `swap_buffers`. A renderer may then draw only the part of a frame that changed:
    /// it copies that part into the framebuffer and leaves the rest as it is.
    ///
    /// # Implementation Safety
    ///
    /// An implementation that returns true guarantees that the framebuffer bound while a
    /// frame is drawn is the same object for every frame, that `swap_buffers` leaves its
    /// content as it is, and that it can be the target of a blit (it is not multisampled).
    /// Returning true without that leaves old pixels on the screen.
    fn keeps_frame(&self) -> bool {
        false
    }
}

/// Represents an error that can occur within an `GLContext`.
#[derive(Debug, thiserror::Error)]
pub enum GLContextError {
    /// A generic or uncategorized error.
    #[error("GL Context Error: {0}")]
    Other(String),
    /// An error related to EGL operations.
    #[error("EGL Error: {0}")]
    Egl(String),
    /// An error related to OpenGL operations.
    #[error("OpenGL Error: {0}")]
    Gl(String),
    /// An error related to IO operations.
    #[error("IO Error: {0}")]
    Io(String),
    /// An error related to buffer management (e.g., GBM).
    #[error("Buffer Management Error: {0}")]
    Buffer(String),
    /// An error related to synchronization primitives.
    #[error("Synchronization Error: {0}")]
    Sync(String),
    /// An error indicating something was not found.
    #[error("Not Found: {0}")]
    NotFound(String),
}

impl GLContextError {
    /// Creates a new `GLContextError` with the `Other` variant.
    pub fn new(message: String) -> Self {
        GLContextError::Other(message)
    }
}

/// Identifies and configures a direct rendering context.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Clone, Default)]
pub struct HarDirectRenderingContextId {
    /// The path to the DRM device (e.g. "/dev/dri/card0").
    pub path: String,

    /// The type of the interface for this connector. For valid values, see:
    /// https://docs.rs/drm/0.14.1/drm/control/connector/enum.Interface.html
    #[deprecated(note = "Use edid_hash instead to uniquely identify displays")]
    pub interface_type: Option<u32>,

    /// The identifier for the specific connector.If there are multiple connectors of a given
    /// interface type, they will have different ids. Note that interface_id is not necessarily
    /// stable (that is, it's not guaranteed for a particular connector's interface_id to be the
    /// same across reboots or power cycles). Still, this is currently the only way to disambiguate
    /// between two (or more) displays if they have the same interface type and native resolution.
    #[deprecated(note = "Use edid_hash instead to uniquely identify displays")]
    pub interface_id: Option<u32>,

    /// The EDID hash of the connector. This is a unique and stable identifier for
    /// a specific physical display. Use this instead of interface_id/interface_type.
    pub edid_hash: Option<u64>,

    /// The Z order to use for this context. If set, the context will set a specific z position
    /// for the compositing plane used to render this context. Requires the implementation to
    /// have support for display composition control.
    pub z_order: Option<u32>,

    /// The desired width of this context. This will be used to match a connector by checking
    /// its preferred (native) video mode.
    pub width: Option<u32>,

    /// The desired height of this context. This will be used to match a connector by checking
    /// its preferred (native) video mode.
    pub height: Option<u32>,

    /// The number of samples to use for multisample anti-aliasing (MSAA).
    pub samples: Option<u32>,

    /// Whether to use an intermediate buffer for multisample anti-aliasing (MSAA) resolution.
    /// Enable this if copying the MSAA buffer directly to the hardware framebuffer doesn't
    /// work properly.
    pub use_msaa_resolve_buffer: bool,

    /// Forces the connector selection to only use connectors with a given size.
    pub use_exact_size: bool,

    /// Forces the connector selection to only use connectors with a a "PREFERRED" DRM Mode.
    pub use_preferred_mode: bool,

    /// The color format to use for the GBM Buffer Object creation
    pub color_format: Option<ColorFormat>,
}

/// Unique identifier for a HarPbufferSurfaceContext.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Clone)]
pub struct HarPbufferSurfaceContextId {
    /// Optional unique id, which can be used if more than one context should exist in parallel.
    pub unique_id: Option<String>,
    /// Width of the pbuffer surface.
    pub width: u32,
    /// Height of the pbuffer surface.
    pub height: u32,
}

/// Identifies a Wayland surface context: the process is a client of a HAR master, which shows
/// what the context draws in the document node with the tag `tag` (the `har_zone` protocol).
/// The client renders on a render node into buffers it shares with the master; it opens no
/// display of its own.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Clone)]
pub struct HarWaylandSurfaceContextId {
    /// The master's Wayland socket. `None`: `$WAYLAND_DISPLAY`.
    pub socket: Option<String>,
    /// Tag of the master's node that shows the surface, such as "#zone/camera".
    pub tag: String,
    /// The DRM render node the buffers are allocated on, such as "/dev/dri/renderD128".
    pub render_node: String,
    /// Width in pixels asked for. The master may configure another size (`GLContext::size`).
    pub width: u32,
    /// Height in pixels asked for.
    pub height: u32,
}

/// A factory for creating `GLContext` instances.
pub trait GlContextFactory {
    /// Creates a new pbuffer-based GL context.
    fn create_pbuffer_context(
        &self,
        pbuffer_context_id: &HarPbufferSurfaceContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError>;

    /// Creates a new direct rendering GL context.
    fn create_direct_rendering_context(
        &self,
        context_id: &HarDirectRenderingContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError>;

    /// Creates a GL context that presents into a zone of a HAR master over Wayland. A factory
    /// without Wayland surfaces returns `GLContextError::NotFound`.
    fn create_wayland_surface_context(
        &self,
        context_id: &HarWaylandSurfaceContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError> {
        Err(GLContextError::NotFound(format!("No Wayland surface contexts for {:?}", context_id)))
    }
}

/// Font description metadata
/// Used by client code to load Fonts into the renderer.
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct FontInfo {
    /// The family name of the font (e.g., "Roboto", "Open Sans").
    pub family: String,
    /// The weight of the font (e.g., 400 for normal, 700 for bold).
    pub weight: u16,
    /// The size of the font in points.
    pub size_points: u32,
}

impl FontInfo {
    /// Creates a new `FontInfo` with a default size.
    pub fn new(family: &str, weight: u16) -> FontInfo {
        FontInfo { family: family.into(), weight, size_points: 24 }
    }
}

/// Rotation of the display
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum DisplayRotation {
    /// Clockwise 0 degrees (no rotation).
    #[default]
    CW0,
    /// Clockwise 90 degrees.
    CW90,
    /// Clockwise 180 degrees.
    CW180,
    /// Clockwise 270 degrees.
    CW270,
}

/// Trait abstracting the rendering engine.
pub trait Renderer {
    /// Load all images used by a serialized design doc into the renderer.
    fn load_images(
        &mut self,
        doc: &DesignComposeDefinition,
        image_keys: Option<HashSet<String>>,
    ) -> Result<(), Error>;

    /// Load a font into the renderer.
    ///
    /// # Safety
    ///
    /// The provided Font data must be a valid TrueType font, or OpenType font or font collection.
    unsafe fn load_font(&mut self, fonts: Vec<FontInfo>, data: &'static [u8]) -> Result<(), Error>;

    /// Returns a set of already loaded fonts.
    fn loaded_fonts(&self) -> Result<HashSet<FontInfo>, Error>;

    /// Renders a DisplayList.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn render(&mut self, display_list: &[DisplayListEntry]);

    /// Sets the display rotation for the renderer.
    fn set_display_rotation(&mut self, rotation: DisplayRotation);

    /// Sets the size and DPI of the rendering surface.
    ///
    /// # Safety
    ///
    /// This Renderer's OpenGL context must be current on the calling thread when
    /// this function is called.
    unsafe fn set_size(&mut self, width: u32, height: u32, dpi: f32);

    /// Returns the renderer's current DPI setting.
    fn get_current_dpi(&self) -> f32;

    /// Enables or disables screenshot capture.
    fn set_screenshots(&mut self, do_screenshots: bool);

    /// Load additional images into the renderer at run time.
    /// Used for runtime loading of images.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current when this method is called.
    unsafe fn load_additional_images(
        &mut self,
        display_list: &[DisplayListEntry],
    ) -> Result<(), Error>;

    /// Load a purely external image into Impeller.
    fn load_external_image(&mut self, external_image: Arc<dyn ExternalImage>) -> Result<(), Error>;

    /// Make our GL context on this thread.
    ///
    /// # Safety
    ///
    /// Callers must ensure that the Renderer's context will not be used by
    /// another thread while it is current on the calling thread.
    unsafe fn make_current(&mut self) -> Result<(), Error>;

    /// Replaces the exiting resource manager with a new instance, returning the old.
    fn replace_raw_image_storage(&mut self, raw_image_storage: ResourceManager) -> ResourceManager;

    /// Handles a message from the resource manager.
    ///
    /// This function processes messages such as loading new resources or updating
    /// existing ones. It checks if the message results in a dirty resource (i.e.,
    /// a resource that needs to be re-uploaded to the GPU) and, if so, marks the
    /// corresponding image key as dirty.
    fn handle_resource_manager_message(&mut self, message: ResourceManagerMessage);
}

/// Screenshot Data
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Screenshot {
    /// The raw pixel data of the screenshot, typically in RGBA format.
    pub bytes: Vec<u8>,
    /// The width of the screenshot in pixels.
    pub width: usize,
    /// The height of the screenshot in pixels.
    pub height: usize,
}

/// A trait for taking screenshots of a rendered frame.
pub trait TakeScreenshot {
    /// Extract a screenshot of the last render.
    ///
    /// Requires the `set_screenshots` method to be called before render.
    ///
    /// # Errors
    ///
    /// Returns an error if no screenshot is available.
    fn screenshot(&mut self) -> Result<Screenshot, Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_font_info_new() {
        let f = FontInfo::new("Roboto", 400);
        assert_eq!(f.family, "Roboto");
        assert_eq!(f.weight, 400);
        assert_eq!(f.size_points, 24);
    }

    #[test]
    fn test_gl_context_error_new() {
        let e = GLContextError::new("foo".to_string());
        assert!(matches!(&e, GLContextError::Other(s) if s == "foo"));
        assert_eq!(e.to_string(), "GL Context Error: foo");
    }

    #[test]
    fn test_gl_context_error_formatting() {
        assert_eq!(GLContextError::Egl("err".to_string()).to_string(), "EGL Error: err");
        assert_eq!(GLContextError::Gl("err".to_string()).to_string(), "OpenGL Error: err");
        assert_eq!(GLContextError::Io("err".to_string()).to_string(), "IO Error: err");
        assert_eq!(
            GLContextError::Buffer("err".to_string()).to_string(),
            "Buffer Management Error: err"
        );
        assert_eq!(
            GLContextError::Sync("err".to_string()).to_string(),
            "Synchronization Error: err"
        );
        assert_eq!(GLContextError::NotFound("err".to_string()).to_string(), "Not Found: err");
    }
}
