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
use crate::renderer::paragraphs::ParagraphCache;
use crate::renderer::paragraphs::RecordingStats;
use crate::renderer::path::build_impeller_path;
use crate::renderer::path::render_path;
use crate::renderer::pictures;
use crate::renderer::rect::render_rect;
use crate::renderer::resources::Image;
use crate::renderer::resources::Resources;
use crate::renderer::rounded_rect::render_rounded_rect;
use crate::renderer::rounded_rect::rounding_radii_from_dc_corner_radius;
use crate::renderer::text::render_styled_text;
use crate::renderer::text::render_text;
use crate::renderer::text::BuiltParagraphs;
use crate::renderer::utils::squoosh_rect_2_impeller;
use crate::renderer::utils::squoosh_transform_2_impeller_rowmatrix4;
use display_list::{ClipRegion, DisplayListAppearance, DisplayListEntry};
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
use har_platform_api::resource_manager::ResourceManager;
use har_types::resources::{ResourceManagerMessage, ResourceToken};
pub use impeller::Context;
use impeller::Paint;
use std::time::Instant;

#[cfg(feature = "flip-canvas")]
use impeller::ImpellerMatrix;

const DEFAULT_DPI: f32 = 160.0;

// NOTE: DisplayRotation is now imported from har_platform_api::graphics

/// A recorded picture, with the paragraphs of its texts for the next time it is recorded.
struct Picture {
    display_list: impeller::DisplayList,
    paragraphs: ParagraphCache<BuiltParagraphs>,
}

/// Manages the Impeller rendering context, surface, and resources.
///
/// This struct is responsible for initializing Impeller, handling window/surface
/// resizing, loading assets (fonts, images), and rendering display lists
/// using an OpenGL backend.
///
/// The fields are dropped in the order they are declared, after `Drop` made the GL context
/// current: first everything that holds GL objects through Impeller, then Impeller's context,
/// and the GL context last.
pub struct ImpellerRenderer {
    impeller_surface: Option<impeller::Surface>,
    /// Probe (HAR_PARTIAL_PROBE): the framebuffer the rect of the probe is drawn into, with
    /// its surface.
    probe_scratch: Option<(gl::types::GLuint, impeller::Surface)>,
    /// Probe: where the frame being recorded has its origin on the surface it is drawn on,
    /// and the size of that surface.
    probe_origin: Option<(f32, f32, f32, f32)>,
    /// Probe: the frames rendered so far.
    probe_frames: u32,
    /// The pictures of the last frame, drawn again while their content is the same.
    pictures: pictures::PictureCache<Picture>,
    /// The paragraphs of the texts the last frame drew outside any picture.
    paragraphs: ParagraphCache<BuiltParagraphs>,
    resources: Resources,
    raw_image_storage: ResourceManager,
    typography_context: impeller::TypographyContext,
    debug_actions: DebugActions,
    impeller_context: Context,
    width: u32,
    height: u32,
    dpi: f32,
    display_rotation: DisplayRotation,
    screenshot: Option<Vec<u8>>,
    /// The external images that a display plane shows this frame (`ExternalImage::on_plane`):
    /// drawn as transparent holes. A change of the set drops the kept pictures, so that the
    /// ones with such an image are recorded again, with the hole or with the image.
    holes: HashSet<String>,
    /// The framebuffer object that the surface wraps (`set_size`).
    framebuffer: gl::types::GLuint,
    /// The GL context. Boxed: Impeller holds a pointer to it (`get_gl_proc_address`), which
    /// must stay valid wherever the renderer moves.
    context: Box<RendererGLContext>,
}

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
/// 2.  `user_data` must be a valid, non-null pointer to a `RendererGLContext`
///     struct. This pointer is originally created in `Renderer::new` and passed
///     to Impeller. The `RendererGLContext` is owned by the `Renderer` instance
///     and has the same lifetime as the `impeller::Context` that uses this
///     callback. This ensures the pointer remains valid for as long as Impeller
///     might use it.
///
/// The `unsafe` blocks within this function rely on these guarantees.
unsafe extern "C" fn get_gl_proc_address(
    name: *const std::ffi::c_char,
    user_data: *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    // # Safety: `user_data` is a raw pointer whose validity is guaranteed by
    // Impeller, as per the contract of this callback. It points to a
    // `RendererGLContext` that lives as long as the `impeller::Context`.
    let context = unsafe { &*(user_data as *const RendererGLContext) };
    // # Safety: `name` is a raw pointer to a C string, also guaranteed to be
    // valid by Impeller for the duration of this call.
    let name_str =
        unsafe { CStr::from_ptr(name).to_str().expect("Failed to translate C function name") };
    context.gl_context.resolve_symbol(name_str) as *mut std::ffi::c_void
}

/// Loads the entry points of the `gl` crate through `gl_context`, unless they are loaded.
///
/// The `gl` crate keeps them in process-wide statics. The platform's GL layer usually loads
/// them before it creates the first context; then this does nothing. Otherwise the first
/// renderer of the process loads them. They are never loaded again: a renderer created later,
/// for a display added at run time, would rewrite pointers that the other displays and
/// threads call through.
///
/// Returns whether this call loaded them.
fn load_gl_entry_points(gl_context: &dyn GLContext) -> bool {
    static LOADED: std::sync::Once = std::sync::Once::new();
    let mut loaded_now = false;
    LOADED.call_once(|| {
        // An entry point the renderer calls and every loader covers.
        if !gl::GetIntegerv::is_loaded() {
            gl::load_with(|name: &str| gl_context.resolve_symbol(name));
            loaded_now = true;
        }
    });
    loaded_now
}

struct RendererGLContext {
    gl_context: Box<dyn GLContext>,
}

impl RendererGLContext {
    /// The user data for `get_gl_proc_address`: a pointer to this context.
    fn user_data(&self) -> *mut std::ffi::c_void {
        self as *const RendererGLContext as *mut std::ffi::c_void
    }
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

impl Default for RendererGLContext {
    fn default() -> Self {
        Self { gl_context: Box::new(DefaultGLContext) }
    }
}

impl Default for ImpellerRenderer {
    fn default() -> Self {
        Self {
            impeller_surface: None,
            probe_scratch: None,
            probe_origin: None,
            probe_frames: 0,
            pictures: pictures::PictureCache::default(),
            paragraphs: ParagraphCache::default(),
            resources: Resources::default(),
            raw_image_storage: ResourceManager::default(),
            typography_context: impeller::TypographyContext::default(),
            debug_actions: DebugActions::default(),
            impeller_context: Context::default(),
            width: 0,
            height: 0,
            dpi: DEFAULT_DPI,
            display_rotation: DisplayRotation::default(),
            screenshot: None,
            holes: HashSet::new(),
            framebuffer: 0,
            context: Box::default(),
        }
    }
}

impl ImpellerRenderer {
    /// Invalidates the image with the given key.
    ///
    /// This marks the image as dirty in the renderer's resource cache, ensuring that
    /// it will be re-uploaded to the GPU during the next render pass.
    fn invalidate_image(&mut self, img_key: &str) {
        self.resources.invalidate_image(img_key);
    }

    /// Build a new Impeller renderer instance.
    /// Requires a `GLContext` implementation which conforms to Impeller usage.
    pub fn new(gl_context: impl GLContext + 'static) -> Result<Self, Error> {
        load_gl_entry_points(&gl_context);

        // On the heap, so that the pointer Impeller keeps stays valid when the renderer moves.
        let renderer_context = Box::new(RendererGLContext { gl_context: Box::new(gl_context) });
        let user_data = renderer_context.user_data();
        let version = impeller::impeller::get_version();

        // # Safety: `get_gl_proc_address` is valid (implemented above) and
        // `user_data` is a C pointer to the Renderer's GLContext
        // implementation, which is used in the callback to actually look up GL
        // function pointers. We assume that Impeller will correctly pass the
        // required GL symbol names and user data to the callback. The renderer owns the
        // box and drops it after Impeller's context.
        let context = unsafe {
            Context::create_open_gles(version, Some(get_gl_proc_address), user_data)
                .expect("Unable to create OpenGL ES context!")
        };

        let impeller = Self {
            impeller_surface: None,
            probe_scratch: None,
            probe_origin: None,
            probe_frames: 0,
            pictures: pictures::PictureCache::default(),
            paragraphs: ParagraphCache::default(),
            resources: Resources::new(),
            raw_image_storage: ResourceManager::new(),
            typography_context: impeller::TypographyContext::new(),
            debug_actions: DebugActions::new(),
            impeller_context: context,
            width: 0,
            height: 0,
            dpi: DEFAULT_DPI,
            display_rotation: DisplayRotation::CW0,
            screenshot: None,
            holes: HashSet::new(),
            framebuffer: 0,
            context: renderer_context,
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
        match display_rotation {
            DisplayRotation::CW0 => {}
            DisplayRotation::CW90 => {
                dlb.translate(width as f32, 0.0);
                dlb.rotate(90.0);
            }
            DisplayRotation::CW180 => {
                dlb.translate(width as f32, height as f32);
                dlb.rotate(180.0);
            }
            DisplayRotation::CW270 => {
                dlb.translate(0.0, height as f32);
                dlb.rotate(-90.0);
            }
        }
        dlb.scale(scalar, scalar);
    }

    #[cfg(feature = "flip-canvas")]
    pub(crate) fn flip_canvas(dlb: &mut DisplayListBuilder, height: &u32) {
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
        let img_key = resource_token.to_image_key();
        let img_key_str = img_key.as_str();
        let image = self.resources.get_image(img_key_str);

        let image: Option<Image> = image.or_else(|| {
            if img_key.starts_with("res-") {
                log::info!("This is a res: {img_key:?}");
            }
            if let Some(raw_image) = self.raw_image_storage.get_resource(*resource_token) {
                // Otherwise, create a new texture for the image.
                log::debug!("Creating texture for key during render {:?}", resource_token);
                if let Some(texture) =
                    create_texture(&self.impeller_context, *width, *height, &raw_image.data)
                {
                    Some(self.resources.add_image(img_key, texture, *width, *height).clone())
                } else {
                    log::error!("Failed to create texture for image {:?}", resource_token);
                    None
                }
            } else {
                None
            }
        });
        image
    }

    /// Records the frame that draws `display_list`. Returns the frame's builder, and what
    /// the frame did with its pictures and with the paragraphs of its texts. Nothing is
    /// drawn here: `render` draws the recorded frame on the surface.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread when the display list holds
    /// an image: the texture of an image that has none yet is created here.
    unsafe fn record_frame(
        &mut self,
        display_list: &[DisplayListEntry],
    ) -> (DisplayListBuilder, pictures::FrameStats, RecordingStats) {
        // External images that a display plane can show learn where they are drawn on the
        // screen, also when they are in a kept picture whose entries are skipped below: their
        // rect under the transforms this frame applies to it (the nodes' own, the dpi scale).
        // The ones on a plane are drawn as holes.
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
                    let Some(backing) = self.resources.external_image_backing(tag) else {
                        continue;
                    };
                    let on_screen = transforms.last().cloned().flatten();
                    backing.place(on_screen.and_then(|m| screen_rect(&m, rect)));
                    if backing.on_plane() {
                        holes.insert(tag.clone());
                    }
                }
                _ => {}
            }
        }
        if holes != self.holes {
            log::info!("External images on display planes: {holes:?}");
            self.pictures.clear();
            self.holes = holes;
        }

        // Probe: the builder of a frame that is drawn on a small surface drops what is
        // outside that surface while the frame is recorded.
        let cull = self.probe_origin.map(|(_, _, width, height)| ImpellerRect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        });
        let mut dlb = DisplayListBuilder::new(cull.as_ref());

        // Clear the surface.
        let mut clear = Paint::new();
        clear.set_color(&ImpellerColor::from_rgba(0.0, 0.0, 0.0, 0.0));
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

        // Probe: the frame is drawn on a surface that shows one rect of it.
        if let Some((x, y, _, _)) = self.probe_origin {
            dlb.translate(-x, -y);
        }
        Self::apply_display_transforms(
            &mut dlb,
            self.width,
            self.height,
            self.dpi,
            self.display_rotation,
        );

        let build_span = tracing::info_span!("build ImpellerDisplayList").entered();
        // The builders: the frame's, and one per picture being recorded (display_list
        // BeginPicture). A picture kept from an earlier frame is drawn from the cache and its
        // entries are skipped (`skipping`: its id and the depth of pictures nested in it).
        let mut builders = vec![dlb];
        // A picture that is recorded again reuses the paragraphs of its last recording for
        // the texts that are the same; so do the entries outside any picture.
        let mut open_pictures: Vec<(u32, u64, ParagraphCache<BuiltParagraphs>)> = Vec::new();
        let mut texts = RecordingStats::default();
        // Probe: the pictures recorded straight into the frame, see BeginPicture.
        let mut inline_pictures: Vec<u32> = Vec::new();
        let mut skipping: Option<(u32, usize)> = None;
        for entry in display_list {
            if let Some((skipped_id, depth)) = skipping.as_mut() {
                match &entry.appearance {
                    DisplayListAppearance::BeginPicture { .. } => *depth += 1,
                    DisplayListAppearance::EndPicture { id } if *depth == 0 && id == skipped_id => {
                        skipping = None;
                    }
                    DisplayListAppearance::EndPicture { .. } => *depth -= 1,
                    _ => {}
                }
                continue;
            }
            let dlb = builders.last_mut().expect("the frame's builder");
            match &entry.appearance {
                DisplayListAppearance::BeginPicture { id, content_hash } => {
                    if let Some(picture) = self.pictures.get(*id, *content_hash) {
                        dlb.draw_display_list(&picture.display_list, 1.0);
                        skipping = Some((*id, 0));
                    } else if self.probe_origin.is_some() {
                        // Probe: a changed picture is recorded straight into the frame, whose
                        // builder drops what is outside the rect. The kept picture stays as
                        // it is.
                        inline_pictures.push(*id);
                    } else {
                        let kept = self.pictures.take(*id).map(|picture| picture.paragraphs);
                        open_pictures.push((*id, *content_hash, kept.unwrap_or_default()));
                        builders.push(DisplayListBuilder::new(None));
                    }
                }
                DisplayListAppearance::EndPicture { id } if inline_pictures.last() == Some(id) => {
                    inline_pictures.pop();
                }
                DisplayListAppearance::EndPicture { id } => {
                    let Some((open_id, content_hash, mut paragraphs)) = open_pictures.pop() else {
                        log::error!("EndPicture {id} without BeginPicture");
                        continue;
                    };
                    if open_id != *id {
                        log::error!("EndPicture {id} closes picture {open_id}");
                    }
                    texts += paragraphs.finish_recording();
                    let recorded = builders.pop().expect("the picture's builder");
                    let picture =
                        Picture { display_list: recorded.create_display_list(), paragraphs };
                    let picture = self.pictures.insert(open_id, content_hash, picture);
                    builders
                        .last_mut()
                        .expect("the frame's builder")
                        .draw_display_list(&picture.display_list, 1.0);
                }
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
                    self.debug_actions.draw_clip_region(dlb, clip_region);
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
                    render_rect(dlb, &squoosh_rect_2_impeller(rect), style, &self.resources);
                }
                DisplayListAppearance::RoundedRect { corner_radius, style, rect, .. } => {
                    render_rounded_rect(
                        dlb,
                        &squoosh_rect_2_impeller(rect),
                        corner_radius,
                        style,
                        &self.resources,
                    );
                }
                DisplayListAppearance::Text { text, style, area } => {
                    render_text(
                        dlb,
                        &self.typography_context,
                        text,
                        style,
                        &self.resources,
                        &squoosh_rect_2_impeller(area),
                        open_pictures.last_mut().map_or(&mut self.paragraphs, |open| &mut open.2),
                    );
                }
                DisplayListAppearance::StyledText { text, style, area } => {
                    render_styled_text(
                        dlb,
                        &self.typography_context,
                        text,
                        style,
                        &self.resources,
                        &squoosh_rect_2_impeller(area),
                        open_pictures.last_mut().map_or(&mut self.paragraphs, |open| &mut open.2),
                    );
                }
                DisplayListAppearance::Path { path, stroke, style } => {
                    let rect = bounds_as_size(entry);
                    render_path(
                        dlb,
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
                        dlb,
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
                            dlb,
                            &self.resources,
                            &rect,
                            path,
                            stroke,
                            style,
                            &self.debug_actions,
                        );
                    } else {
                        render_arc(
                            dlb,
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
                    // # Safety:
                    // The caller of `render` guarantees that the OpenGL context is current.
                    let image =
                        unsafe { self.get_or_create_image_texture(resource_token, width, height) };

                    if let Some(image) = image {
                        draw_image_texture(
                            dlb,
                            width,
                            height,
                            &squoosh_rect_2_impeller(&entry.bounds),
                            fill,
                            opacity,
                            &image,
                        );
                    }
                }
                DisplayListAppearance::ExternalImage { tag, rect, opacity } => {
                    if self.holes.contains(tag) {
                        // A plane under this one shows the image. The hole that lets it through
                        // is drawn inside the node's clip, so rounded corners stay.
                        let mut hole = Paint::new();
                        hole.set_color(&ImpellerColor::from_rgba(0.0, 0.0, 0.0, 0.0));
                        hole.set_blend_mode(ImpellerBlendMode::kImpellerBlendModeSource);
                        dlb.draw_rect(&squoosh_rect_2_impeller(rect), &hole);
                        continue;
                    }
                    match self.resources.get_image(tag) {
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
        drop(build_span);

        texts += self.paragraphs.finish_recording();
        let stats = self.pictures.end_frame();
        log::trace!("pictures: {stats:?}, texts: {texts:?}");
        // HAR_PICTURE_STATS=1: a line every 60 frames, for measuring on a device.
        if picture_stats_enabled() {
            static FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            static SUM: std::sync::Mutex<(u32, u32, RecordingStats)> =
                std::sync::Mutex::new((0, 0, RecordingStats { reused: 0, built: 0 }));
            if let Ok(mut sum) = SUM.lock() {
                sum.0 += stats.hits;
                sum.1 += stats.records;
                sum.2 += texts;
                let frames = FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if frames.is_multiple_of(60) {
                    log::info!(
                        "pictures over 60 frames: {} drawn from the cache, {} recorded, {} kept; \
                         paragraphs: {} reused, {} built",
                        sum.0,
                        sum.1,
                        stats.kept,
                        sum.2.reused,
                        sum.2.built
                    );
                    *sum = (0, 0, RecordingStats::default());
                }
            }
        }
        let dlb = builders.pop().expect("the frame's builder");
        if !builders.is_empty() {
            log::error!("{} pictures without EndPicture", builders.len());
        }
        (dlb, stats, texts)
    }

    /// Drops what was built or recorded so far. Called when a font was registered: a
    /// paragraph is built with the fonts that are registered at that time.
    fn fonts_changed(&mut self) {
        self.pictures.clear();
        self.paragraphs.clear();
    }

    /// Probe: draws `frame`, recorded with the rect of the probe at its origin, into a
    /// framebuffer of the rect's size and copies that into the rect of the renderer's
    /// framebuffer. What is outside the rect stays as the last frame left it.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn draw_rect_of_frame(&mut self, frame: &impeller::DisplayList, probe: PartialProbe) {
        let (w, h) = (probe.w, probe.h);
        if self.probe_scratch.is_none() {
            let (mut fbo, mut color, mut depth_stencil) = (0, 0, 0);
            // SAFETY: The context is current; the objects are made and bound here.
            let status = unsafe {
                gl::GenFramebuffers(1, &mut fbo);
                gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
                gl::GenRenderbuffers(1, &mut color);
                gl::BindRenderbuffer(gl::RENDERBUFFER, color);
                gl::RenderbufferStorage(gl::RENDERBUFFER, gl::RGBA8, w, h);
                gl::FramebufferRenderbuffer(
                    gl::FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    gl::RENDERBUFFER,
                    color,
                );
                gl::GenRenderbuffers(1, &mut depth_stencil);
                gl::BindRenderbuffer(gl::RENDERBUFFER, depth_stencil);
                gl::RenderbufferStorage(gl::RENDERBUFFER, gl::DEPTH24_STENCIL8, w, h);
                for attachment in [gl::DEPTH_ATTACHMENT, gl::STENCIL_ATTACHMENT] {
                    gl::FramebufferRenderbuffer(
                        gl::FRAMEBUFFER,
                        attachment,
                        gl::RENDERBUFFER,
                        depth_stencil,
                    );
                }
                let status = gl::CheckFramebufferStatus(gl::FRAMEBUFFER);
                gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
                gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
                status
            };
            let size = ImpellerISize { width: w as i64, height: h as i64 };
            // SAFETY: `fbo` is a framebuffer of the current context, of that size.
            let surface = unsafe {
                impeller::Surface::create_wrapped_fbo(
                    &self.impeller_context,
                    fbo as u64,
                    ImpellerPixelFormat::kImpellerPixelFormatRGBA8888,
                    &size,
                )
            };
            log::info!(
                "partial probe: rect {probe:?}, framebuffer {fbo} (complete: {}), surface: {}",
                status == gl::FRAMEBUFFER_COMPLETE,
                surface.is_some()
            );
            self.probe_scratch = surface.map(|surface| (fbo, surface));
        }
        let Some((fbo, surface)) = &mut self.probe_scratch else {
            return;
        };
        surface.draw_display_list(frame);
        // SAFETY: The context is current; both framebuffers are its objects.
        unsafe {
            gl::Disable(gl::SCISSOR_TEST);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, *fbo);
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.framebuffer);
            let (x, y) = (probe.x, probe.y);
            gl::BlitFramebuffer(0, 0, w, h, x, y, x + w, y + h, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
        }
    }
}

/// Probe: the rect of the screen that is drawn alone, in pixels from the top left corner, and
/// the number of frames that are drawn in full before.
#[derive(Clone, Copy, Debug)]
struct PartialProbe {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    after: u32,
}

/// Probe: HAR_PARTIAL_PROBE=x,y,w,h,after.
fn partial_probe() -> Option<PartialProbe> {
    static PROBE: std::sync::OnceLock<Option<PartialProbe>> = std::sync::OnceLock::new();
    *PROBE.get_or_init(|| {
        let value = std::env::var("HAR_PARTIAL_PROBE").ok()?;
        let numbers: Vec<i32> = value.split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let [x, y, w, h, after] = numbers[..] else {
            return None;
        };
        Some(PartialProbe { x, y, w, h, after: after as u32 })
    })
}

impl Drop for ImpellerRenderer {
    fn drop(&mut self) {
        // The fields drop after this, in declaration order. Impeller frees GL objects of this
        // renderer's context, which may not be the current one: another display's renderer
        // may have drawn last.
        // SAFETY: A renderer is dropped on the thread that renders with it, where no other
        // thread uses its context.
        if let Err(e) = unsafe { self.context.gl_context.make_current() } {
            log::error!("Dropping a renderer whose GL context cannot be made current: {:?}", e);
        }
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

/// Returns true if HAR_PICTURE_STATS=1 is set: the renderer then logs what a frame kept,
/// recorded and built.
fn picture_stats_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("HAR_PICTURE_STATS").is_ok_and(|v| v == "1"))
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
                            create_texture_from_ktx(&self.impeller_context, bytes)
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
                            create_texture(&self.impeller_context, width, height, &image_bytes)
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
                        create_texture_from_ktx(&self.impeller_context, bytes)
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
                        create_texture(&self.impeller_context, width, height, &image_bytes)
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
            self.fonts_changed();
            Ok(())
        } else {
            Err(HarError::Msg("Failed to register font".to_string()))
        }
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
    #[tracing::instrument(skip_all)]
    unsafe fn render(&mut self, display_list: &[DisplayListEntry]) {
        if self.impeller_surface.is_none() {
            return;
        };

        // Probe: after its first frames only one rect of the screen is drawn. The framebuffer
        // keeps the rest of the last frame. A row of the screen is a row of the framebuffer,
        // and Impeller counts the rows of a surface from the other end.
        self.probe_frames += 1;
        let probe = partial_probe().filter(|probe| self.probe_frames > probe.after);
        self.probe_origin = probe.map(|probe| {
            let y = self.height as i32 - probe.y - probe.h;
            (probe.x as f32, y as f32, probe.w as f32, probe.h as f32)
        });

        // SAFETY: The caller made the renderer's GL context current.
        let (dlb, _, _) = unsafe { self.record_frame(display_list) };
        let draw_span = tracing::info_span!("Create and draw ImpellerDisplayList").entered();
        let dl = dlb.create_display_list();
        if let Some(probe) = probe {
            // SAFETY: The caller made the renderer's GL context current.
            unsafe { self.draw_rect_of_frame(&dl, probe) };
        } else if let Some(surface) = &mut self.impeller_surface {
            surface.draw_display_list(&dl);
        }
        drop(draw_span);

        if let Some(pixels) = &mut self.screenshot {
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
                    gl::RGBA as i32,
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

                // Blit from the framebuffer that was drawn into to our new FBO, to resolve MSAA
                // if necessary. That is not framebuffer 0 when the context draws into a
                // framebuffer object of its own.
                gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.framebuffer);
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

                // Restore the framebuffer that is drawn into, and clean up.
                gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
                gl::DeleteTextures(1, &texture);
                gl::DeleteFramebuffers(1, &fbo);
            }
        }

        let swap_span = tracing::info_span!("Swap buffers").entered();

        // SAFETY: The OpenGL context was made current at the beginning of this function,
        // fulfilling the requirement for swap_buffers to be called with an active context.
        unsafe {
            if !self.context.gl_context.swap_buffers() {
                log::error!("Failed to swap buffers");
            }
        }

        drop(swap_span);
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
        // recorded for the old surface and transforms
        self.pictures.clear();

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

        // Wrap a new Impeller surface around the current FBO.
        log::info!("Creating Impeller surface for FBO {} ({}x{})", fbo, self.width, self.height);
        self.framebuffer = fbo as gl::types::GLuint;

        // # Safety:
        // The FBO handle is obtained from the current OpenGL context, and
        // the size is derived from the Renderer's width and height, which
        // are guaranteed to be valid.
        self.impeller_surface = unsafe {
            impeller::Surface::create_wrapped_fbo(
                &self.impeller_context,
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
        display_list: &[DisplayListEntry],
    ) -> Result<(), HarError> {
        for entry in display_list {
            if let DisplayListAppearance::Image { name, .. } = &entry.appearance {
                if let Some(resource) = self.raw_image_storage.get_resource(*name) {
                    log::trace!(
                        "Found resource for {name:?}: {resource:?}. Storage: {:p}",
                        &self.raw_image_storage
                    );
                    // Check if a texture for this key has already been created.
                    if let Some(mut texture) =
                        self.resources.get_image(name.to_image_key().as_str())
                    {
                        // If the existing texture has the correct dimensions,
                        // update it with the new image data, but only if it is dirty.
                        if texture.width == resource.width && texture.height == resource.height {
                            if !texture.is_dirty {
                                log::trace!("Image is already loaded {name:?} but not dirty.");
                                continue;
                            }
                            log::debug!("Updating texture for key {:?}", name);

                            // # Safety:
                            // The `data` pointer is valid for the duration of this loop iteration,
                            // and the `texture` is a valid Impeller texture. The dimensions match
                            // the existing texture, so no reallocation is needed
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
                            continue;
                        }
                    }

                    // Otherwise, create a new texture for the image.
                    log::debug!("Creating texture for key {:?}: {resource:?}", name);
                    if let Some(texture) = create_texture(
                        &self.impeller_context,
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
                } else {
                    log::warn!(
                        "Image {name:?} not found for {entry:?}. Resource manager: {:?}",
                        self.raw_image_storage
                    );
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
        fn attach_backing(
            image: &Image,
            backing: &mut Arc<dyn ExternalImage>,
        ) -> Result<(), HarError> {
            // Fetch the OpenGL texture handle from the Impeller Texture and bind it
            // to the current context.
            // # Safety: The OpenGL texture handle is only used to update the EGLImage
            // backing of the texture, and then the current OpenGL texture is rebound
            // to nothing.
            unsafe {
                let tex_handle = image.texture.get_opengl_handle();
                gl::BindTexture(gl::TEXTURE_2D, tex_handle as u32);

                // Attach the external image as the image target for this texture.
                backing.bind_texture_backing().map_err(|e| HarError::Msg(format!("{:?}", e)))?;

                // Unbind the texture.
                gl::BindTexture(gl::TEXTURE_2D, 0);
            }
            Ok(())
        }

        let tag = external_image.tag().to_string();
        let width = external_image.width();
        let height = external_image.height();

        // Make the Renderer's GL context current before manipulating the EGLImage
        // backing.
        // # Safety: All renderer contexts only run on the looper thread. No other thread has
        // access to any renderer context, so this is safe.
        unsafe {
            self.make_current().map_err(|e| HarError::Msg(e.to_string()))?;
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
            attach_backing(stored_image, &mut external_image)?;
            let old_backing = self.resources.replace_external_image_backing(&tag, external_image);
            drop(old_backing);

            Ok(())
        } else {
            log::trace!("Creating external image: {} {}x{}", &tag, width, height);

            // Create a new Impeller image and associate it with the given backing data.
            // SAFETY: The OpenGL texture handle is only used to create a new Impeller
            // Texture, and then the current OpenGL texture is unbound.
            unsafe {
                let mut texture_handle: gl::types::GLuint = 0;
                gl::GenTextures(1, &mut texture_handle);
                gl::BindTexture(gl::TEXTURE_2D, texture_handle as u32);

                external_image.bind_texture_backing()?;

                let texture_descriptor = ImpellerTextureDescriptor {
                    pixel_format: ImpellerPixelFormat::kImpellerPixelFormatRGBA8888,
                    size: ImpellerISize { width: width as i64, height: height as i64 },
                    mip_count: 1,
                };

                if let Some(texture) = impeller::Texture::create_with_opengl_texture_handle(
                    &self.impeller_context,
                    &texture_descriptor,
                    texture_handle as u64,
                ) {
                    // TODO refactor so the clippy allow is no longer needed.
                    #[allow(clippy::arc_with_non_send_sync)]
                    let image =
                        Image { texture: Arc::new(texture), width, height, is_dirty: false };
                    // A kept picture that draws the tag holds the old texture: recorded again.
                    if self.resources.get_external_image(&tag).is_some() {
                        self.pictures.clear();
                    }
                    self.resources.add_external_image(tag, image, external_image);
                } else {
                    log::error!("Failed to create texture for external image '{}'", tag);
                }
            }
            Ok(())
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
            self.context.gl_context.make_current().map_err(|e| HarError::Msg(e.to_string()))?;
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
        // Just verify struct construction
        let mut context = RendererGLContext { gl_context: Box::new(MockGLContext) };
        // SAFETY: Calling swap_buffers on a mock implementation is safe in this test context.
        unsafe {
            // Should be safe to call on mock (mock returns true/false depending on impl)
            assert!(context.gl_context.swap_buffers());
        }
    }

    #[test]
    fn test_get_gl_proc_address_safety() {
        let renderer_context = RendererGLContext { gl_context: Box::new(MockGLContext) };
        let user_data = &renderer_context as *const RendererGLContext as *mut std::ffi::c_void;
        let name = std::ffi::CString::new("glGetString").unwrap();

        // SAFETY: get_gl_proc_address handles pointer dereference and string creation safely
        // given valid inputs,
        // and we provide valid pointers here.
        let ptr = unsafe { get_gl_proc_address(name.as_ptr(), user_data) };
        assert!(ptr.is_null()); // Mock returns null
    }

    /// Counts the symbols it is asked for and the times it is made current.
    struct CountingGLContext {
        resolved: Arc<std::sync::atomic::AtomicUsize>,
        current_made: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl CountingGLContext {
        fn new() -> Self {
            Self { resolved: Arc::default(), current_made: Arc::default() }
        }
    }

    // SAFETY: Nothing is resolved (null) and no GL is called.
    unsafe impl GLContext for CountingGLContext {
        fn resolve_symbol(&self, _name: &str) -> *const std::ffi::c_void {
            self.resolved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            std::ptr::null()
        }

        unsafe fn make_current(&self) -> Result<(), har_platform_api::graphics::GLContextError> {
            self.current_made.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        }

        unsafe fn swap_buffers(&mut self) -> bool {
            true
        }

        fn get_egl_display(&self) -> Option<HarGlDisplay> {
            None
        }
    }

    #[test]
    fn test_impeller_reaches_the_gl_context_after_the_renderer_moved() {
        let counting = CountingGLContext::new();
        let resolved = counting.resolved.clone();
        let context = Box::new(RendererGLContext { gl_context: Box::new(counting) });
        let user_data = context.user_data();
        // The renderer is built from its fields and returned: the box moves, its content
        // stays where Impeller's pointer points.
        let mut renderer = ImpellerRenderer::default();
        renderer.context = context;
        let moved = vec![renderer];

        let name = std::ffi::CString::new("glGetString").unwrap();
        // SAFETY: `user_data` points to the RendererGLContext that `moved` owns.
        unsafe { get_gl_proc_address(name.as_ptr(), user_data) };
        assert_eq!(resolved.load(std::sync::atomic::Ordering::Relaxed), 1);
        drop(moved);
    }

    #[test]
    fn test_a_second_renderer_does_not_load_the_gl_entry_points() {
        // Whatever ran first in this process, the entry points are settled after this call.
        load_gl_entry_points(&MockGLContext);
        let counting = CountingGLContext::new();
        let resolved = counting.resolved.clone();
        assert!(!load_gl_entry_points(&counting));
        assert_eq!(resolved.load(std::sync::atomic::Ordering::Relaxed), 0);
    }

    #[test]
    fn test_a_renderer_makes_its_context_current_before_it_drops() {
        let counting = CountingGLContext::new();
        let current_made = counting.current_made.clone();
        let mut renderer = ImpellerRenderer::default();
        renderer.context = Box::new(RendererGLContext { gl_context: Box::new(counting) });
        drop(renderer);
        assert_eq!(current_made.load(std::sync::atomic::Ordering::Relaxed), 1);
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
            name: Some("test".to_string()),
            appearance: DisplayListAppearance::Rect { rect, style: Default::default() },
        };
        let size_rect = bounds_as_size(&entry);
        assert_eq!(size_rect.x, 0.0);
        assert_eq!(size_rect.y, 0.0);
        assert_eq!(size_rect.width, 100.0);
        assert_eq!(size_rect.height, 200.0);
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

#[cfg(test)]
mod record_frame_tests {
    use super::*;
    use crate::renderer::pictures::FrameStats;
    use squoosh::drawable::style::Background;
    use squoosh::drawable::style::Style;
    use squoosh::drawable::text::StyledTextRun;

    fn entry(appearance: DisplayListAppearance) -> DisplayListEntry {
        let bounds = Rect::new(0.0, 0.0, 200.0, 40.0);
        DisplayListEntry {
            bounds,
            absolute_bounds: bounds,
            appearance,
            name: None,
            interactive: false,
        }
    }

    /// A style whose texts are built: opaque, with a font family and a solid color.
    fn text_style() -> Arc<Style> {
        Arc::new(Style {
            text_color: Background::Solid(har_types::Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }),
            font_family: Some("sans-serif".to_string()),
            font_size: 16.0,
            opacity: 1.0,
            ..Style::default()
        })
    }

    fn text(text: &str) -> DisplayListEntry {
        entry(DisplayListAppearance::Text {
            area: Rect::new(0.0, 0.0, 200.0, 40.0),
            text: text.to_string(),
            style: text_style(),
        })
    }

    fn styled_text(text: &str) -> DisplayListEntry {
        let style = text_style();
        let run = StyledTextRun {
            text: text.to_string(),
            style: squoosh::drawable::text::TextStyle {
                text_color: style.text_color.clone(),
                font_size: style.font_size,
                font_family: style.font_family.clone(),
                font_weight: style.font_weight,
                font_style: style.font_style,
                letter_spacing: 0.0,
                line_height: style.line_height.clone(),
                text_decoration: style.text_decoration,
            },
        };
        entry(DisplayListAppearance::StyledText {
            area: Rect::new(0.0, 0.0, 200.0, 40.0),
            text: vec![run],
            style,
        })
    }

    fn rect() -> DisplayListEntry {
        let rect = Rect::new(0.0, 0.0, 200.0, 40.0);
        entry(DisplayListAppearance::Rect { rect, style: Default::default() })
    }

    fn picture(id: u32, content_hash: u64, inside: Vec<DisplayListEntry>) -> Vec<DisplayListEntry> {
        let mut entries = vec![entry(DisplayListAppearance::BeginPicture { id, content_hash })];
        entries.extend(inside);
        entries.push(entry(DisplayListAppearance::EndPicture { id }));
        entries
    }

    /// Records `list` as one frame. Returns what the frame did with its pictures and with
    /// the paragraphs of its texts.
    fn record(
        renderer: &mut ImpellerRenderer,
        list: Vec<DisplayListEntry>,
    ) -> (FrameStats, RecordingStats) {
        // SAFETY: The lists of these tests hold no image, so nothing here needs a GL context.
        let (_, of_pictures, of_texts) = unsafe { renderer.record_frame(&list) };
        (of_pictures, of_texts)
    }

    fn picture_stats(kept: usize, hits: u32, records: u32) -> FrameStats {
        FrameStats { kept, hits, records }
    }

    fn text_stats(reused: u32, built: u32) -> RecordingStats {
        RecordingStats { reused, built }
    }

    #[test]
    fn a_picture_is_recorded_again_only_when_its_hash_changed() {
        let mut renderer = ImpellerRenderer::default();
        let frame = |hash: u64| picture(1, hash, vec![rect()]);

        assert_eq!(record(&mut renderer, frame(10)).0, picture_stats(1, 0, 1));
        assert_eq!(record(&mut renderer, frame(10)).0, picture_stats(1, 1, 0));
        assert_eq!(record(&mut renderer, frame(11)).0, picture_stats(1, 0, 1));
        assert_eq!(record(&mut renderer, frame(11)).0, picture_stats(1, 1, 0));

        // a picture inside it: recorded with it the first time, kept when only the outer
        // one changed
        let nested = |outer: u64, inner: u64| {
            let mut inside = vec![rect()];
            inside.extend(picture(2, inner, vec![rect()]));
            picture(1, outer, inside)
        };
        assert_eq!(record(&mut renderer, nested(12, 20)).0, picture_stats(2, 0, 2));
        assert_eq!(record(&mut renderer, nested(13, 20)).0, picture_stats(2, 1, 1));
        assert_eq!(record(&mut renderer, nested(14, 21)).0, picture_stats(2, 0, 2));

        // a frame that does not mention a picture drops it
        assert_eq!(record(&mut renderer, vec![rect()]).0, picture_stats(0, 0, 0));
        assert_eq!(record(&mut renderer, frame(11)).0, picture_stats(1, 0, 1));
    }

    #[test]
    fn a_picture_recorded_again_reuses_the_paragraphs_of_its_texts() {
        let mut renderer = ImpellerRenderer::default();
        let frame = |hash: u64, inside: Vec<DisplayListEntry>| {
            let mut list = vec![text("outside")];
            list.extend(picture(1, hash, inside));
            list
        };

        let first = record(&mut renderer, frame(10, vec![text("a"), styled_text("b")]));
        assert_eq!(first, (picture_stats(1, 0, 1), text_stats(0, 3)));
        // the picture is drawn from the cache: only the text outside it is asked for
        let kept = record(&mut renderer, frame(10, vec![text("a"), styled_text("b")]));
        assert_eq!(kept, (picture_stats(1, 1, 0), text_stats(1, 0)));
        // one of its texts changed
        let changed = record(&mut renderer, frame(11, vec![text("a"), styled_text("c")]));
        assert_eq!(changed, (picture_stats(1, 0, 1), text_stats(2, 1)));
        let again = record(&mut renderer, frame(12, vec![text("a"), styled_text("c"), rect()]));
        assert_eq!(again, (picture_stats(1, 0, 1), text_stats(3, 0)));
        // what a recording does not draw is not kept for the one after it
        let without = record(&mut renderer, frame(13, vec![styled_text("c")]));
        assert_eq!(without, (picture_stats(1, 0, 1), text_stats(2, 0)));
        let with = record(&mut renderer, frame(14, vec![text("a"), styled_text("c")]));
        assert_eq!(with, (picture_stats(1, 0, 1), text_stats(2, 1)));
        // the text outside every picture, changed
        let mut other = frame(14, vec![text("a"), styled_text("c")]);
        other[0] = text("another");
        assert_eq!(record(&mut renderer, other), (picture_stats(1, 1, 0), text_stats(0, 1)));
    }

    #[test]
    fn a_nested_picture_keeps_the_paragraphs_of_its_own_texts() {
        let mut renderer = ImpellerRenderer::default();
        let frame = |outer: u64, outer_text: &str, inner: u64, inner_text: &str| {
            let mut inside = vec![text(outer_text)];
            inside.extend(picture(2, inner, vec![text("i"), text(inner_text)]));
            inside.push(text("after"));
            picture(1, outer, inside)
        };

        let first = record(&mut renderer, frame(10, "o", 20, "j"));
        assert_eq!(first, (picture_stats(2, 0, 2), text_stats(0, 4)));
        // only the outer picture changed: the inner one is drawn from the cache, and the
        // text after it is one of the outer picture
        let outer = record(&mut renderer, frame(11, "p", 20, "j"));
        assert_eq!(outer, (picture_stats(2, 1, 1), text_stats(1, 1)));
        // the inner picture changed after that: its other text is still kept with it
        let inner = record(&mut renderer, frame(12, "p", 21, "k"));
        assert_eq!(inner, (picture_stats(2, 0, 2), text_stats(3, 1)));
    }

    #[test]
    fn a_changed_set_of_fonts_drops_what_was_built_or_recorded() {
        let mut renderer = ImpellerRenderer::default();
        let frame = || {
            let mut list = vec![text("outside")];
            list.extend(picture(1, 10, vec![text("a")]));
            list
        };
        assert_eq!(record(&mut renderer, frame()), (picture_stats(1, 0, 1), text_stats(0, 2)));
        assert_eq!(record(&mut renderer, frame()), (picture_stats(1, 1, 0), text_stats(1, 0)));

        renderer.fonts_changed();
        assert_eq!(record(&mut renderer, frame()), (picture_stats(1, 0, 1), text_stats(0, 2)));
    }
}
