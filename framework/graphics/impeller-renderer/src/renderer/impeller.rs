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

use crate::error::Error;
use crate::renderer::arc::render_arc;
use crate::renderer::debug::DebugActions;
use crate::renderer::image::create_texture;
use crate::renderer::image::create_texture_from_ktx;
use crate::renderer::image::draw_image_texture;
use crate::renderer::image::load_image;
use crate::renderer::image::update_texture;
use crate::renderer::path;
use crate::renderer::path::build_impeller_path;
use crate::renderer::path::render_path;
use crate::renderer::pictures::{
    log_frame_stats, log_raster_stats, on_screen, raster_bounds, raster_budget, raster_bytes, rasters_to_give_up, raster_cache_enabled, raster_dst, raster_size,
    count_drawn_picture, drawn_pictures_frame_done, entry_kind, log_no_raster, log_render_times, scale_and_move, EntriesDrawn, KeptDraw, PictureCache, PictureStep, PictureWalk, RASTER_AFTER_HITS,
};
use std::cell::{Cell, RefCell};
use crate::renderer::rect::render_rect;
use crate::renderer::resources::Image;
use crate::renderer::resources::Resources;
use crate::renderer::rounded_rect::render_rounded_rect;
use crate::renderer::rounded_rect::rounding_radii_from_dc_corner_radius;
use crate::renderer::kept_texts::{KeptTexts, TextRaster, TextRasters};
use crate::renderer::text::style_to_text_style;
use crate::renderer::utils::squoosh_rect_2_impeller;
use crate::renderer::utils::squoosh_transform_2_impeller_rowmatrix4;
use display_list::{ClipRegion, DisplayListAppearance, DisplayListEntry, StyledTextRunRef};
use std::collections::HashSet;

use external_image::ExternalImage;
use har_platform_api::error::Error as HarError;
use har_platform_api::graphics::{
    DisplayRotation, FontInfo, GLContext, Renderer, Screenshot, TakeScreenshot,
};
use impeller::DisplayListBuilder;
use impeller::ImpellerBlendMode;
use impeller::ImpellerClipOperation;
use impeller::ImpellerColor;
use impeller::ImpellerDrawStyle;
use impeller::ImpellerISize;
use impeller::ImpellerMapping;
use impeller::ImpellerPixelFormat;
use impeller::ImpellerRect;
use impeller::ImpellerTextureDescriptor;
use impeller::ImpellerTextureSampling;
use ktx_utils::is_ktx2;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::transform::Transform;
use std::ffi::CStr;
use std::sync::Arc;

use dc_bundle::design_compose_definition::DesignComposeDefinition;
use har_graphics_types::{Resource, ResourceManagerMessage};
use har_platform_api::resource_manager::ResourceManager;
use har_types::resources::ResourceToken;
pub use impeller::Context;
use impeller::Paint;
use std::time::Instant;

const DEFAULT_DPI: f32 = 160.0;

// NOTE: DisplayRotation is now imported from har_platform_api::graphics

/// Manages the Impeller rendering context, surface, and resources.
///
/// This struct is responsible for initializing Impeller, handling window/surface
/// resizing, loading assets (fonts, images), and rendering display lists
/// using an OpenGL backend.
pub struct ImpellerRenderer {
    resources: Resources,
    raw_image_storage: ResourceManager,
    gl_context: Box<dyn GLContext>,
    impeller_context: Option<Context>,
    impeller_surface: Option<impeller::Surface>,
    width: u32,
    height: u32,
    fbo: Option<gl::types::GLint>,
    typography_context: impeller::TypographyContext,
    /// The pictures of the last frame, drawn again while their content is the same.
    pictures: PictureCache<KeptPicture>,
    /// The texts the last frames laid out.
    texts: KeptTexts,
    /// The number of the frame being drawn.
    frame: u64,
    /// The time the frame being drawn spent making rasters, and how many it made.
    raster_time: Cell<std::time::Duration>,
    rasters_made: Cell<u32>,
    dpi: f32,
    display_rotation: DisplayRotation,
    screenshot: Option<Vec<u8>>,
    debug_actions: DebugActions,
    /// The external images that a display plane shows this frame (`ExternalImage::on_plane`):
    /// drawn as transparent holes. A change of the set drops the kept pictures, so that the
    /// ones with such an image are recorded again, with the hole or with the image.
    holes: HashSet<String>,
    /// The images whose texture was updated in place, such as a camera preview. A picture
    /// that draws one gets no raster.
    live_images: HashSet<String>,
}

/// A picture kept from frame to frame: what was recorded for it, and its raster once it was
/// drawn from the cache often enough (`pictures::RASTER_AFTER_HITS`).
struct KeptPicture {
    /// The recording: every shape and text of the picture.
    list: impeller::DisplayList,
    /// What a raster has to cover (`pictures::raster_bounds`). None: no raster for it.
    bounds: Option<Rect>,
    /// The frames that drew the picture from the cache.
    hits: Cell<u32>,
    /// The picture drawn into a texture.
    raster: RefCell<Option<Raster>>,
    /// The frame that drew the picture itself last. A picture inside a kept one that is
    /// drawn as a whole is not drawn itself: its raster stays for when it is, until the
    /// memory is needed for another (`pictures::rasters_to_give_up`).
    last_drawn: Cell<u64>,
}

/// A picture drawn into a texture: one textured rect in place of its shapes and texts.
struct Raster {
    texture: impeller::Texture,
    /// The size of the texture in pixels.
    size: (u32, u32),
    /// The scale the picture was drawn with. Under another scale the raster is made again.
    scale: (f32, f32),
}

/// The largest raster of a text, in bytes: a headline. A larger text is drawn as it is.
const TEXT_RASTER_BYTES: usize = 1024 * 1024;

/// The texts of one entry on the screen, for `KeptTexts`.
struct TextsOnScreen<'r> {
    renderer: &'r ImpellerRenderer,
    /// x scale, y scale, x, y: the entry's coordinates to the screen's. None when they are
    /// more than a scale and a move apart.
    device: Option<(f32, f32, f32, f32)>,
}

/// What the raster of a text at the origin in an area of `size` covers: the area, and
/// glyphs that reach out of their line, by a quarter of its height at most.
fn text_raster_bounds(size: (f32, f32)) -> Rect {
    let margin = (size.1 / 4.0).ceil().clamp(2.0, 32.0);
    let (width, height) = (size.0.ceil() + 2.0 * margin, size.1.ceil() + 2.0 * margin);
    Rect::new(-margin, -margin, width, height)
}

impl TextRasters for TextsOnScreen<'_> {
    fn scale(&self) -> Option<(f32, f32)> {
        self.device.filter(|_| raster_cache_enabled()).map(|(x, y, _, _)| (x, y))
    }

    fn make(&self, list: &impeller::DisplayList, size: (f32, f32)) -> Option<TextRaster> {
        let scale = self.scale()?;
        let bounds = text_raster_bounds(size);
        let screen = (self.renderer.width, self.renderer.height);
        let size = raster_size(&bounds, scale, screen, 0, TEXT_RASTER_BYTES)?;
        let start = std::time::Instant::now();
        // SAFETY: texts are drawn in `render`, where the context of the renderer is current.
        let texture = unsafe { self.renderer.rasterize(list, &bounds, scale, size) };
        self.renderer.raster_time.set(self.renderer.raster_time.get() + start.elapsed());
        self.renderer.rasters_made.set(self.renderer.rasters_made.get() + 1);
        texture.map(|texture| TextRaster { texture, size, scale })
    }

    fn place(&self, raster: &TextRaster, rect: &ImpellerRect) -> ImpellerRect {
        let mut bounds = text_raster_bounds((rect.width, rect.height));
        bounds.x += rect.x;
        bounds.y += rect.y;
        let device = self.device.unwrap_or((raster.scale.0, raster.scale.1, 0.0, 0.0));
        squoosh_rect_2_impeller(&raster_dst(&bounds, raster.size, device))
    }
}

static_assertions::assert_not_impl_any!(ImpellerRenderer: Send);
static_assertions::assert_not_impl_any!(ImpellerRenderer: Sync);

/// Callback function for Impeller to resolve OpenGL procedure addresses.
///
/// This function is passed to Impeller during context creation and is called
/// by Impeller to load necessary OpenGL functions.
///
/// # Safety
///
/// This function is a callback passed to an external C++ library (Impeller).
/// The caller (Impeller) is responsible for upholding the following invariants,
/// which are essential for memory safety:
///
/// 1.  `name` must be a valid, null-terminated C-style string (`const char*`)
///     that points to readable memory. This pointer is provided by Impeller when
///     it needs to resolve an OpenGL function by its name. We trust that Impeller
///     provides valid strings.
///
/// 2.  `user_data` must be a valid, non-null pointer to the concrete `GLContext`
///     type `T`. This pointer is originally created in `Renderer::new` by boxing
///     the context and passed to Impeller. The context is owned by the `Renderer`
///     instance and has the same lifetime as the `impeller::Context` that uses this
///     callback. This ensures the pointer remains valid for as long as Impeller
///     might use it.
///
/// The `unsafe` blocks within this function rely on these guarantees.
unsafe extern "C" fn get_gl_proc_address<T: GLContext + 'static>(
    name: *const std::ffi::c_char,
    user_data: *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    // SAFETY: `user_data` is a raw pointer whose validity is guaranteed by
    // Impeller, as per the contract of this callback. It points to a concrete
    // `T` that lives as long as the `impeller::Context` on the heap inside `ImpellerRenderer`.
    let context = unsafe { &*(user_data as *const T) };
    // SAFETY: `name` is a raw pointer to a C string, also guaranteed to be
    // valid by Impeller for the duration of this call.
    let name_str =
        unsafe { CStr::from_ptr(name).to_str().expect("Failed to translate C function name") };
    context.resolve_symbol(name_str) as *mut std::ffi::c_void
}

struct DefaultGLContext;
// SAFETY: Dummy implementation for use in Default state.
// - `resolve_symbol` is trivially safe as it always returns a null pointer, indicating
//    that no symbol was found.
// - `swap_buffers` is safe because it never does an actual swap, so
//   it doesn't care which thread is the current one
// - `get_egl_display` is safe as it returns `None`, indicating no EGL display is available.
unsafe impl GLContext for DefaultGLContext {
    fn resolve_symbol(&self, _name: &str) -> *const std::ffi::c_void {
        std::ptr::null()
    }
    unsafe fn swap_buffers(&mut self) -> bool {
        false
    }
    fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay> {
        None
    }
}

impl Default for ImpellerRenderer {
    fn default() -> Self {
        Self {
            resources: Resources::default(),
            raw_image_storage: ResourceManager::default(),
            gl_context: Box::new(DefaultGLContext),
            impeller_context: Some(Context::default()),
            impeller_surface: None,
            width: 0,
            height: 0,
            fbo: None,
            typography_context: impeller::TypographyContext::default(),
            pictures: PictureCache::default(),
            texts: KeptTexts::default(),
            frame: 0,
            raster_time: Cell::new(std::time::Duration::ZERO),
            rasters_made: Cell::new(0),
            dpi: DEFAULT_DPI,
            display_rotation: DisplayRotation::default(),
            screenshot: None,
            debug_actions: DebugActions::default(),
            holes: HashSet::new(),
            live_images: HashSet::new(),
        }
    }
}

impl Drop for ImpellerRenderer {
    fn drop(&mut self) {
        // SAFETY: We know no other thread is using this context because ImpellerRenderer
        // is not Send. Therefore, the only thread that could have ever called
        // make_current is the thread it was created on, which also must be the one
        // currently running.
        unsafe {
            if let Err(e) = self.gl_context.make_current() {
                log::error!("Failed to make GL context current during Renderer drop: {:?}", e);
            }
        }
        // The kept pictures hold textures: they go first, while the context is there.
        self.pictures.clear();
        self.texts.clear();
        self.resources = Resources::default();
        self.raw_image_storage = ResourceManager::default();
        self.typography_context = impeller::TypographyContext::default();
        self.impeller_surface.take();
        self.impeller_context.take();
    }
}

impl ImpellerRenderer {
    /// Where the raster of `picture` is drawn, in the coordinates of the picture, under
    /// `device` (x scale, y scale, x, y: those coordinates to the screen's). Makes the raster
    /// when the picture is due for one. None when the picture is drawn from its recording.
    ///
    /// # Safety
    ///
    /// The OpenGL context of this renderer is current on the calling thread.
    unsafe fn raster_of(
        &self,
        picture: &KeptPicture,
        device: (f32, f32, f32, f32),
    ) -> Result<Rect, KeptDraw> {
        if !raster_cache_enabled() {
            return Err(KeptDraw::NoBounds);
        }
        let bounds = picture.bounds.ok_or(KeptDraw::NoBounds)?;
        let scale = (device.0, device.1);
        let kept = picture.raster.borrow().as_ref().map(|raster| (raster.size, raster.scale));
        if let Some((size, _)) = kept.filter(|(_, kept_scale)| *kept_scale == scale) {
            return Ok(raster_dst(&bounds, size, device));
        }
        // None, or one made for another scale: that one goes, and its memory with it.
        picture.raster.borrow_mut().take();
        if picture.hits.get() < RASTER_AFTER_HITS {
            return Err(KeptDraw::Young);
        }
        if !on_screen(&bounds, device, (self.width, self.height)) {
            return Err(KeptDraw::OffScreen);
        }
        let size = raster_size(&bounds, scale, (self.width, self.height), 0, usize::MAX)
            .ok_or(KeptDraw::NoRoom)?;
        // The rasters not drawn for the longest time make room, when the budget is used up.
        let with_raster = || self.pictures.values().filter(|kept| kept.raster.borrow().is_some());
        let rasters: Vec<(usize, u64)> = with_raster()
            .filter_map(|kept| {
                let bytes = kept.raster.borrow().as_ref().map(|r| raster_bytes(r.size.0, r.size.1));
                bytes.map(|bytes| (bytes, kept.last_drawn.get()))
            })
            .collect();
        let need = raster_bytes(size.0, size.1);
        let give_up = rasters_to_give_up(&rasters, need, raster_budget(), self.frame)
            .ok_or(KeptDraw::NoRoom)?;
        let given_up: Vec<&KeptPicture> = with_raster()
            .enumerate()
            .filter(|(index, _)| give_up.contains(index))
            .map(|(_, kept)| kept)
            .collect();
        for kept in given_up {
            kept.raster.borrow_mut().take();
        }
        let raster_start = std::time::Instant::now();
        // SAFETY: the context is current, as the caller says.
        let texture = unsafe { self.rasterize(&picture.list, &bounds, scale, size) };
        self.raster_time.set(self.raster_time.get() + raster_start.elapsed());
        self.rasters_made.set(self.rasters_made.get() + 1);
        let texture = texture.ok_or(KeptDraw::Failed)?;
        *picture.raster.borrow_mut() = Some(Raster { texture, size, scale });
        Ok(raster_dst(&bounds, size, device))
    }

    /// Draws `list`, the recording of a picture, into a new texture of `size` pixels: the
    /// part `bounds` of the picture at `scale`.
    ///
    /// # Safety
    ///
    /// The OpenGL context of this renderer is current on the calling thread.
    unsafe fn rasterize(
        &self,
        list: &impeller::DisplayList,
        bounds: &Rect,
        scale: (f32, f32),
        size: (u32, u32),
    ) -> Option<impeller::Texture> {
        let (width, height) = (size.0 as i32, size.1 as i32);
        let (mut fbo, mut texture, mut depth_stencil) = (0, 0, 0);
        // SAFETY: plain GL calls on the current context with handles made here. Impeller
        // draws clips with the depth and the stencil buffer, so the framebuffer has both.
        let complete = unsafe {
            gl::GenTextures(1, &mut texture);
            gl::BindTexture(gl::TEXTURE_2D, texture);
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                width,
                height,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                std::ptr::null(),
            );
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::GenRenderbuffers(1, &mut depth_stencil);
            gl::BindRenderbuffer(gl::RENDERBUFFER, depth_stencil);
            gl::RenderbufferStorage(gl::RENDERBUFFER, gl::DEPTH24_STENCIL8, width, height);
            gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
            gl::GenFramebuffers(1, &mut fbo);
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl::FramebufferTexture2D(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, texture, 0);
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::DEPTH_STENCIL_ATTACHMENT,
                gl::RENDERBUFFER,
                depth_stencil,
            );
            gl::CheckFramebufferStatus(gl::FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE
        };
        let isize = ImpellerISize { width: width as i64, height: height as i64 };
        let format = ImpellerPixelFormat::kImpellerPixelFormatRGBA8888;
        let mut drawn = false;
        if complete {
            // SAFETY: `fbo` is a complete framebuffer of the current context, of this size.
            let surface = unsafe {
                impeller::Surface::create_wrapped_fbo(self.impeller_context(), fbo as u64, format, &isize)
            };
            if let Some(mut surface) = surface {
                let mut builder = DisplayListBuilder::new(None);
                let mut clear = Paint::new();
                clear.set_color(&ImpellerColor::from_rgba(0.0, 0.0, 0.0, 0.0));
                clear.set_blend_mode(ImpellerBlendMode::kImpellerBlendModeClear);
                builder.draw_paint(&clear);
                // Impeller draws the first row of a picture into the last row of a wrapped
                // framebuffer, and takes the first row of a texture for the first row of
                // what it draws: the picture is drawn upside down into it. (Seen on the
                // screen: without this the rasters stand on their heads.)
                builder.translate(0.0, height as f32);
                builder.scale(1.0, -1.0);
                builder.scale(scale.0, scale.1);
                builder.translate(-bounds.x, -bounds.y);
                builder.draw_display_list(list, 1.0);
                drawn = surface.draw_display_list(&builder.create_display_list());
            }
        }
        // SAFETY: the handles were made above; the framebuffer the frame draws into is bound
        // again, as after a screenshot.
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.fbo.unwrap_or(0) as gl::types::GLuint);
            gl::DeleteFramebuffers(1, &fbo);
            gl::DeleteRenderbuffers(1, &depth_stencil);
        }
        let texture_of_impeller = if drawn {
            let descriptor = ImpellerTextureDescriptor { pixel_format: format, size: isize, mip_count: 1 };
            // SAFETY: `texture` was made in the context Impeller draws with. Impeller owns
            // the handle from here on and deletes it with the texture.
            unsafe {
                impeller::Texture::create_with_opengl_texture_handle(
                    self.impeller_context(),
                    &descriptor,
                    texture as u64,
                )
            }
        } else {
            None
        };
        if texture_of_impeller.is_none() {
            log::warn!("No raster of {width}x{height} for a picture: drawn from its recording");
            // SAFETY: Impeller did not take the handle.
            unsafe { gl::DeleteTextures(1, &texture) };
        }
        texture_of_impeller
    }

    fn impeller_context(&self) -> &Context {
        self.impeller_context
            .as_ref()
            .expect("Impeller context missing during active renderer lifetime")
    }

    #[allow(dead_code)]
    fn impeller_context_mut(&mut self) -> &mut Context {
        self.impeller_context
            .as_mut()
            .expect("Impeller context missing during active renderer lifetime")
    }

    /// Invalidates the image with the given key.
    ///
    /// This marks the image as dirty in the renderer's resource cache, ensuring that
    /// it will be re-uploaded to the GPU during the next render pass.
    fn invalidate_image(&mut self, img_key: &str) {
        self.resources.invalidate_image(img_key);
    }

    /// Build a new Impeller renderer instance.
    /// Requires a `GLContext` implementation which conforms to Impeller usage.
    pub fn new<T: GLContext + 'static>(gl_context: T) -> Result<Self, Error> {
        let gl_context_ref = &gl_context;
        // The `gl` crate stores function pointers globally for the entire process.
        // We use `Once` to ensure these are only loaded once per process. This is
        // critical for the `AddDisplay` logic: creating a new renderer for a new
        // display would otherwise trigger redundant driver calls to reload all
        // pointers, and overwrite the global state relied upon by existing displays.
        static GL_LOAD_ONCE: std::sync::Once = std::sync::Once::new();
        GL_LOAD_ONCE.call_once(|| {
            gl::load_with(|name: &str| gl_context_ref.resolve_symbol(name));
        });

        // Box the concrete type T first
        let boxed_t = Box::new(gl_context);
        // Get a stable thin pointer to T on the heap *before* it becomes a trait object
        let user_data = &*boxed_t as *const T as *mut std::ffi::c_void;

        let version = impeller::impeller::get_version();

        // SAFETY: `get_gl_proc_address::<T>` is valid (implemented above) and
        // `user_data` is a C pointer to the concrete GLContext `T` on the heap,
        // which is used in the callback to look up GL function pointers. We assume
        // that Impeller will correctly pass the required GL symbol names and user
        // data to the callback.
        let context = unsafe {
            Context::create_open_gles(version, Some(get_gl_proc_address::<T>), user_data)
                .expect("Unable to create OpenGL ES context!")
        };

        let impeller = Self {
            resources: Resources::new(),
            raw_image_storage: ResourceManager::new(),
            gl_context: boxed_t,
            impeller_context: Some(context),
            impeller_surface: None,
            width: 0,
            height: 0,
            fbo: None,
            typography_context: impeller::TypographyContext::new(),
            pictures: PictureCache::default(),
            texts: KeptTexts::default(),
            frame: 0,
            raster_time: Cell::new(std::time::Duration::ZERO),
            rasters_made: Cell::new(0),
            dpi: DEFAULT_DPI,
            display_rotation: DisplayRotation::CW0,
            screenshot: None,
            debug_actions: DebugActions::new(),
            holes: HashSet::new(),
            live_images: HashSet::new(),
        };
        Ok(impeller)
    }

    /// Apply transforms such as DPI scaling and flipping the canvas which
    /// might be necessary on some platforms.
    #[allow(unused_variables)]
    fn apply_display_transforms(
        dlb: &mut DisplayListBuilder,
        width: u32,
        height: u32,
        dpi: f32,
        display_rotation: DisplayRotation,
    ) {
        #[cfg(feature = "flip-canvas")]
        Self::flip_canvas(dlb, &height);

        let scalar = dpi / DEFAULT_DPI;
        if (scalar - 1.0).abs() > f32::EPSILON {
            dlb.scale(scalar, scalar);
        }

        match display_rotation {
            DisplayRotation::CW0 => {}
            DisplayRotation::CW90 => {
                dlb.translate(width as f32 / scalar, 0.0);
                dlb.rotate(90.0);
            }
            DisplayRotation::CW180 => {
                dlb.translate(width as f32 / scalar, height as f32 / scalar);
                dlb.rotate(180.0);
            }
            DisplayRotation::CW270 => {
                dlb.translate(0.0, height as f32 / scalar);
                dlb.rotate(-90.0);
            }
        }
    }

    #[cfg(feature = "flip-canvas")]
    pub(crate) fn flip_canvas(dlb: &mut DisplayListBuilder, height: &u32) {
        use impeller::ImpellerMatrix;
        const FLIP_MATRIX: [f32; 16] = [
            1f32, 0f32, 0f32, 0f32, 0f32, -1f32, 0f32, 0f32, 0f32, 0f32, 1f32, 0f32, 0f32, 0f32,
            0f32, 1f32,
        ];

        // Apply the flip matrix, then translate back to the origin.
        dlb.transform(&ImpellerMatrix { m: FLIP_MATRIX });
        dlb.translate(0.0, -(*height as f32));
    }

    /// Retrieves an existing texture for the image resource or creates a new one if it doesn't
    /// exist.
    ///
    /// # Safety
    ///
    /// This function is unsafe because it calls `create_texture`, which interacts with the
    /// OpenGL context. The caller must ensure that the Renderer's OpenGL context is current
    /// on the calling thread.
    unsafe fn get_or_create_image_texture(
        &mut self,
        resource_token: &ResourceToken,
        width: &u32,
        height: &u32,
    ) -> Option<Image> {
        if *width == 0 || *height == 0 {
            return None;
        }

        let img_key = resource_token.to_image_key();
        let img_key_str = img_key.as_str();
        let image = self.resources.get_image(img_key_str);

        let image: Option<Image> = image.or_else(|| {
            if img_key.starts_with("res-") {
                log::info!("This is a res: {img_key:?}");
            }
            match self.raw_image_storage.get_resource(*resource_token) {
                Some(Resource::Raster(raw_image)) => {
                    // Otherwise, create a new texture for the image.
                    if let Some(texture) =
                        create_texture(self.impeller_context(), *width, *height, &raw_image.data)
                    {
                        Some(self.resources.add_image(img_key, texture, *width, *height).clone())
                    } else {
                        log::error!("Failed to create texture for image {:?}", resource_token);
                        None
                    }
                }
                Some(Resource::Vector(_)) => {
                    log::warn!(
                        "Encountered Resource::Vector for image token {:?} in \
                         get_or_create_image_texture",
                        resource_token
                    );
                    None
                }
                None => None,
            }
        });
        image
    }
}

impl TakeScreenshot for ImpellerRenderer {
    /// Extract a screenshot of the last render.
    /// Requires the `set_screenshots` method to be called before render.
    fn screenshot(&mut self) -> Result<Screenshot, HarError> {
        self.screenshot
            .as_ref()
            .ok_or_else(|| HarError::Msg("No screenshot available".to_string()))
            .map(|pixels| {
                let w = self.width as usize;
                let h = self.height as usize;
                log::info!("Impeller screenshot: {}x{}", w, h);
                Screenshot { bytes: pixels.clone(), width: w, height: h }
            })
    }
}

/// Converts bounds for an enrtry to size at origin (0, 0).
///
/// Using bounds as size is incorrect, as the bounds changes when an element is rotated,
/// this function should only exists until previous issue with incorrect bounds is fixed.
/// TODO: b/351757317 - Remove this function when all incorrect bounds use is fixed.
fn bounds_as_size(entry: &DisplayListEntry) -> ImpellerRect {
    let relative_rect = squoosh_rect_2_impeller(&entry.bounds);
    ImpellerRect { x: 0.0, y: 0.0, width: relative_rect.width, height: relative_rect.height }
}

/// The whole of an image of `width` x `height` pixels, as the source of a draw. Drawn into a
/// node's rect, an image of another size is scaled to fill the node (har-zone.xml: buffers of
/// another size are scaled into the node).
fn image_source_rect(width: u32, height: u32) -> ImpellerRect {
    ImpellerRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 }
}

impl Renderer for ImpellerRenderer {
    /// Load all images used by a serialized design doc into the renderer.
    #[tracing::instrument(skip_all)]
    fn load_images(
        &mut self,
        doc: &DesignComposeDefinition,
        image_keys: Option<std::collections::HashSet<String>>,
    ) -> Result<(), HarError> {
        let startup = Instant::now();

        let image_count = if let Some(keys) = image_keys {
            // A set of image keys was provided, so only load those images.
            for key in &keys {
                if let Some(bytes) = doc.images.get(key) {
                    if is_ktx2(bytes) {
                        log::info!("Loading KTX2 image: key:{}", key);
                        if let Some((texture, width, height)) =
                            create_texture_from_ktx(self.impeller_context(), bytes)
                        {
                            log::info!("Upload complete: {}x{}", width, height);
                            self.resources.add_image(key.clone(), texture, width, height);
                        } else {
                            log::error!("Failed to create texture for KTX2 image '{}'", key);
                        }
                    } else {
                        let image_data =
                            load_image(bytes).map_err(|e| HarError::Msg(e.to_string()))?;
                        let width = image_data.width();
                        let height = image_data.height();
                        let image_bytes = image_data.into_vec();
                        log::info!(
                            "Uploading image: key:{} w:{} h:{} size in bytes: {}",
                            key,
                            width,
                            height,
                            image_bytes.len()
                        );
                        if let Some(texture) =
                            create_texture(self.impeller_context(), width, height, &image_bytes)
                        {
                            log::info!("Upload complete");
                            self.resources.add_image(key.clone(), texture, width, height);
                        } else {
                            log::error!("Failed to create texture for image '{}'", key);
                        }
                    }
                }
            }
            keys.len()
        } else {
            // Load all images in the document.
            for (key, bytes) in doc.images.iter() {
                if is_ktx2(bytes) {
                    log::info!("Loading KTX2 image: key:{}", key);
                    if let Some((texture, width, height)) =
                        create_texture_from_ktx(self.impeller_context(), bytes)
                    {
                        log::info!("Upload complete: {}x{}", width, height);
                        self.resources.add_image(key.clone(), texture, width, height);
                    } else {
                        log::error!("Failed to create texture for KTX2 image '{}'", key);
                    }
                } else {
                    let image_data = load_image(bytes).map_err(|e| HarError::Msg(e.to_string()))?;
                    let width = image_data.width();
                    let height = image_data.height();
                    let image_bytes = image_data.into_vec();
                    log::info!(
                        "Uploading image: key:{} w:{} h:{} size in bytes: {}",
                        key,
                        width,
                        height,
                        image_bytes.len()
                    );
                    if let Some(texture) =
                        create_texture(self.impeller_context(), width, height, &image_bytes)
                    {
                        log::info!("Upload complete");
                        self.resources.add_image(key.clone(), texture, width, height);
                    } else {
                        log::error!("Failed to create texture for image '{}'", key);
                    }
                }
            }
            doc.images.len()
        };

        log::info!(
            "{:?} / {} images decoded and uploaded",
            Instant::now().duration_since(startup),
            image_count
        );
        Ok(())
    }

    /// Load a font into the renderer.
    ///
    /// # Safety
    ///
    /// The provided Font data must be a valid TrueType font, or OpenType font or font collection.
    unsafe fn load_font(
        &mut self,
        _fonts: Vec<FontInfo>,
        data: &'static [u8],
    ) -> Result<(), HarError> {
        let mapping = ImpellerMapping {
            data: data.as_ptr(),
            length: data.len() as u64,
            // No release needed for static data.
            // TODO: b/374387252 - Handle dynamic font data properly to enable
            // runtime asset loading.
            on_release: None,
        };

        // # Safety: The ImpellerMapping is properly created with valid font data and the
        // correct size. No release callback (or release callback user data) is provided, which
        // is permitted by Impeller.

        let result =
            unsafe { self.typography_context.register_font(&mapping, std::ptr::null_mut(), None) };

        if result {
            // A kept picture has its texts in the fonts that were there when it was recorded.
            self.pictures.clear();
            self.texts.clear();
            Ok(())
        } else {
            Err(HarError::Msg("Failed to register font".to_string()))
        }
    }

    fn clear_fonts(&mut self) -> Result<(), HarError> {
        self.typography_context = impeller::TypographyContext::new();
        self.pictures.clear();
        self.texts.clear();
        Ok(())
    }

    fn loaded_fonts(&self) -> Result<HashSet<FontInfo>, HarError> {
        // TODO: b/323232323 - Implement this method on ImpellerRenderer to return loaded fonts.
        Err(HarError::Msg("loaded_fonts not implemented".to_string()))
    }

    /// Renders a DisplayList using Impeller.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    ///
    /// TODO: b/535265555 - Check if make_current can be a no-op for !Send renderers.
    /// If so, this function is always safe to call, and this safety comment should be updated.
    #[tracing::instrument(skip_all)]
    unsafe fn render(&mut self, display_list: &[DisplayListEntry]) {
        if self.impeller_surface.is_none() {
            return;
        };

        // External images that a display plane can show learn where they are drawn on the
        // screen: their rect under the transforms this frame applies to it (the nodes' own,
        // the dpi scale). The ones on a plane are drawn as holes.
        let mut holes = HashSet::new();
        let mut transforms = vec![screen_transform(self.dpi, self.display_rotation)];
        for entry in display_list {
            match &entry.appearance {
                DisplayListAppearance::PushTransform3D { transform, .. } => {
                    let outer = transforms.last().cloned().flatten();
                    transforms.push(outer.map(|outer| transform.clone() * outer));
                }
                DisplayListAppearance::PopTransform3D { .. } if transforms.len() > 1 => {
                    transforms.pop();
                }
                DisplayListAppearance::ExternalImage { tag, rect, .. } => {
                    let Some(backing) = self.resources.external_image_backing(tag.as_ref()) else {
                        continue;
                    };
                    let on_screen = transforms.last().cloned().flatten();
                    backing.place(on_screen.and_then(|m| screen_rect(&m, rect)));
                    if backing.on_plane() {
                        holes.insert(tag.to_string());
                    }
                }
                _ => {}
            }
        }
        if holes != self.holes {
            log::info!("External images on display planes: {holes:?}");
            self.pictures.clear();
            self.texts.clear();
            self.holes = holes;
        }

        let render_start = std::time::Instant::now();
        self.raster_time.set(std::time::Duration::ZERO);
        self.rasters_made.set(0);
        let mut dlb = DisplayListBuilder::new(None);

        // Clear the surface.
        let mut clear = Paint::new();
        clear.set_color(&ImpellerColor::from_rgba(0.0, 0.0, 0.0, 0.0));
        clear.set_blend_mode(ImpellerBlendMode::kImpellerBlendModeClear);
        dlb.draw_paint(&clear);

        #[cfg(feature = "debug-background")]
        {
            dlb.save();
            let mut paint = Paint::new();
            // hot pink 100% red, 41.18% green and 70.59% blue
            paint.set_color(&ImpellerColor::from_rgba(1.0, 0.42, 0.71, 1.0));
            dlb.draw_paint(&paint);
            dlb.restore();
        }

        Self::apply_display_transforms(
            &mut dlb,
            self.width,
            self.height,
            self.dpi,
            self.display_rotation,
        );

        let build_span = tracing::info_span!("build ImpellerDisplayList").entered();
        // A picture (display_list BeginPicture) that an earlier frame drew the same is drawn
        // from what that frame recorded, and its entries are skipped. Any other picture is
        // recorded into a builder of its own and kept: `dlb` is that builder until the picture
        // ends, and the builders of the pictures around it wait in `outer_builders`.
        // A picture that the frame does not draw keeps its raster for when it is drawn again
        // (a page that slid off the screen), until the memory is needed for another one.
        // The texts are out of the renderer while the entries are drawn: a text that fades has
        // the renderer make a raster of it.
        let mut texts = std::mem::take(&mut self.texts);
        texts.begin_frame();
        let texts_laid_out = texts.laid_out();
        // The pictures with the raster of a text in them, not kept beyond the frame.
        let mut for_this_frame = Vec::new();
        let scan_start = std::time::Instant::now();
        self.pictures.begin_frame(display_list, |kept| kept.raster.borrow().is_some());
        let scan_time = scan_start.elapsed();
        let (mut text_time, mut record_time) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        let mut walk = PictureWalk::default();
        let mut outer_builders = Vec::new();
        // Where the entries of the pictures being recorded start, the innermost last.
        let mut recording_from = Vec::new();
        // From the coordinates of the open nodes to the screen's, as in the pass above: a
        // raster is made for the pixels its picture covers on the screen.
        let mut to_screen = vec![screen_transform(self.dpi, self.display_rotation)];
        // How each kept picture of the frame was drawn, for the statistics.
        let mut kept_draws = Vec::new();
        self.frame += 1;
        let frame = self.frame;
        let mut entries_drawn = EntriesDrawn::default();
        // The entries of a kept picture that is drawn from its recording are counted while
        // the walk skips them.
        let mut replaying = false;
        for (index, entry) in display_list.iter().enumerate() {
            match &entry.appearance {
                DisplayListAppearance::PushTransform3D { transform, .. } => {
                    let outer = to_screen.last().cloned().flatten();
                    to_screen.push(outer.map(|outer| transform.clone() * outer));
                }
                DisplayListAppearance::PopTransform3D { .. } if to_screen.len() > 1 => {
                    to_screen.pop();
                }
                _ => {}
            }
            match walk.step(&self.pictures, &entry.appearance) {
                PictureStep::Draw => {
                    if let Some(kind) = entry_kind(&entry.appearance) {
                        entries_drawn.kinds[kind] += 1;
                    }
                    if recording_from.is_empty() {
                        entries_drawn.outside += 1;
                    } else {
                        entries_drawn.recorded += 1;
                    }
                }
                PictureStep::Skip => {
                    entries_drawn.replayed += (replaying && walk.skipping()) as u32;
                    continue;
                }
                PictureStep::DrawKept(picture) => {
                    picture.hits.set(picture.hits.get().saturating_add(1));
                    picture.last_drawn.set(frame);
                    let device = to_screen.last().and_then(|m| m.as_ref()).and_then(scale_and_move);
                    let raster = match device {
                        // SAFETY: the context of this renderer is current, see `render`.
                        Some(device) => unsafe { self.raster_of(picture, device) },
                        None => Err(KeptDraw::Transform),
                    };
                    let how = *raster.as_ref().err().unwrap_or(&KeptDraw::Raster);
                    kept_draws.push(how);
                    let left_out = how.leaves_out(!recording_from.is_empty());
                    replaying = how != KeptDraw::Raster && !left_out;
                    if let DisplayListAppearance::BeginPicture { id } = &entry.appearance {
                        if replaying {
                            let end = display_list[index..].iter().position(|entry| {
                                matches!(&entry.appearance,
                                    DisplayListAppearance::EndPicture { id: end, .. } if end == id)
                            });
                            count_drawn_picture(*id, "replayed", end.unwrap_or(0));
                        }
                        let scale = device.map_or((0.0, 0.0), |device| (device.0, device.1));
                        log_no_raster(*id, how, picture.bounds.as_ref(), scale);
                    }
                    match raster.ok() {
                        Some(dst) => {
                            if let Some(raster) = picture.raster.borrow().as_ref() {
                                let (width, height) = (raster.size.0 as f32, raster.size.1 as f32);
                                dlb.draw_texture_rect(
                                    &raster.texture,
                                    &ImpellerRect { x: 0.0, y: 0.0, width, height },
                                    &squoosh_rect_2_impeller(&dst),
                                    ImpellerTextureSampling::kImpellerTextureSamplingLinear,
                                    None,
                                );
                            }
                        }
                        None if left_out => {}
                        None => dlb.draw_display_list(&picture.list, 1.0),
                    }
                    continue;
                }
                PictureStep::BeginRecording => {
                    outer_builders.push(std::mem::replace(&mut dlb, DisplayListBuilder::new(None)));
                    recording_from.push((index + 1, texts.rasters_drawn()));
                    continue;
                }
                PictureStep::EndRecording { id, content_hash } => {
                    let record_start = std::time::Instant::now();
                    let recorded = dlb.create_display_list();
                    record_time += record_start.elapsed();
                    if let Some(outer) = outer_builders.pop() {
                        dlb = outer;
                    }
                    let (from, rasters_before) =
                        recording_from.pop().unwrap_or((index, texts.rasters_drawn()));
                    let entries = &display_list[from..index];
                    if texts.rasters_drawn() != rasters_before {
                        for_this_frame.push(id);
                    }
                    let how = if self.pictures.changed(id) { "recorded changed" } else { "recorded new" };
                    count_drawn_picture(id, how, entries.len());
                    let kept = KeptPicture {
                        list: recorded,
                        bounds: raster_bounds(entries, &self.live_images),
                        hits: Cell::new(0),
                        raster: RefCell::new(None),
                        last_drawn: Cell::new(frame),
                    };
                    dlb.draw_display_list(&self.pictures.insert(id, content_hash, kept).list, 1.0);
                    continue;
                }
            }
            match &entry.appearance {
                // The picture markers draw nothing, and the walk above has taken them.
                DisplayListAppearance::BeginPicture { .. }
                | DisplayListAppearance::EndPicture { .. } => {}
                DisplayListAppearance::PushTransform3D { transform, .. } => {
                    dlb.save();
                    let t = squoosh_transform_2_impeller_rowmatrix4(transform);
                    dlb.transform(&t);
                }
                DisplayListAppearance::PopTransform3D { .. } => {
                    // Restore the previous transform state.
                    dlb.restore();
                }
                DisplayListAppearance::PushClipRegion { clip_region, .. } => {
                    dlb.save();
                    self.debug_actions.draw_clip_region(&mut dlb, clip_region);
                    match clip_region {
                        ClipRegion::Rect { rect, .. } => {
                            dlb.clip_rect(
                                &squoosh_rect_2_impeller(rect),
                                ImpellerClipOperation::kImpellerClipOperationIntersect,
                            );
                        }
                        ClipRegion::RoundedRect { rect, corner_radius, .. } => {
                            dlb.clip_rounded_rect(
                                &squoosh_rect_2_impeller(rect),
                                &rounding_radii_from_dc_corner_radius(corner_radius),
                                ImpellerClipOperation::kImpellerClipOperationIntersect,
                            );
                        }
                        ClipRegion::Path { path, .. } => {
                            if let Some(impeller_path) = &build_impeller_path(path) {
                                dlb.clip_path(
                                    impeller_path,
                                    ImpellerClipOperation::kImpellerClipOperationIntersect,
                                );
                            } else {
                                log::warn!(
                                    "Impeller display list entry with empty path, cannot be drawn."
                                );
                            }
                        }
                    }
                }
                DisplayListAppearance::PopClipRegion { .. } => {
                    dlb.restore();
                }
                DisplayListAppearance::PushMaskLayer { mask_layer, .. } => {
                    let mut blend: Option<Paint> = None;

                    // Check if this layer is the target for layers that are masked, or if it
                    // contains the mask itself.  This determines whether we want to use
                    // SourceIn blending when we restore this layer (SourceIn will only draw to
                    // the buffer if the pixel in question is contained by the mask. It also
                    // respects the mask pixel's alpha value).
                    if mask_layer.is_masked {
                        let mut paint = Paint::new();
                        paint.set_blend_mode(ImpellerBlendMode::kImpellerBlendModeSourceIn);
                        blend = Some(paint);
                    }

                    // Create an offscreen layer of the given size to draw either the mask
                    // or the entries that will be masked.
                    dlb.save_layer(
                        &squoosh_rect_2_impeller(&mask_layer.rect),
                        blend.as_ref(),
                        None,
                    );
                }
                DisplayListAppearance::PopMaskLayer { .. } => {
                    dlb.restore();
                }
                DisplayListAppearance::Rect { rect, style } => {
                    render_rect(&mut dlb, &squoosh_rect_2_impeller(rect), style, &self.resources);
                }
                DisplayListAppearance::RoundedRect { corner_radius, style, rect, .. } => {
                    render_rounded_rect(
                        &mut dlb,
                        &squoosh_rect_2_impeller(rect),
                        corner_radius,
                        style,
                        &self.resources,
                    );
                }
                DisplayListAppearance::Text { text, style, area } => {
                    let text_start = std::time::Instant::now();
                    let run = StyledTextRunRef {
                        text: std::borrow::Cow::Borrowed(text.as_ref()),
                        style: style_to_text_style(style),
                    };
                    texts.draw(
                        &mut dlb,
                        &self.typography_context,
                        &[run],
                        style,
                        &self.resources,
                        &squoosh_rect_2_impeller(area),
                        &TextsOnScreen {
                            renderer: self,
                            device: to_screen.last().and_then(|m| m.as_ref()).and_then(scale_and_move),
                        },
                    );
                    text_time += text_start.elapsed();
                }
                DisplayListAppearance::StyledText { text, style, area } => {
                    let text_start = std::time::Instant::now();
                    texts.draw(
                        &mut dlb,
                        &self.typography_context,
                        text,
                        style,
                        &self.resources,
                        &squoosh_rect_2_impeller(area),
                        &TextsOnScreen {
                            renderer: self,
                            device: to_screen.last().and_then(|m| m.as_ref()).and_then(scale_and_move),
                        },
                    );
                    text_time += text_start.elapsed();
                }
                DisplayListAppearance::Path { path, stroke, style } => {
                    let rect = bounds_as_size(entry);
                    render_path(
                        &mut dlb,
                        &self.resources,
                        &rect,
                        path,
                        stroke,
                        style,
                        &self.debug_actions,
                    );
                }
                DisplayListAppearance::VectorRect { path, stroke, style, .. } => {
                    let rect = bounds_as_size(entry);
                    render_path(
                        &mut dlb,
                        &self.resources,
                        &rect,
                        path,
                        stroke,
                        style,
                        &self.debug_actions,
                    );
                }
                DisplayListAppearance::Arc {
                    path,
                    stroke,
                    stroke_cap,
                    start_angle_degrees,
                    sweep_angle_degrees,
                    inner_radius,
                    corner_radius,
                    style,
                } => {
                    let rect = bounds_as_size(entry);

                    // If there are pre-computed paths to draw for this Arc, just draw them.
                    if !path.is_empty() || !stroke.is_empty() {
                        render_path(
                            &mut dlb,
                            &self.resources,
                            &rect,
                            path,
                            stroke,
                            style,
                            &self.debug_actions,
                        );
                    } else {
                        render_arc(
                            &mut dlb,
                            &self.resources,
                            &rect,
                            style,
                            stroke_cap,
                            start_angle_degrees,
                            sweep_angle_degrees,
                            inner_radius,
                            corner_radius,
                            &self.debug_actions,
                        );
                    }
                }
                DisplayListAppearance::Image {
                    name: resource_token,
                    width,
                    height,
                    fill,
                    opacity,
                    ..
                } => {
                    match self.raw_image_storage.get_resource(*resource_token) {
                        Some(Resource::Raster(_)) => {
                            // SAFETY: calling get_or_create_image_texture is
                            // safe here as it is only called on the main
                            // thread and uses valid resource tokens.
                            let image = unsafe {
                                self.get_or_create_image_texture(resource_token, width, height)
                            };
                            if let Some(image) = image {
                                draw_image_texture(
                                    &mut dlb,
                                    width,
                                    height,
                                    &squoosh_rect_2_impeller(&entry.bounds),
                                    fill,
                                    opacity,
                                    &image,
                                );
                            }
                        }
                        Some(Resource::Vector(vector_image)) => {
                            let rect = bounds_as_size(entry);
                            path::draw_vector_background(
                                &mut dlb,
                                &self.resources,
                                &rect,
                                &vector_image,
                                *opacity,
                            );
                        }
                        None => {
                            log::warn!("Image resource {:?} not found in storage", resource_token);
                        }
                    }
                }
                DisplayListAppearance::ExternalImage { tag, rect, opacity } => {
                    if self.holes.contains(tag.as_ref()) {
                        // A plane under this one shows the image. The hole that lets it through
                        // is drawn inside the node's clip, so rounded corners stay.
                        let mut hole = Paint::new();
                        hole.set_color(&ImpellerColor::from_rgba(0.0, 0.0, 0.0, 0.0));
                        hole.set_blend_mode(ImpellerBlendMode::kImpellerBlendModeSource);
                        dlb.draw_rect(&squoosh_rect_2_impeller(rect), &hole);
                        continue;
                    }
                    match self.resources.get_image(tag.as_ref()) {
                        Some(ref img) => {
                            log::trace!("Rendering external image: {:?}", tag);
                            // Temporarily, we're using the default style for the preview.
                            let mut paint = Paint::new();
                            // Set the color source alpha to make the drawn image
                            // transparent, when requested.
                            paint.set_color(&ImpellerColor::from_rgba(0f32, 0f32, 0f32, *opacity));

                            dlb.save();

                            // An image that GL rendered has row 0 at the bottom: it is drawn
                            // upside down. One whose row 0 is the top (a Wayland client's
                            // buffer) is drawn as it is.
                            if !self.resources.external_image_top_down(tag) {
                                dlb.scale(1.0, -1.0);
                                dlb.translate(0.0, -rect.height);
                            }
                            dlb.draw_texture_rect(
                                &img.texture,
                                &image_source_rect(img.width, img.height),
                                &squoosh_rect_2_impeller(rect),
                                ImpellerTextureSampling::kImpellerTextureSamplingLinear,
                                Some(&paint),
                            );
                            dlb.restore();
                        }
                        None => {
                            log::warn!("External image {} not present at time of render.", tag);
                        }
                    }
                }
                DisplayListAppearance::DebugOutline { rect, color } => {
                    let mut paint = Paint::new();
                    paint.set_color(&ImpellerColor::from_rgba(color.r, color.g, color.b, color.a));
                    paint.set_stroke_width(10.0);
                    paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
                    dlb.draw_rect(&squoosh_rect_2_impeller(rect), &paint);
                }
            }
        }
        self.texts = texts;
        for id in for_this_frame {
            self.pictures.remove(id);
        }
        drop(build_span);
        log_frame_stats(walk.stats(&self.pictures));
        let rasters: Vec<usize> = self
            .pictures
            .values()
            .filter_map(|kept| kept.raster.borrow().as_ref().map(|r| raster_bytes(r.size.0, r.size.1)))
            .collect();
        log_raster_stats(rasters.len(), rasters.iter().sum(), &kept_draws, entries_drawn);
        drawn_pictures_frame_done();

        let build_time = render_start.elapsed();
        let draw_span = tracing::info_span!("Create and draw ImpellerDisplayList").entered();
        let dl = dlb.create_display_list();
        let list_time = render_start.elapsed() - build_time;
        if let Some(surface) = &mut self.impeller_surface {
            surface.draw_display_list(&dl);
        }
        drop(draw_span);
        let draw_time = render_start.elapsed() - build_time;

        if let Some(pixels) = &mut self.screenshot {
            if let Some(source_fbo) = self.fbo {
                let _screenshot_span = tracing::info_span!("Take screenshot").entered();
                let buffer = pixels.as_mut_ptr() as *mut std::ffi::c_void;

                // # Safety:
                // The `pixels` buffer is valid for the duration of this function, and
                // the `width` and `height` are valid dimensions for the framebuffer.
                unsafe {
                    let mut fbo = 0;
                    let mut texture = 0;
                    gl::GenFramebuffers(1, &mut fbo);
                    gl::GenTextures(1, &mut texture);
                    gl::BindTexture(gl::TEXTURE_2D, texture);
                    gl::TexImage2D(
                        gl::TEXTURE_2D,
                        0,
                        gl::RGBA8 as i32,
                        self.width as i32,
                        self.height as i32,
                        0,
                        gl::RGBA,
                        gl::UNSIGNED_BYTE,
                        std::ptr::null(),
                    );
                    gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
                    gl::FramebufferTexture2D(
                        gl::FRAMEBUFFER,
                        gl::COLOR_ATTACHMENT0,
                        gl::TEXTURE_2D,
                        texture,
                        0,
                    );

                    // Blit from the wrapped framebuffer to our new FBO to resolve MSAA if necessary
                    gl::BindFramebuffer(gl::READ_FRAMEBUFFER, source_fbo as gl::types::GLuint);
                    gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, fbo);
                    gl::BlitFramebuffer(
                        0,
                        0,
                        self.width as i32,
                        self.height as i32,
                        0,
                        0,
                        self.width as i32,
                        self.height as i32,
                        gl::COLOR_BUFFER_BIT,
                        gl::NEAREST,
                    );

                    gl::BindFramebuffer(gl::READ_FRAMEBUFFER, fbo);
                    gl::ReadPixels(
                        0,
                        0,
                        self.width as i32,
                        self.height as i32,
                        gl::RGBA,
                        gl::UNSIGNED_BYTE,
                        buffer,
                    );

                    // Restore the framebuffer that is drawn into, and clean up. That is not
                    // framebuffer 0 when the context draws into a framebuffer object of its own.
                    gl::BindFramebuffer(gl::FRAMEBUFFER, source_fbo as gl::types::GLuint);
                    gl::DeleteTextures(1, &texture);
                    gl::DeleteFramebuffers(1, &fbo);
                }
            } else {
                log::error!("Cannot take screenshot: no active FBO bound to the renderer.");
            }
        }

        let swap_span = tracing::info_span!("Swap buffers").entered();
        let swap_start = std::time::Instant::now();

        // SAFETY: The OpenGL context was made current at the beginning of this function,
        // fulfilling the requirement for swap_buffers to be called with an active context.
        unsafe {
            if !self.gl_context.swap_buffers() {
                log::error!("Failed to swap buffers");
            }
        }

        drop(swap_span);
        log_render_times(
            [
                build_time,
                scan_time,
                self.raster_time.get(),
                text_time,
                record_time,
                draw_time,
                list_time,
                swap_start.elapsed(),
            ],
            self.rasters_made.get(),
            self.texts.laid_out() - texts_laid_out,
        );
    }

    unsafe fn clear(&mut self) -> Result<(), HarError> {
        // SAFETY: The caller must ensure that the Renderer's GL context is current
        // on the thread.
        //
        // TODO: b/535265555 - Check if make_current can be a no-op for !Send renderers.
        // If so, this function is always safe to call, and this safety comment should
        // be updated.
        //
        // NOTE: The inner unsafe block is required because the Android build system enforces
        // the `unsafe_op_in_unsafe_fn` lint.
        unsafe {
            gl::ClearColor(0.0, 0.0, 0.0, 0.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
        }
        Ok(())
    }

    /// Sets the display rotation for the renderer.
    ///
    /// This affects how the final image is oriented on the display.
    fn set_display_rotation(&mut self, rotation: DisplayRotation) {
        self.display_rotation = rotation;
    }

    /// Sets the size and DPI of the rendering surface.
    ///
    /// This will recreate the Impeller surface if necessary. It should be called
    /// whenever the host window or surface changes size.
    /// `dpi` is the dots per inch of the display.
    ///
    /// # Safety
    ///
    /// This Renderer's OpenGL context must be current on the calling thread when
    /// this function is called.
    unsafe fn set_size(&mut self, width: u32, height: u32, dpi: f32) {
        self.dpi = dpi;
        self.width = width;
        self.height = height;
        // The kept pictures were recorded for the old surface.
        self.pictures.clear();
        self.texts.clear();

        // Resize the Impeller surface.
        let size = ImpellerISize { width: self.width as i64, height: self.height as i64 };

        // Figure out which OpenGL framebuffer object (FBO) is currently bound
        // for drawing, and wrap an Impeller Surface around it.
        let mut fbo: gl::types::GLint = 0;

        // Get the currently bound framebuffer object for the current GL context.
        // # Safety: fbo is a GLint which receives the FBO identifier from the
        // current GL context.
        unsafe {
            gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut fbo);
        };
        self.fbo = Some(fbo);

        // Wrap a new Impeller surface around the current FBO.
        log::info!("Creating Impeller surface for FBO {} ({}x{})", fbo, self.width, self.height);

        // # Safety:
        // The FBO handle is obtained from the current OpenGL context, and
        // the size is derived from the Renderer's width and height, which
        // are guaranteed to be valid.
        self.impeller_surface = unsafe {
            impeller::Surface::create_wrapped_fbo(
                self.impeller_context(),
                fbo as u64,
                ImpellerPixelFormat::kImpellerPixelFormatRGBA8888,
                &size,
            )
        };

        if self.impeller_surface.is_none() {
            log::error!("Failed to create Impeller surface!");
        }

        if self.screenshot.is_some() {
            const BPP: usize = 4; // RGBA
            let w = self.width as usize;
            let h = self.height as usize;
            self.screenshot = Some(vec![0; BPP * w * h]);
        }
    }

    /// Returns the renderer's current DPI setting.
    fn get_current_dpi(&self) -> f32 {
        self.dpi
    }

    /// Enables or disables screenshot capture.
    ///
    /// If enabled, the next call to `render` will capture the frame,
    /// which can then be retrieved using the `screenshot` method.
    fn set_screenshots(&mut self, do_screenshots: bool) {
        const BPP: usize = 4; // RGBA

        if do_screenshots {
            let w = self.width as usize;
            let h = self.height as usize;
            self.screenshot = Some(vec![0; BPP * w * h]);
        } else {
            self.screenshot = None;
        }
    }

    /// Load additional images into the renderer at run time.
    /// Used for runtime loading of images.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current when this method is called.
    #[tracing::instrument(skip_all)]
    unsafe fn load_additional_images(
        &mut self,
        display_list: &[DisplayListEntry<'_>],
    ) -> Result<(), HarError> {
        for entry in display_list {
            if let DisplayListAppearance::Image { name, .. } = &entry.appearance {
                match self.raw_image_storage.get_resource(*name) {
                    Some(Resource::Raster(resource)) => {
                        log::trace!(
                            "Found resource for {name:?}: {resource:?}. Storage: {:p}",
                            &self.raw_image_storage
                        );
                        if resource.width == 0 || resource.height == 0 {
                            continue;
                        }

                        // Check if a texture for this key has already been created.
                        if let Some(mut texture) =
                            self.resources.get_image(name.to_image_key().as_str())
                        {
                            // If the existing texture has the correct dimensions,
                            // update it with the new image data, but only if it is dirty.
                            if texture.width == resource.width && texture.height == resource.height
                            {
                                if !texture.is_dirty {
                                    log::trace!("Image is already loaded {name:?} but not dirty.");
                                    continue;
                                }
                                log::debug!("Updating texture for key {:?}", name);

                                // # Safety:
                                // The `data` pointer is valid for the
                                // duration of this loop iteration, and the
                                // `texture` is a valid Impeller texture.
                                // The dimensions match the existing texture,
                                // so no reallocation is needed
                                unsafe {
                                    update_texture(
                                        &mut texture,
                                        resource.width,
                                        resource.height,
                                        resource.data.as_slice(),
                                    );
                                }
                                // Mark it non-dirty to avoid loading it again.
                                self.resources.mark_clean(name.to_image_key().as_str());
                                // The first update of an image drops the pictures: one of
                                // them may hold a raster of its old pixels.
                                if self.live_images.insert(name.to_image_key()) {
                                    self.pictures.clear();
                                }
                                continue;
                            }
                        }

                        // Otherwise, create a new texture for the image.
                        log::debug!("Creating texture for key {:?}: {resource:?}", name);
                        if let Some(texture) = create_texture(
                            self.impeller_context(),
                            resource.width,
                            resource.height,
                            resource.data.as_slice(),
                        ) {
                            self.resources.add_image(
                                name.to_image_key(),
                                texture,
                                resource.width,
                                resource.height,
                            );
                            log::info!("Texture created for {name:?}");
                        } else {
                            log::error!(
                                "Failed to create texture for image '{:?}' during \
                                 load_additional_images. Storage: {:p}",
                                name,
                                &self.raw_image_storage
                            );
                        }
                    }
                    Some(Resource::Vector(_)) => {
                        log::warn!(
                            "Encountered Resource::Vector for image token {:?} in \
                             load_additional_images",
                            name
                        );
                    }
                    None => {
                        log::warn!(
                            "Image {name:?} not found for {entry:?}. Resource manager: {:?}",
                            self.raw_image_storage
                        );
                    }
                }
            }
        }

        Ok(())
    }

    /// Load a purely external image into Impeller.
    ///
    /// This image will be typically an EGLImage, but we should be able to
    /// support other implementations via the ExternalImage trait.
    #[tracing::instrument(skip_all)]
    fn load_external_image(
        &mut self,
        mut external_image: Arc<dyn ExternalImage>,
    ) -> Result<(), HarError> {
        let tag = external_image.tag().to_string();
        let width = external_image.width();
        let height = external_image.height();

        // Make the Renderer's GL context current before manipulating the EGLImage
        // backing.
        // SAFETY: All renderer contexts only run on the looper thread. No other
        // thread has access to any renderer context, so this is safe.
        unsafe {
            self.make_current().map_err(|e| HarError::Msg(e.to_string()))?;
        }

        // Attaches the given ExternalImage backing to the given Image.
        fn attach_backing(
            image: &Image,
            backing: &mut Arc<dyn ExternalImage>,
        ) -> Result<(), HarError> {
            // SAFETY: The OpenGL texture handle is only used to update the EGLImage
            // backing of the texture, and then the current OpenGL texture is rebound
            // to nothing. The GL context is made current at the start of the outer
            // function and is never released.
            unsafe {
                // Fetch the OpenGL texture handle from the Impeller Texture and bind it
                // to the current context.
                let tex_handle = image.texture.get_opengl_handle();
                gl::BindTexture(gl::TEXTURE_2D, tex_handle as u32);

                // Attach the external image as the image target for this texture.
                backing.bind_texture_backing().map_err(|e| HarError::Msg(format!("{:?}", e)))?;

                // Unbind the texture.
                gl::BindTexture(gl::TEXTURE_2D, 0);
            }
            Ok(())
        }

        // Creates a new Impeller image and associates it with the given backing data.
        fn create_and_bind_new_texture(
            resources: &mut Resources,
            impeller_context: &impeller::Context,
            tag: String,
            width: u32,
            height: u32,
            external_image: Arc<dyn ExternalImage>,
        ) -> Result<(), HarError> {
            // SAFETY: The OpenGL texture handle is only used to create a new Impeller
            // Texture, and then the current OpenGL texture is unbound. The GL context
            // was make current at the start of the outer function and isn't unbound
            // at any time.
            unsafe {
                let mut texture_handle: gl::types::GLuint = 0;
                gl::GenTextures(1, &mut texture_handle);
                gl::BindTexture(gl::TEXTURE_2D, texture_handle as u32);

                external_image.bind_texture_backing()?;

                let texture_descriptor = ImpellerTextureDescriptor {
                    pixel_format: impeller::ImpellerPixelFormat::kImpellerPixelFormatRGBA8888,
                    size: impeller::ImpellerISize { width: width as i64, height: height as i64 },
                    mip_count: 1,
                };

                if let Some(texture) = impeller::Texture::create_with_opengl_texture_handle(
                    impeller_context,
                    &texture_descriptor,
                    texture_handle as u64,
                ) {
                    #[allow(clippy::arc_with_non_send_sync)]
                    let image =
                        Image { texture: Arc::new(texture), width, height, is_dirty: false };
                    resources.add_external_image(tag.clone(), image, external_image);
                    Ok(())
                } else {
                    Err(HarError::Msg(format!(
                        "Failed to create texture for external image '{}'",
                        tag
                    )))
                }
            }
        }

        // Check the tag to see if the Image is already stored in resources. A texture keeps
        // the size it was made with: an image of another size (a zone's next client, a resized
        // window) gets a new texture instead of being squeezed into the old one.
        let stored_image = self
            .resources
            .get_external_image(&tag)
            .filter(|stored| stored.width == width && stored.height == height);
        if let Some(stored_image) = stored_image {
            log::trace!(
                "Updating external image: {} {}x{}",
                tag,
                external_image.width(),
                external_image.height()
            );

            // Update the image's backing data and release the old data.
            if let Err(e) = attach_backing(stored_image, &mut external_image) {
                log::warn!(
                    "Failed to attach backing to existing texture: {:?}. Recreating texture...",
                    e
                );
                self.pictures.clear();
                self.texts.clear();
                return create_and_bind_new_texture(
                    &mut self.resources,
                    self.impeller_context.as_ref().expect("Impeller context missing"),
                    tag,
                    width,
                    height,
                    external_image,
                );
            }

            let old_backing = self.resources.replace_external_image_backing(&tag, external_image);
            drop(old_backing);

            Ok(())
        } else {
            log::trace!("Creating external image: {} {}x{}", &tag, width, height);
            // A kept picture that draws the tag holds the old texture, or none: recorded again.
            self.pictures.clear();
            self.texts.clear();
            create_and_bind_new_texture(
                &mut self.resources,
                self.impeller_context.as_ref().expect("Impeller context missing"),
                tag,
                width,
                height,
                external_image,
            )
        }
    }

    /// Make our GL context on this thread.
    ///
    /// # Safety
    ///
    /// Callers must ensure that the Renderer's context will not be used by
    /// another thread while it is current on the calling thread.
    unsafe fn make_current(&mut self) -> Result<(), HarError> {
        // # Safety: make_current() returns an error if the context is not valid.
        unsafe {
            self.gl_context.make_current().map_err(|e| HarError::Msg(e.to_string()))?;
        }
        Ok(())
    }

    /// Replaces the resource manager with the given one and returns the old instance.
    fn replace_raw_image_storage(&mut self, raw_image_storage: ResourceManager) -> ResourceManager {
        let result = std::mem::replace(&mut self.raw_image_storage, raw_image_storage);
        log::trace!("Throwing out {result:?}");
        result
    }

    /// Handles a message from the resource manager.
    ///
    /// This function processes messages such as loading new resources or updating
    /// existing ones. It checks if the message results in a dirty resource (i.e.,
    /// a resource that needs to be re-uploaded to the GPU) and, if so, marks the
    /// corresponding image key as dirty.
    fn handle_resource_manager_message(&mut self, message: ResourceManagerMessage) {
        let dirty_resource_token = self.raw_image_storage.handle_message(message);
        if let Some(dirty_resource_token) = dirty_resource_token {
            let img_key = dirty_resource_token.to_image_key();
            let img_key = img_key.as_str();
            self.invalidate_image(img_key);
        }
    }
}

/// The transform from the display list's coordinates to screen pixels that a display plane can
/// follow: the dpi scale. None for a rotated display: a plane does not turn its buffer. The
/// canvas flip of GL targets (`flip_canvas`) is left out: it only turns the frame for GL's row
/// order, and the screen shows the frame upright.
fn screen_transform(dpi: f32, rotation: DisplayRotation) -> Option<Transform> {
    match rotation {
        DisplayRotation::CW0 => {
            let scale = dpi / DEFAULT_DPI;
            Some(Transform::make_scale(scale, scale, 1.0))
        }
        _ => None,
    }
}

/// Where `rect`, in the coordinates of its node, is on the screen under `m` (the node's
/// transforms and `screen_transform`): x, y, width and height in pixels. Transforms take row
/// vectors: a point goes to `p * m`. None when `m` is more than a move and a positive scale
/// (a rotation, a skew, a flip, a perspective), which a display plane cannot show.
fn screen_rect(m: &Transform, rect: &Rect) -> Option<(f32, f32, f32, f32)> {
    const EPSILON: f32 = 1e-4;
    let plain = m.m12.abs() < EPSILON
        && m.m21.abs() < EPSILON
        && m.m14.abs() < EPSILON
        && m.m24.abs() < EPSILON
        && (m.m44 - 1.0).abs() < EPSILON
        && m.m11 > EPSILON
        && m.m22 > EPSILON;
    plain.then_some((
        rect.x * m.m11 + m.m41,
        rect.y * m.m22 + m.m42,
        rect.width * m.m11,
        rect.height * m.m22,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_graphics_types::Background;
    use har_graphics_types::RenderMethod;
    use har_graphics_types::ScaleMode;
    use har_graphics_types::VectorImage;
    use har_platform_api::graphics::GLContext;
    use har_platform_api::looper::HarGlDisplay;

    struct MockGLContext;

    // Safety: This mock implementation is safe for testing purposes as it does not perform
    // any actual unsafe operations or interact with hardware. It satisfies the GLContext
    // safety contract by ensuring that no invalid memory access or undefined behavior
    // occurs in its implementations.
    unsafe impl GLContext for MockGLContext {
        /// Safety:
        ///   null is explicitly allowed as a valid return value. Returning null
        ///   imposes no further requirements.
        fn resolve_symbol(&self, _name: &str) -> *const std::ffi::c_void {
            std::ptr::null()
        }

        /// Safety:
        ///   This implementation is a no-op and does not access any pointers or hardware buffers.
        unsafe fn swap_buffers(&mut self) -> bool {
            true
        }

        /// Safety:
        ///   Returning None is valid if no EGL display is associated.
        fn get_egl_display(&self) -> Option<HarGlDisplay> {
            None
        }
    }

    #[test]
    #[should_panic(expected = "Unable to create OpenGL ES context")]
    fn test_renderer_creation_failure_without_gl() {
        let _ = ImpellerRenderer::new(MockGLContext);
    }

    #[test]
    fn test_display_list_builder_creation() {
        // This test verifies we can create a DisplayListBuilder, which is used in private methods.
        // If this works, we could potentially test apply_display_transforms if it was public
        // or internal.
        // Since it is private, we can't call it directly here without exposing it.
        // We will just verify basic builder creation which covers some FFI binding surface.
        let _dlb = impeller::DisplayListBuilder::new(None);
    }

    #[test]
    #[cfg(feature = "flip-canvas")]
    fn test_flip_canvas() {
        let mut dlb = impeller::DisplayListBuilder::new(None);
        let height = 100;
        ImpellerRenderer::flip_canvas(&mut dlb, &height);
        // We can't easily inspect the dlb state without more FFI methods, but this ensures it runs.
    }

    #[test]
    fn test_renderer_simple_getters_setters() {
        let mut renderer = ImpellerRenderer::default();

        assert_eq!(renderer.get_current_dpi(), 160.0);
        renderer.set_display_rotation(DisplayRotation::CW90);
        assert_eq!(renderer.display_rotation, DisplayRotation::CW90);
    }

    #[test]
    fn test_renderer_gl_context_struct() {
        // Just verify struct construction (using Box directly now)
        let mut gl_context: Box<dyn GLContext> = Box::new(MockGLContext);
        // SAFETY: Calling swap_buffers on a mock implementation is safe in this test context.
        unsafe {
            // Should be safe to call on mock (mock returns true/false depending on impl)
            assert!(gl_context.swap_buffers());
        }
    }

    #[test]
    fn test_get_gl_proc_address_safety() {
        let boxed_t = Box::new(MockGLContext);
        let user_data = &*boxed_t as *const MockGLContext as *mut std::ffi::c_void;
        let name = std::ffi::CString::new("glGetString").unwrap();

        // SAFETY: get_gl_proc_address handles pointer dereference and string creation safely
        // given valid inputs,
        // and we provide valid pointers here.
        let ptr = unsafe { get_gl_proc_address::<MockGLContext>(name.as_ptr(), user_data) };
        assert!(ptr.is_null()); // Mock returns null
    }

    #[test]
    fn test_bounds_as_size() {
        // We need to construct DisplayListEntry.
        // Based on compiler suggestions, Rect and Style might come from squoosh.
        // And DisplayListEntry needs absolute_bounds, interactive, name.

        // Assuming DisplayListEntry is pub struct in display_list.

        let rect =
            squoosh::drawable::bounds::Rect { x: 10.0, y: 20.0, width: 100.0, height: 200.0 };

        let entry = DisplayListEntry {
            bounds: rect,
            absolute_bounds: rect, // Assuming this field exists and is same type
            interactive: false,
            name: Some("test".into()),
            appearance: DisplayListAppearance::Rect { rect, style: Default::default() },
        };
        let size_rect = bounds_as_size(&entry);
        assert_eq!(size_rect.x, 0.0);
        assert_eq!(size_rect.y, 0.0);
        assert_eq!(size_rect.width, 100.0);
        assert_eq!(size_rect.height, 200.0);
    }

    #[test]
    fn test_draw_vector_background_recursion_limit() {
        use impeller::DisplayListBuilder;
        let mut dlb = DisplayListBuilder::new(None);
        let mut resources = Resources::new();

        // Create a circular reference: VectorImage A has a background fill
        // that uses Background::Image with key "vector_A" (itself!).
        let circular_background = Background::Image {
            key: "vector_A".to_string(),
            transform: None,
            scale_mode: ScaleMode::Stretch,
            opacity: 1.0,
            res_name: None,
            render_method: RenderMethod::Default,
        };

        let element = har_graphics_types::VectorElement::Path(Box::new(
            har_graphics_types::VectorPathElement {
                path: vec![],
                stroke: vec![],
                fill: Some(circular_background),
                stroke_brush: None,
                stroke_width: 0.0,
                opacity: 1.0,
                transform: har_graphics_types::AffineTransform::IDENTITY,
            },
        ));

        let vector_a =
            Arc::new(VectorImage { width: 100.0, height: 100.0, elements: vec![element] });

        resources.add_vector_image("vector_A".to_string(), vector_a.clone());

        // Calling draw_vector_background should not crash / stack overflow,
        // it should hit the recursion depth limit (16) and return safely.
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        crate::renderer::path::draw_vector_background(&mut dlb, &resources, &rect, &vector_a, 1.0);
    }

    #[test]
    fn test_render_vector_image_resource() {
        use har_graphics_types::{AffineTransform, Color, VectorElement, VectorPathElement};
        use impeller::DisplayListBuilder;

        let mut dlb = DisplayListBuilder::new(None);
        let resources = Resources::new();

        // Create a simple VectorImage
        let vector_image = VectorImage {
            width: 100.0,
            height: 100.0,
            elements: vec![VectorElement::Path(Box::new(VectorPathElement {
                path: vec![],
                stroke: vec![],
                fill: Some(Background::Solid {
                    color: Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 },
                    opacity: 1.0,
                }),
                stroke_brush: None,
                stroke_width: 0.0,
                opacity: 1.0,
                transform: AffineTransform::IDENTITY,
            }))],
        };

        // This verifies we can draw the vector background onto a DisplayListBuilder
        // without crashing, which tests the traversal and FFI recording paths.
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        crate::renderer::path::draw_vector_background(
            &mut dlb,
            &resources,
            &rect,
            &vector_image,
            1.0,
        );
    }

    #[test]
    fn test_image_source_rect_is_the_whole_image() {
        // A zone client's 320 x 200 buffer in a 1040 x 780 node: the source is the buffer, not
        // the node's size (which sampled the buffer 1:1 into the node's top left corner).
        let source = image_source_rect(320, 200);
        assert_eq!((source.x, source.y, source.width, source.height), (0.0, 0.0, 320.0, 200.0));
        let source = image_source_rect(1040, 780);
        assert_eq!((source.width, source.height), (1040.0, 780.0));
    }
}

#[cfg(test)]
mod screen_rect_tests {
    use super::*;

    /// The rect under `transforms`, the outermost first, on a screen of `dpi`.
    fn placed(dpi: f32, transforms: &[Transform], rect: Rect) -> Option<(f32, f32, f32, f32)> {
        let mut m = screen_transform(dpi, DisplayRotation::CW0)?;
        for t in transforms {
            m = t.clone() * m;
        }
        screen_rect(&m, &rect)
    }

    fn translate(x: f32, y: f32) -> Transform {
        Transform::make_translate(x, y, 0.0)
    }

    #[test]
    fn nested_nodes_add_up_their_positions() {
        let rect = Rect::new(0.0, 0.0, 300.0, 200.0);
        let at = placed(DEFAULT_DPI, &[translate(100.0, 50.0), translate(20.0, 10.0)], rect);
        assert_eq!(at, Some((120.0, 60.0, 300.0, 200.0)));
    }

    #[test]
    fn the_dpi_scale_is_in_screen_pixels() {
        let rect = Rect::new(0.0, 0.0, 300.0, 200.0);
        let at = placed(2.0 * DEFAULT_DPI, &[translate(100.0, 50.0)], rect);
        assert_eq!(at, Some((200.0, 100.0, 600.0, 400.0)));
    }

    #[test]
    fn a_scaled_node_is_placed_where_it_is_drawn() {
        // A press scale of a tile: half size around its top left corner, then moved.
        let rect = Rect::new(0.0, 0.0, 300.0, 200.0);
        let pressed = Transform::make_scale(0.5, 0.5, 1.0) * translate(100.0, 50.0);
        let at = placed(DEFAULT_DPI, &[pressed], rect);
        assert_eq!(at, Some((100.0, 50.0, 150.0, 100.0)));
    }

    #[test]
    fn what_a_plane_cannot_show_is_not_placed() {
        let rect = Rect::new(0.0, 0.0, 300.0, 200.0);
        let rotated = Transform::make_rotate_z(0.1) * translate(100.0, 50.0);
        assert_eq!(placed(DEFAULT_DPI, &[rotated], rect), None);
        let flipped = Transform::make_scale(1.0, -1.0, 1.0);
        assert_eq!(placed(DEFAULT_DPI, &[flipped], rect), None);
        assert!(screen_transform(DEFAULT_DPI, DisplayRotation::CW90).is_none());
    }
}
