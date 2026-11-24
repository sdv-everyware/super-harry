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
use crate::renderer::damage::damage;
use crate::renderer::damage::Damage;
use crate::renderer::damage::Reason;
use crate::renderer::damage::ScreenRect;
use crate::renderer::damage::DEBUG_OUTLINE_WIDTH;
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

/// How `record_frame` records a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Recording {
    /// The whole frame, for the renderer's surface.
    Whole,
    /// A part of the frame, for a surface that shows only that part: the frame is moved by
    /// `origin` on that surface, and what is outside `cull` (x, y, width and height on that
    /// surface) is dropped while the frame is recorded. A picture that changed since the
    /// last frame (`changed_pictures`) is recorded straight into the frame, so that the
    /// part of it outside `cull` is dropped too. Any other picture is drawn from the cache,
    /// or recorded into it.
    Part { origin: (f32, f32), cull: [f32; 4] },
    /// The whole frame with nothing kept and nothing reused, for a check: what the frame
    /// has to look like.
    Reference,
}

/// A picture whose entries are being recorded.
struct OpenPicture {
    id: u32,
    content_hash: u64,
    paragraphs: ParagraphCache<BuiltParagraphs>,
    /// The picture is recorded straight into what is around it, not into a display list of
    /// its own.
    inline: bool,
    /// For an inline picture: the hash and the display list that were kept for it, and are
    /// kept on.
    kept: (u64, Option<impeller::DisplayList>),
    /// A text of the picture reaches beyond its rect.
    text_beyond: bool,
}

/// A framebuffer of the renderer's own, with the surface that draws into it.
struct Scratch {
    width: i32,
    height: i32,
    framebuffer: gl::types::GLuint,
    renderbuffers: [gl::types::GLuint; 2],
    surface: impeller::Surface,
    /// The frame that used it last.
    used: u64,
}

/// What the frames did since the last line of the statistics.
#[derive(Clone, Copy, Debug, Default)]
struct FrameCounts {
    /// All frames, never reset.
    total: u64,
    whole: u32,
    part: u32,
    unchanged: u32,
    /// The pixels drawn by the frames drawn in part.
    part_pixels: i64,
    checked: u32,
    differing: u32,
    /// The pixels of the checked frames that are off by one in a channel.
    off_by_one: u64,
    /// The frames drawn in full, by the reason.
    reasons: [(u32, Option<Reason>); Reason::COUNT],
}

/// A recorded picture, with the paragraphs of its texts for the next time it is recorded.
struct Picture {
    /// None for a picture that so far was only recorded straight into a part of a frame:
    /// only its paragraphs are kept. The next frame that does not record it straight into
    /// itself records it into the cache.
    display_list: Option<impeller::DisplayList>,
    paragraphs: ParagraphCache<BuiltParagraphs>,
    /// A text of the picture reached beyond its rect when the picture was recorded last
    /// (`render_text`): what the text draws is not bounded by its rect.
    text_beyond: bool,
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
    /// The framebuffers a part of a frame is drawn into, a few sizes of them (`draw_part`).
    scratches: Vec<Scratch>,
    /// The framebuffer a reference frame is drawn into (`check_frame`).
    reference: Option<Scratch>,
    /// The display list of the frame the framebuffer shows, kept while frames may be drawn
    /// in part.
    shown: Option<Vec<DisplayListEntry>>,
    /// Something changed what the display list that is shown draws: the next frame is drawn
    /// in full.
    repaint_whole: bool,
    /// Frames are drawn in part where the GL context keeps the last frame
    /// (HAR_PARTIAL_REPAINT=1).
    partial_repaint: bool,
    /// The pictures whose content the frame being drawn changed (`damage`).
    changed_pictures: Vec<u32>,
    /// A text outside any picture reached beyond its rect in the last frame recorded.
    text_beyond_outside: bool,
    /// The part of a frame recorded last holds a text that reaches beyond its rect, in a
    /// picture that changed or outside any picture: the part may be too small.
    text_beyond_in_part: bool,
    /// What the frames did, for the statistics.
    frames: FrameCounts,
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
            scratches: Vec::new(),
            reference: None,
            shown: None,
            repaint_whole: true,
            partial_repaint: false,
            changed_pictures: Vec::new(),
            text_beyond_outside: false,
            text_beyond_in_part: false,
            frames: FrameCounts::default(),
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
        // What the same display list draws can change: the next frame is drawn in full.
        self.repaint_whole = true;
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
            scratches: Vec::new(),
            reference: None,
            shown: None,
            repaint_whole: true,
            partial_repaint: partial_repaint_enabled(),
            changed_pictures: Vec::new(),
            text_beyond_outside: false,
            text_beyond_in_part: false,
            frames: FrameCounts::default(),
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
                    // The same display list draws an image it did not draw before.
                    self.repaint_whole = true;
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

    /// External images that a display plane can show learn where they are drawn on the
    /// screen, also when they are in a kept picture whose entries are skipped: their rect
    /// under the transforms the frame applies to it (the nodes' own, the dpi scale). The
    /// ones on a plane are drawn as holes. Returns true when the set of holes changed: what
    /// was recorded or drawn before does not fit any more.
    fn place_external_images(&mut self, display_list: &[DisplayListEntry]) -> bool {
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
        if holes == self.holes {
            return false;
        }
        log::info!("External images on display planes: {holes:?}");
        self.forget_what_was_drawn();
        self.holes = holes;
        true
    }

    /// Records the frame that draws `display_list`, as `recording` says. Returns the frame's
    /// builder, and what the frame did with its pictures and with the paragraphs of its
    /// texts. Nothing is drawn here: `render` draws the recorded frame on a surface.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread when the display list holds
    /// an image: the texture of an image that has none yet is created here.
    unsafe fn record_frame(
        &mut self,
        display_list: &[DisplayListEntry],
        recording: Recording,
    ) -> (DisplayListBuilder, pictures::FrameStats, RecordingStats) {
        let reference = recording == Recording::Reference;
        // The builder of a part of a frame drops what is outside the part while the frame is
        // recorded: Impeller is given only what the part shows.
        let cull = match recording {
            Recording::Part { cull: [x, y, width, height], .. } => {
                Some(ImpellerRect { x, y, width, height })
            }
            _ => None,
        };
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

        if let Recording::Part { origin: (x, y), .. } = recording {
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
        let mut open_pictures: Vec<OpenPicture> = Vec::new();
        let mut texts = RecordingStats::default();
        // The texts of a reference frame outside any picture: built for it alone.
        let mut reference_paragraphs = ParagraphCache::default();
        let mut text_beyond_outside = false;
        if !reference {
            self.text_beyond_in_part = false;
        }
        let mut skipping: Option<(u32, usize)> = None;
        for entry in display_list {
            if let Some((skipped_id, depth)) = skipping.as_mut() {
                match &entry.appearance {
                    DisplayListAppearance::BeginPicture { id, .. } => {
                        // A picture inside a kept one is kept with it.
                        self.pictures.keep(*id);
                        *depth += 1;
                    }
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
                    let (id, content_hash) = (*id, *content_hash);
                    let kept = if reference { None } else { self.pictures.get(id, content_hash) };
                    if let Some(display_list) =
                        kept.and_then(|picture| picture.display_list.as_ref())
                    {
                        dlb.draw_display_list(display_list, 1.0);
                        skipping = Some((id, 0));
                        continue;
                    }
                    let inline = match recording {
                        Recording::Whole => false,
                        Recording::Part { .. } => self.changed_pictures.contains(&id),
                        Recording::Reference => true,
                    };
                    let taken = if reference { None } else { self.pictures.take(id) };
                    let (kept, paragraphs) = match taken {
                        Some((hash, picture)) => ((hash, picture.display_list), picture.paragraphs),
                        None => ((0, None), ParagraphCache::default()),
                    };
                    let text_beyond = false;
                    open_pictures.push(OpenPicture {
                        id,
                        content_hash,
                        paragraphs,
                        inline,
                        kept,
                        text_beyond,
                    });
                    if !inline {
                        builders.push(DisplayListBuilder::new(None));
                    }
                }
                DisplayListAppearance::EndPicture { id } => {
                    let Some(mut open) = open_pictures.pop() else {
                        log::error!("EndPicture {id} without BeginPicture");
                        continue;
                    };
                    if open.id != *id {
                        log::error!("EndPicture {id} closes picture {}", open.id);
                    }
                    let (open_id, content_hash) = (open.id, open.content_hash);
                    texts += open.paragraphs.finish_recording();
                    if open.inline {
                        // The picture stays as it was kept, with the paragraphs of this
                        // recording. Nothing of a reference frame is kept.
                        if !reference {
                            let (hash, display_list) = open.kept;
                            let (paragraphs, text_beyond) = (open.paragraphs, open.text_beyond);
                            let picture = Picture { display_list, paragraphs, text_beyond };
                            self.pictures.put_back(open_id, hash, picture);
                            // A picture is inline in a part because it changed.
                            self.text_beyond_in_part |= text_beyond;
                        }
                        continue;
                    }
                    let (paragraphs, text_beyond) = (open.paragraphs, open.text_beyond);
                    let recorded = builders.pop().expect("the picture's builder");
                    let display_list = recorded.create_display_list();
                    builders
                        .last_mut()
                        .expect("the frame's builder")
                        .draw_display_list(&display_list, 1.0);
                    let picture =
                        Picture { display_list: Some(display_list), paragraphs, text_beyond };
                    self.pictures.insert(open_id, content_hash, picture);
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
                    let beyond = render_text(
                        dlb,
                        &self.typography_context,
                        text,
                        style,
                        &self.resources,
                        &squoosh_rect_2_impeller(area),
                        match open_pictures.last_mut() {
                            Some(open) => &mut open.paragraphs,
                            None if reference => &mut reference_paragraphs,
                            None => &mut self.paragraphs,
                        },
                    );
                    match open_pictures.last_mut() {
                        Some(open) => open.text_beyond |= beyond,
                        None => text_beyond_outside |= beyond,
                    }
                }
                DisplayListAppearance::StyledText { text, style, area } => {
                    let beyond = render_styled_text(
                        dlb,
                        &self.typography_context,
                        text,
                        style,
                        &self.resources,
                        &squoosh_rect_2_impeller(area),
                        match open_pictures.last_mut() {
                            Some(open) => &mut open.paragraphs,
                            None if reference => &mut reference_paragraphs,
                            None => &mut self.paragraphs,
                        },
                    );
                    match open_pictures.last_mut() {
                        Some(open) => open.text_beyond |= beyond,
                        None => text_beyond_outside |= beyond,
                    }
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
                    paint.set_stroke_width(DEBUG_OUTLINE_WIDTH);
                    paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
                    dlb.draw_rect(&squoosh_rect_2_impeller(rect), &paint);
                }
            }
        }
        drop(build_span);

        if reference {
            // Nothing of a reference frame is kept or counted.
            let dlb = builders.swap_remove(0);
            return (dlb, pictures::FrameStats::default(), RecordingStats::default());
        }
        texts += self.paragraphs.finish_recording();
        self.text_beyond_outside = text_beyond_outside;
        self.text_beyond_in_part |= text_beyond_outside;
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
        self.forget_what_was_drawn();
        self.paragraphs.clear();
    }

    /// Drops the recorded pictures and has the next frame drawn in full: something changed
    /// what the same display list draws.
    fn forget_what_was_drawn(&mut self) {
        self.pictures.clear();
        self.repaint_whole = true;
    }

    /// Returns true if a frame may draw only a part of the screen on top of the frame the
    /// framebuffer shows.
    fn draws_in_part(&self) -> bool {
        // `part_of` takes a row of the screen for a row of the framebuffer, which holds
        // with the canvas flipped only. A screenshot reads the frame from a surface of its
        // own, which holds no frame before.
        cfg!(feature = "flip-canvas")
            && self.partial_repaint
            && self.context.gl_context.keeps_frame()
            && self.screenshot.is_none()
    }

    /// Returns what the frame for `display_list` has to draw: all of the screen, or, when
    /// the framebuffer keeps the last frame, the part of the screen in which the list
    /// differs from the one that is shown. `holes_changed`: an external image moved to a
    /// display plane or back since the last frame.
    fn find_damage(&mut self, display_list: &[DisplayListEntry], holes_changed: bool) -> Damage {
        let partial = self.draws_in_part();
        let found = match &self.shown {
            Some(shown) if partial && !self.repaint_whole && !holes_changed => {
                // As `record_frame` draws them: by the holes found for this frame.
                let (resources, holes) = (&self.resources, &self.holes);
                let is_drawn = |tag: &str| {
                    resources.external_image_backing(tag).is_some() && !holes.contains(tag)
                };
                let to_screen = screen_transform(self.dpi, self.display_rotation);
                let screen = (self.width, self.height);
                let changed = &mut self.changed_pictures;
                damage(shown, display_list, to_screen, screen, &is_drawn, changed)
            }
            _ => Damage::Whole(Reason::NoLastFrame),
        };
        // Before the frame is recorded: what the recording finds (a texture made for an
        // image) is for the next frame.
        self.repaint_whole = false;
        self.limited(found)
    }

    /// Remembers `display_list` as the one the framebuffer shows, after a frame that drew
    /// `drawn` of it.
    fn frame_shown(&mut self, display_list: &[DisplayListEntry], drawn: Damage) {
        match drawn {
            _ if !self.draws_in_part() => self.shown = None,
            // The list that is shown draws the same on the screen: it stays.
            Damage::Nothing => {}
            _ => {
                let shown = self.shown.get_or_insert_with(Vec::new);
                shown.clear();
                shown.extend_from_slice(display_list);
            }
        }
    }

    /// Returns what a frame draws of the damage `found`: the whole screen instead of a rect
    /// when drawing the rect costs more than that, or when the rect may be too small.
    fn limited(&self, found: Damage) -> Damage {
        let Damage::Rect(rect) = found else {
            return found;
        };
        // Drawing most of the screen in part costs more than drawing all of it.
        if rect.area() * 2 > self.width as i64 * self.height as i64 {
            return Damage::Whole(Reason::MostOfTheScreen);
        }
        // The rect covers the rect of every text that changed, with its font size around
        // it. A text that reached further when it was drawn last is not covered.
        let beyond = |id: &u32| self.pictures.peek(*id).is_some_and(|picture| picture.text_beyond);
        if self.text_beyond_outside || self.changed_pictures.iter().any(beyond) {
            return Damage::Whole(Reason::TextOverflow);
        }
        found
    }

    /// Draws the whole frame for `display_list` on the renderer's surface.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn draw_whole(&mut self, display_list: &[DisplayListEntry]) {
        // SAFETY: The caller made the renderer's GL context current.
        let (dlb, _, _) = unsafe { self.record_frame(display_list, Recording::Whole) };
        let frame = dlb.create_display_list();
        let drawn = match &mut self.impeller_surface {
            Some(surface) => surface.draw_display_list(&frame),
            None => false,
        };
        if !drawn {
            // The framebuffer does not show this frame: the next one is drawn in full.
            self.repaint_whole = true;
        }
    }

    /// Draws the rect `rect` of the frame for `display_list` into the renderer's
    /// framebuffer and leaves the rest of the framebuffer as the last frame drew it.
    /// Returns the reason when it could not; the framebuffer is then unchanged.
    ///
    /// Impeller clears the framebuffer of a surface before it draws, so the rect is drawn
    /// on a surface of its own and copied from there. What is outside the rect is dropped
    /// while the frame is recorded (`Recording::Part`).
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn draw_part(
        &mut self,
        display_list: &[DisplayListEntry],
        rect: ScreenRect,
    ) -> Result<(), Reason> {
        let ((width, height), part) = part_of(rect, self.height);
        // SAFETY: The caller made the renderer's GL context current.
        let (dlb, _, _) = unsafe { self.record_frame(display_list, part) };
        if self.text_beyond_in_part {
            // The rect was found from the rects of the texts: it may not hold this one.
            return Err(Reason::TextOverflow);
        }
        // SAFETY: The caller made the renderer's GL context current.
        let Some(index) = (unsafe { self.scratch(width, height) }) else {
            // Not tried again in every frame.
            log::error!("Frames are drawn in full from now on");
            self.partial_repaint = false;
            return Err(Reason::NotDrawn);
        };
        let frame = dlb.create_display_list();
        let scratch = &mut self.scratches[index];
        if !scratch.surface.draw_display_list(&frame) {
            return Err(Reason::NotDrawn);
        }
        // SAFETY: The context is current; both framebuffers are its objects.
        unsafe {
            gl::Disable(gl::SCISSOR_TEST);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, scratch.framebuffer);
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.framebuffer);
            let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
            gl::BlitFramebuffer(0, 0, w, h, x, y, x + w, y + h, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
        }
        Ok(())
    }

    /// Returns the index in `scratches` of a framebuffer of `width` x `height` pixels, made
    /// now if there is none. The one that was not used for the longest time makes room.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn scratch(&mut self, width: i32, height: i32) -> Option<usize> {
        const KEPT: usize = 4;
        let used = self.frames.total;
        let found = self.scratches.iter().position(|s| (s.width, s.height) == (width, height));
        if let Some(index) = found {
            self.scratches[index].used = used;
            return Some(index);
        }
        if self.scratches.len() >= KEPT {
            let oldest = (0..self.scratches.len()).min_by_key(|index| self.scratches[*index].used);
            if let Some(oldest) = oldest {
                // SAFETY: The caller made the renderer's GL context current.
                unsafe { self.scratches.swap_remove(oldest).delete() };
            }
        }
        // SAFETY: The caller made the renderer's GL context current.
        let mut scratch = unsafe { self.new_scratch(width, height) }?;
        scratch.used = used;
        self.scratches.push(scratch);
        Some(self.scratches.len() - 1)
    }

    /// Makes a framebuffer of `width` x `height` pixels with a surface that draws into it.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn new_scratch(&mut self, width: i32, height: i32) -> Option<Scratch> {
        let (mut framebuffer, mut color, mut depth_stencil) = (0, 0, 0);
        // SAFETY: The context is current; the objects are made and bound here, and the
        // renderer's framebuffer is bound again.
        let complete = unsafe {
            gl::GenFramebuffers(1, &mut framebuffer);
            gl::BindFramebuffer(gl::FRAMEBUFFER, framebuffer);
            gl::GenRenderbuffers(1, &mut color);
            gl::BindRenderbuffer(gl::RENDERBUFFER, color);
            gl::RenderbufferStorage(gl::RENDERBUFFER, gl::RGBA8, width, height);
            gl::FramebufferRenderbuffer(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::RENDERBUFFER,
                color,
            );
            gl::GenRenderbuffers(1, &mut depth_stencil);
            gl::BindRenderbuffer(gl::RENDERBUFFER, depth_stencil);
            gl::RenderbufferStorage(gl::RENDERBUFFER, gl::DEPTH24_STENCIL8, width, height);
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
            status == gl::FRAMEBUFFER_COMPLETE
        };
        let size = ImpellerISize { width: width as i64, height: height as i64 };
        // SAFETY: `framebuffer` is a framebuffer of the current context, of that size.
        let surface = unsafe {
            impeller::Surface::create_wrapped_fbo(
                &self.impeller_context,
                framebuffer as u64,
                ImpellerPixelFormat::kImpellerPixelFormatRGBA8888,
                &size,
            )
        };
        let renderbuffers = [color, depth_stencil];
        match surface {
            Some(surface) if complete => {
                Some(Scratch { width, height, framebuffer, renderbuffers, surface, used: 0 })
            }
            surface => {
                drop(surface);
                log::error!("No framebuffer of {width} x {height} for a part of a frame");
                // SAFETY: The context is current; the objects were made above.
                unsafe {
                    gl::DeleteFramebuffers(1, &framebuffer);
                    gl::DeleteRenderbuffers(2, renderbuffers.as_ptr());
                }
                None
            }
        }
    }

    /// Deletes the framebuffers the renderer made for itself.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn delete_scratches(&mut self) {
        for scratch in self.scratches.drain(..).chain(self.reference.take()) {
            // SAFETY: The caller made the renderer's GL context current.
            unsafe { scratch.delete() };
        }
    }

    /// Counts what a frame drew, and logs the counts every 60 frames when the statistics
    /// are on.
    fn count_frame(&mut self, drawn: Damage) {
        let frames = &mut self.frames;
        frames.total += 1;
        match drawn {
            Damage::Whole(reason) => {
                frames.whole += 1;
                let slot = &mut frames.reasons[reason as usize % Reason::COUNT];
                *slot = (slot.0 + 1, Some(reason));
            }
            Damage::Nothing => frames.unchanged += 1,
            Damage::Rect(rect) => {
                frames.part += 1;
                frames.part_pixels += rect.area();
            }
        }
        if frames.total.is_multiple_of(60) {
            if picture_stats_enabled() {
                let screen = (self.width as i64 * self.height as i64).max(1);
                let share = 100 * frames.part_pixels / (screen * frames.part.max(1) as i64);
                let reasons: Vec<String> = frames
                    .reasons
                    .iter()
                    .filter_map(|(count, reason)| Some(format!("{:?} {count}", (*reason)?)))
                    .collect();
                log::info!(
                    "frames over 60: {} whole ({}), {} in part ({share} % of the screen each), \
                     {} unchanged; checked {}, {} of them differ, {} pixels off by one",
                    frames.whole,
                    reasons.join(", "),
                    frames.part,
                    frames.unchanged,
                    frames.checked,
                    frames.differing,
                    frames.off_by_one
                );
            }
            *frames = FrameCounts { total: frames.total, ..FrameCounts::default() };
        }
    }

    /// Check (HAR_PARTIAL_CHECK=1): draws the frame for `display_list` once more, in full
    /// and with nothing kept or reused, into a framebuffer of its own, and compares the
    /// renderer's framebuffer with it pixel by pixel. `drawn` is what the frame drew.
    ///
    /// # Safety
    ///
    /// The Renderer's GL context must be current on the thread.
    unsafe fn check_frame(&mut self, display_list: &[DisplayListEntry], drawn: Damage) {
        let (width, height) = (self.width as i32, self.height as i32);
        if self.reference.as_ref().is_none_or(|r| (r.width, r.height) != (width, height)) {
            if let Some(old) = self.reference.take() {
                // SAFETY: The caller made the renderer's GL context current.
                unsafe { old.delete() };
            }
            // SAFETY: The caller made the renderer's GL context current.
            self.reference = unsafe { self.new_scratch(width, height) };
        }
        // SAFETY: The caller made the renderer's GL context current.
        let (dlb, _, _) = unsafe { self.record_frame(display_list, Recording::Reference) };
        let frame = dlb.create_display_list();
        let Some(reference) = &mut self.reference else {
            return;
        };
        reference.surface.draw_display_list(&frame);

        let row = width as usize * 4;
        let mut expected = vec![0u8; row * height as usize];
        let mut shown = vec![0u8; row * height as usize];
        // SAFETY: The context is current; each buffer holds width x height pixels of 4 bytes.
        unsafe {
            for (framebuffer, pixels) in
                [(reference.framebuffer, &mut expected), (self.framebuffer, &mut shown)]
            {
                gl::BindFramebuffer(gl::READ_FRAMEBUFFER, framebuffer);
                gl::ReadPixels(
                    0,
                    0,
                    width,
                    height,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    pixels.as_mut_ptr() as *mut std::ffi::c_void,
                );
            }
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.framebuffer);
        }

        self.frames.checked += 1;
        if expected == shown {
            return;
        }
        // Where the two differ: a row of the framebuffer is a row of the screen.
        // A gradient is not the same to the last bit at another place on a surface: a pixel
        // that is off by one in a channel is counted, and only more than that is an error.
        let (mut pixels, mut left, mut top, mut right, mut bottom) = (0, width, height, 0, 0);
        let mut off_by_one = 0;
        let mut first: Vec<String> = Vec::new();
        for (y, (expected, shown)) in expected.chunks(row).zip(shown.chunks(row)).enumerate() {
            if expected == shown {
                continue;
            }
            for (x, (expected, shown)) in expected.chunks(4).zip(shown.chunks(4)).enumerate() {
                if expected != shown {
                    if expected.iter().zip(shown).all(|(a, b)| a.abs_diff(*b) <= 1) {
                        off_by_one += 1;
                        continue;
                    }
                    if first.len() < 4 {
                        first.push(format!("({x}, {y}): {expected:?} is {shown:?}"));
                    }
                    pixels += 1;
                    left = left.min(x as i32);
                    right = right.max(x as i32 + 1);
                    top = top.min(y as i32);
                    bottom = bottom.max(y as i32 + 1);
                }
            }
        }
        self.frames.off_by_one += off_by_one;
        if pixels == 0 {
            return;
        }
        self.frames.differing += 1;
        log::error!(
            "frame {}: {pixels} pixels differ from the frame drawn in full, within x {left}..{right}, \
             y {top}..{bottom}; the frame drew {drawn:?}; the first: {}",
            self.frames.total,
            first.join(", ")
        );
    }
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
            return;
        }
        // SAFETY: The context was made current above.
        unsafe { self.delete_scratches() };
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

/// Returns the size of the framebuffer the rect `rect` of a screen of `screen_height` rows
/// is drawn into, and how the frame is recorded for it.
fn part_of(rect: ScreenRect, screen_height: u32) -> ((i32, i32), Recording) {
    // A few sizes of framebuffers serve every rect.
    const STEP: i32 = 64;
    let rounded = |pixels: i32| (pixels + STEP - 1) / STEP * STEP;
    let (width, height) = (rounded(rect.width), rounded(rect.height));
    // A row of the screen is a row of the framebuffer, counted from the framebuffer's row
    // 0. Impeller counts the rows of a surface from the other end. So the rect lies in the
    // first rows and columns of the framebuffer it is drawn into, which are the last rows
    // of that surface.
    let origin = (rect.x as f32, (screen_height as i32 - rect.y - height) as f32);
    let cull = [0.0, (height - rect.height) as f32, rect.width as f32, rect.height as f32];
    ((width, height), Recording::Part { origin, cull })
}

impl Scratch {
    /// Deletes the framebuffer and its renderbuffers.
    ///
    /// # Safety
    ///
    /// The GL context they were made in must be current on the thread.
    unsafe fn delete(self) {
        let Scratch { framebuffer, renderbuffers, surface, .. } = self;
        drop(surface);
        // SAFETY: The context is current; the objects are its own.
        unsafe {
            gl::DeleteFramebuffers(1, &framebuffer);
            gl::DeleteRenderbuffers(2, renderbuffers.as_ptr());
        }
    }
}

/// Returns true if HAR_PARTIAL_REPAINT=1 is set: a renderer made then draws only the part
/// of the screen that changed, when its GL context keeps the last frame.
fn partial_repaint_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("HAR_PARTIAL_REPAINT").is_ok_and(|v| v == "1"))
}

/// Returns true if HAR_PARTIAL_CHECK=1 is set: every frame of a renderer that draws in part
/// (HAR_PARTIAL_REPAINT=1) is compared with the same frame drawn in full (`check_frame`).
/// For tests on a device, it reads the framebuffer back.
fn partial_check_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("HAR_PARTIAL_CHECK").is_ok_and(|v| v == "1"))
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
        // A kept picture that draws one of these images holds the texture its key had
        // before: recorded again.
        self.forget_what_was_drawn();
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

        // What this frame has to draw: all of it, or, when the framebuffer keeps the last
        // frame, the part of the screen in which its display list differs from the one that
        // is shown.
        let holes_changed = self.place_external_images(display_list);
        let found = self.find_damage(display_list, holes_changed);

        let draw_span = tracing::info_span!("Create and draw ImpellerDisplayList").entered();
        let drawn = match found {
            Damage::Nothing => Damage::Nothing,
            Damage::Rect(rect) => {
                // SAFETY: The caller made the renderer's GL context current.
                match unsafe { self.draw_part(display_list, rect) } {
                    Ok(()) => Damage::Rect(rect),
                    Err(reason) => {
                        // SAFETY: The caller made the renderer's GL context current.
                        unsafe { self.draw_whole(display_list) };
                        Damage::Whole(reason)
                    }
                }
            }
            Damage::Whole(reason) => {
                // SAFETY: The caller made the renderer's GL context current.
                unsafe { self.draw_whole(display_list) };
                Damage::Whole(reason)
            }
        };
        drop(draw_span);
        self.frame_shown(display_list, drawn);
        self.count_frame(drawn);
        if self.draws_in_part() && partial_check_enabled() {
            // SAFETY: The caller made the renderer's GL context current.
            unsafe { self.check_frame(display_list, drawn) };
        }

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
        // What the same display list draws can change: the next frame is drawn in full.
        self.repaint_whole = true;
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
        self.forget_what_was_drawn();
        self.shown = None;
        // SAFETY: The caller made the renderer's GL context current.
        unsafe { self.delete_scratches() };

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
        // What the same display list draws can change: the next frame is drawn in full.
        self.repaint_whole = true;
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
                            // The same display list draws another image now.
                            self.repaint_whole = true;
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
                        // A kept picture that draws the image was recorded without this
                        // texture, or with the one the key had before: recorded again.
                        self.forget_what_was_drawn();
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
                    // A kept picture that draws the tag was recorded with the texture the tag
                    // had before, or with none, when this is the first buffer of the image:
                    // recorded again.
                    self.forget_what_was_drawn();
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
        // What the same display list draws can change: the next frame is drawn in full.
        self.repaint_whole = true;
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

    /// Records `list` as one whole frame. Returns what the frame did with its pictures and
    /// with the paragraphs of its texts.
    fn record(
        renderer: &mut ImpellerRenderer,
        list: Vec<DisplayListEntry>,
    ) -> (FrameStats, RecordingStats) {
        record_as(renderer, list, Recording::Whole)
    }

    fn record_as(
        renderer: &mut ImpellerRenderer,
        list: Vec<DisplayListEntry>,
        recording: Recording,
    ) -> (FrameStats, RecordingStats) {
        // SAFETY: The lists of these tests hold no image, so nothing here needs a GL context.
        let (_, of_pictures, of_texts) = unsafe { renderer.record_frame(&list, recording) };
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
        // a frame that draws the outer one from the cache keeps the one inside it
        assert_eq!(record(&mut renderer, nested(14, 21)).0, picture_stats(2, 1, 0));
        assert_eq!(record(&mut renderer, nested(15, 21)).0, picture_stats(2, 1, 1));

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

    /// A part of a frame: 64 x 64 pixels at the origin of the frame.
    const PART: Recording = Recording::Part { origin: (0.0, 0.0), cull: [0.0, 0.0, 64.0, 64.0] };

    #[test]
    fn a_part_of_a_frame_records_a_changed_picture_straight_into_the_frame() {
        let mut renderer = ImpellerRenderer::default();
        let frame = |outer: u64, outer_text: &str| {
            let mut inside = vec![text(outer_text)];
            inside.extend(picture(2, 20, vec![text("inner")]));
            let mut list = vec![text("outside")];
            list.extend(picture(1, outer, inside));
            list
        };
        let whole = record(&mut renderer, frame(10, "a"));
        assert_eq!(whole, (picture_stats(2, 0, 2), text_stats(0, 3)));

        // Picture 1 changed: it is recorded into the frame and not into the cache, the
        // picture inside it is drawn from the cache.
        renderer.changed_pictures = vec![1];
        let part = record_as(&mut renderer, frame(11, "b"), PART);
        assert_eq!(part, (picture_stats(2, 1, 0), text_stats(1, 1)));
        // It changed again: the paragraphs of the last part are reused.
        let part = record_as(&mut renderer, frame(12, "b"), PART);
        assert_eq!(part, (picture_stats(2, 1, 0), text_stats(2, 0)));

        // A whole frame records it into the cache again, with the paragraphs it has.
        renderer.changed_pictures.clear();
        let whole = record(&mut renderer, frame(12, "b"));
        assert_eq!(whole, (picture_stats(2, 1, 1), text_stats(2, 0)));
        let kept = record(&mut renderer, frame(12, "b"));
        assert_eq!(kept, (picture_stats(2, 1, 0), text_stats(1, 0)));
    }

    #[test]
    fn a_part_of_a_frame_records_a_picture_that_did_not_change_into_the_cache() {
        let mut renderer = ImpellerRenderer::default();
        let frame = || picture(1, 10, vec![text("a")]);
        // not in the cache, and not among the pictures that changed
        let first = record_as(&mut renderer, frame(), PART);
        assert_eq!(first, (picture_stats(1, 0, 1), text_stats(0, 1)));
        let again = record_as(&mut renderer, frame(), PART);
        assert_eq!(again, (picture_stats(1, 1, 0), text_stats(0, 0)));
    }

    #[test]
    fn a_reference_frame_keeps_nothing_and_changes_nothing_that_is_kept() {
        let mut renderer = ImpellerRenderer::default();
        let frame = |hash: u64, content: &str| {
            let mut list = vec![text("outside")];
            list.extend(picture(1, hash, vec![text(content)]));
            list
        };
        let nothing = (FrameStats::default(), RecordingStats::default());
        assert_eq!(record_as(&mut renderer, frame(10, "a"), Recording::Reference), nothing);
        // as the first frame: nothing was kept
        assert_eq!(
            record(&mut renderer, frame(10, "a")),
            (picture_stats(1, 0, 1), text_stats(0, 2))
        );
        // a reference frame of another content between two frames that are the same
        assert_eq!(record_as(&mut renderer, frame(11, "b"), Recording::Reference), nothing);
        assert_eq!(
            record(&mut renderer, frame(10, "a")),
            (picture_stats(1, 1, 0), text_stats(1, 0))
        );
    }

    /// A text entry with an area that no line fits into, whatever fonts the machine has: on
    /// one without fonts a line has no height.
    fn flat_text(text: &str) -> DisplayListEntry {
        let style = Arc::new(Style {
            text_align_vertical: squoosh::drawable::text::TextAlignVertical::Top,
            font_size: 40.0,
            ..(*text_style()).clone()
        });
        entry(DisplayListAppearance::Text {
            area: Rect::new(0.0, 0.0, 2000.0, -100.0),
            text: text.to_string(),
            style,
        })
    }

    #[test]
    fn a_changed_picture_with_a_text_beyond_its_rect_is_not_drawn_in_part() {
        let mut renderer = ImpellerRenderer::default();
        renderer.width = 1920;
        renderer.height = 1080;
        let small = Damage::Rect(ScreenRect { x: 100, y: 100, width: 300, height: 200 });
        let most = Damage::Rect(ScreenRect { x: 0, y: 0, width: 1920, height: 541 });
        let half = Damage::Rect(ScreenRect { x: 0, y: 0, width: 1920, height: 540 });

        // picture 1 holds a text that fits, picture 2 one that does not
        let frame = |second: DisplayListEntry| {
            let mut list = picture(1, 10, vec![text("fits")]);
            list.extend(picture(2, 20, vec![second]));
            list
        };
        record(&mut renderer, frame(flat_text("does not fit")));
        assert_eq!(renderer.limited(Damage::Nothing), Damage::Nothing);
        assert_eq!(renderer.limited(small), small, "no picture changed");
        assert_eq!(renderer.limited(half), half);
        assert_eq!(renderer.limited(most), Damage::Whole(Reason::MostOfTheScreen));
        let whole = Damage::Whole(Reason::OtherEntries);
        assert_eq!(renderer.limited(whole), whole);

        renderer.changed_pictures = vec![1];
        assert_eq!(renderer.limited(small), small, "its text fits its rect");
        renderer.changed_pictures = vec![1, 2];
        assert_eq!(renderer.limited(small), Damage::Whole(Reason::TextOverflow));
        renderer.changed_pictures = vec![3];
        assert_eq!(renderer.limited(small), small, "a picture that is not kept");

        // the text was replaced by one that fits: known after the picture was recorded
        renderer.changed_pictures = vec![2];
        let mut fitting = frame(text("fits now"));
        fitting[3] = entry(DisplayListAppearance::BeginPicture { id: 2, content_hash: 21 });
        record(&mut renderer, fitting);
        assert_eq!(renderer.limited(small), small);
    }

    #[test]
    fn a_part_of_a_frame_tells_of_a_text_beyond_its_rect_in_what_changed() {
        let mut renderer = ImpellerRenderer::default();
        let frame = |hash: u64, first: DisplayListEntry| {
            let mut list = picture(1, hash, vec![first]);
            list.extend(picture(2, 20, vec![flat_text("in a picture that stays")]));
            list
        };
        record(&mut renderer, frame(10, text("fits")));
        assert!(!renderer.text_beyond_in_part);

        // picture 1 changed, its text fits; the text of picture 2 is not asked for
        renderer.changed_pictures = vec![1];
        record_as(&mut renderer, frame(11, text("fits too")), PART);
        assert!(!renderer.text_beyond_in_part);
        // its new text does not fit: the rect of the part may be too small
        record_as(&mut renderer, frame(12, flat_text("does not fit")), PART);
        assert!(renderer.text_beyond_in_part);
        record_as(&mut renderer, frame(13, text("fits again")), PART);
        assert!(!renderer.text_beyond_in_part);

        // a text outside any picture
        let mut outside = frame(13, text("fits again"));
        outside.push(flat_text("outside"));
        record_as(&mut renderer, outside, PART);
        assert!(renderer.text_beyond_in_part);
        let small = Damage::Rect(ScreenRect { x: 0, y: 0, width: 1, height: 1 });
        renderer.width = 1920;
        renderer.height = 1080;
        renderer.changed_pictures.clear();
        assert_eq!(renderer.limited(small), Damage::Whole(Reason::TextOverflow));

        // the next frame has no such text outside its pictures
        record_as(&mut renderer, frame(13, text("fits again")), PART);
        assert!(!renderer.text_beyond_in_part);
        assert_eq!(renderer.limited(small), small);
    }

    /// Runs of text with an area that no line fits into.
    fn flat_styled_text(text: &str) -> DisplayListEntry {
        let mut entry = styled_text(text);
        if let DisplayListAppearance::StyledText { area, .. } = &mut entry.appearance {
            *area = Rect::new(0.0, 0.0, 2000.0, -100.0);
        }
        entry
    }

    #[test]
    fn runs_of_text_beyond_their_rect_are_told_of_as_a_string_is() {
        let mut renderer = ImpellerRenderer::default();
        (renderer.width, renderer.height) = (1920, 1080);
        let small = Damage::Rect(ScreenRect { x: 100, y: 100, width: 300, height: 200 });

        // in a picture
        record(&mut renderer, picture(1, 30, vec![styled_text("fits")]));
        renderer.changed_pictures = vec![1];
        assert_eq!(renderer.limited(small), small);
        record(&mut renderer, picture(1, 31, vec![flat_styled_text("does not fit")]));
        assert_eq!(renderer.limited(small), Damage::Whole(Reason::TextOverflow));

        // outside any picture, in a whole frame and in a part of one
        renderer.changed_pictures.clear();
        record(&mut renderer, vec![styled_text("fits")]);
        assert_eq!(renderer.limited(small), small);
        record(&mut renderer, vec![flat_styled_text("does not fit")]);
        assert_eq!(renderer.limited(small), Damage::Whole(Reason::TextOverflow));
        record_as(&mut renderer, vec![styled_text("fits")], PART);
        assert!(!renderer.text_beyond_in_part);
        record_as(&mut renderer, vec![flat_styled_text("does not fit")], PART);
        assert!(renderer.text_beyond_in_part);
    }

    #[test]
    fn a_reference_frame_leaves_the_texts_outside_the_pictures_as_they_are_kept() {
        let mut renderer = ImpellerRenderer::default();
        let list = || vec![text("a"), styled_text("b")];
        assert_eq!(record(&mut renderer, list()).1, text_stats(0, 2));
        assert_eq!(record(&mut renderer, list()).1, text_stats(2, 0));
        // nothing of it is counted, and what the frames keep stays as it was
        assert_eq!(record_as(&mut renderer, list(), Recording::Reference).1, text_stats(0, 0));
        assert_eq!(record_as(&mut renderer, list(), Recording::Reference).1, text_stats(0, 0));
        assert_eq!(record(&mut renderer, list()).1, text_stats(2, 0));
        // nor does it change what a part of a frame found
        record_as(&mut renderer, vec![flat_text("does not fit")], PART);
        assert!(renderer.text_beyond_in_part);
        record_as(&mut renderer, list(), Recording::Reference);
        assert!(renderer.text_beyond_in_part);
    }

    #[test]
    fn a_part_of_a_frame_keeps_the_paragraphs_of_a_changed_picture_it_never_recorded() {
        let mut renderer = ImpellerRenderer::default();
        let frame = |hash: u64| picture(1, hash, vec![text("a")]);
        renderer.changed_pictures = vec![1];
        let first = record_as(&mut renderer, frame(10), PART);
        assert_eq!(first.1, text_stats(0, 1));
        let again = record_as(&mut renderer, frame(11), PART);
        assert_eq!(again.1, text_stats(1, 0));
    }

    /// A GL context whose framebuffer keeps the last frame.
    struct KeepingGLContext;

    // SAFETY: Nothing is resolved (null) and no GL is called.
    unsafe impl GLContext for KeepingGLContext {
        fn resolve_symbol(&self, _name: &str) -> *const std::ffi::c_void {
            std::ptr::null()
        }

        unsafe fn swap_buffers(&mut self) -> bool {
            true
        }

        fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay> {
            None
        }

        fn keeps_frame(&self) -> bool {
            true
        }
    }

    /// A renderer of a screen of 1920 x 1080 that draws its frames in part.
    fn partial_renderer() -> ImpellerRenderer {
        let mut renderer = ImpellerRenderer::default();
        *renderer.context = RendererGLContext { gl_context: Box::new(KeepingGLContext) };
        renderer.partial_repaint = true;
        (renderer.width, renderer.height) = (1920, 1080);
        renderer
    }

    /// What `render` does with the list of a frame, without the drawing: what the frame has
    /// to draw, and the list as the one that is shown after it.
    fn next_frame(renderer: &mut ImpellerRenderer, list: &[DisplayListEntry]) -> Damage {
        let found = renderer.find_damage(list, false);
        renderer.frame_shown(list, found);
        found
    }

    const NO_LAST_FRAME: Damage = Damage::Whole(Reason::NoLastFrame);

    #[test]
    fn a_frame_draws_the_part_of_the_screen_in_which_its_list_differs() {
        let mut renderer = partial_renderer();
        let list = |width: f32| {
            let rect = Rect::new(0.0, 0.0, width, 40.0);
            vec![entry(DisplayListAppearance::Rect { rect, style: Default::default() })]
        };
        assert_eq!(next_frame(&mut renderer, &list(200.0)), NO_LAST_FRAME, "the first frame");
        assert_eq!(next_frame(&mut renderer, &list(200.0)), Damage::Nothing);
        let part = Damage::Rect(ScreenRect { x: 0, y: 0, width: 302, height: 42 });
        assert_eq!(next_frame(&mut renderer, &list(300.0)), part);
        // compared with the list of the frame before, not with an older one
        assert_eq!(next_frame(&mut renderer, &list(300.0)), Damage::Nothing);
        let part = Damage::Rect(ScreenRect { x: 0, y: 0, width: 302, height: 42 });
        assert_eq!(next_frame(&mut renderer, &list(100.0)), part);

        // the scale of the screen is applied
        renderer.dpi = 2.0 * DEFAULT_DPI;
        assert_eq!(next_frame(&mut renderer, &list(100.0)), Damage::Nothing);
        let part = Damage::Rect(ScreenRect { x: 0, y: 0, width: 602, height: 82 });
        assert_eq!(next_frame(&mut renderer, &list(300.0)), part);

        // most of the screen: all of it (`limited`)
        let most = Damage::Whole(Reason::MostOfTheScreen);
        let large = vec![rect_entry(Rect::new(0.0, 0.0, 900.0, 400.0))];
        assert_eq!(next_frame(&mut renderer, &large), most);
    }

    #[test]
    fn a_frame_is_drawn_in_full_unless_the_framebuffer_keeps_the_last_frame() {
        let list = vec![rect()];
        // a context that does not say that it keeps its frame
        let mut renderer = partial_renderer();
        *renderer.context = RendererGLContext::default();
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        assert!(renderer.shown.is_none(), "no list is kept for nothing");
        // the switch is off
        let mut renderer = partial_renderer();
        renderer.partial_repaint = false;
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        assert!(renderer.shown.is_none());
        assert!(!ImpellerRenderer::default().partial_repaint, "off unless asked for");
        // screenshots are taken of whole frames
        let mut renderer = partial_renderer();
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        renderer.set_screenshots(true);
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        renderer.set_screenshots(false);
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        assert_eq!(next_frame(&mut renderer, &list), Damage::Nothing);
    }

    #[test]
    fn a_frame_is_drawn_in_full_after_what_changes_what_its_list_draws() {
        let mut renderer = partial_renderer();
        let list = vec![rect()];
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME, "the first frame");
        assert_eq!(next_frame(&mut renderer, &list), Damage::Nothing);
        let changes: [(&str, fn(&mut ImpellerRenderer)); 6] = [
            ("rotation", |r| r.set_display_rotation(DisplayRotation::CW0)),
            ("image", |r| r.invalidate_image("key")),
            ("fonts", |r| r.fonts_changed()),
            ("screenshots", |r| r.set_screenshots(false)),
            ("storage", |r| drop(r.replace_raw_image_storage(ResourceManager::default()))),
            ("recorded pictures", |r| r.forget_what_was_drawn()),
        ];
        for (what, change) in changes {
            change(&mut renderer);
            assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME, "{what}");
            assert_eq!(next_frame(&mut renderer, &list), Damage::Nothing, "{what}");
        }

        // an external image moved to a display plane, or back
        assert_eq!(renderer.find_damage(&list, true), NO_LAST_FRAME);
        renderer.frame_shown(&list, NO_LAST_FRAME);
        assert_eq!(next_frame(&mut renderer, &list), Damage::Nothing);

        // found while the frame is recorded (a texture made for an image): the frame after
        // it is drawn in full
        let found = renderer.find_damage(&list, false);
        renderer.forget_what_was_drawn();
        renderer.frame_shown(&list, found);
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        assert_eq!(next_frame(&mut renderer, &list), Damage::Nothing);

        // a rotated screen
        renderer.set_display_rotation(DisplayRotation::CW90);
        assert_eq!(next_frame(&mut renderer, &list), NO_LAST_FRAME);
        let rotated = Damage::Whole(Reason::RotatedScreen);
        assert_eq!(next_frame(&mut renderer, &list), rotated);
    }

    #[test]
    fn a_frame_that_draws_nothing_keeps_the_list_that_is_shown() {
        // What differs lies off the screen: nothing is drawn, and the list of the frame
        // before stays the one the next frame is compared with.
        let mut renderer = partial_renderer();
        let list = |x: f32, width: f32| {
            let rect = Rect::new(x, 0.0, width, 40.0);
            vec![rect_entry(Rect::new(0.0, 0.0, 200.0, 40.0)), rect_entry(rect)]
        };
        assert_eq!(next_frame(&mut renderer, &list(3000.0, 10.0)), NO_LAST_FRAME);
        assert_eq!(next_frame(&mut renderer, &list(3000.0, 20.0)), Damage::Nothing);
        let width = |renderer: &ImpellerRenderer| {
            let shown = renderer.shown.as_ref().expect("a list");
            match &shown[1].appearance {
                DisplayListAppearance::Rect { rect, .. } => rect.width,
                _ => panic!("a rect"),
            }
        };
        assert_eq!(width(&renderer), 10.0);
        // a frame that drew: its list is the one that is shown
        let part = Damage::Rect(ScreenRect { x: 1798, y: 0, width: 122, height: 42 });
        assert_eq!(next_frame(&mut renderer, &list(1800.0, 300.0)), part);
        assert_eq!(width(&renderer), 300.0);
    }

    fn rect_entry(rect: Rect) -> DisplayListEntry {
        entry(DisplayListAppearance::Rect { rect, style: Default::default() })
    }

    #[test]
    fn a_frame_with_a_changed_text_beyond_its_rect_is_drawn_in_full() {
        // The rule of `limited` at the place a frame is decided at: a rect found from the
        // areas of the texts is no bound for a picture whose text reached beyond its area
        // when it was recorded.
        let mut renderer = partial_renderer();
        let frame = |hash: u64, content: DisplayListEntry, width: f32| {
            picture(1, hash, vec![content, rect_entry(Rect::new(0.0, 0.0, width, 40.0))])
        };
        let first = frame(10, text("fits"), 200.0);
        assert_eq!(next_frame(&mut renderer, &first), NO_LAST_FRAME);
        record(&mut renderer, first);
        // the picture that is kept holds a text that fits: a part of the screen
        let second = frame(11, flat_text("does not fit"), 300.0);
        let part = Damage::Rect(ScreenRect { x: 0, y: 0, width: 1920, height: 58 });
        assert_eq!(next_frame(&mut renderer, &second), part);
        record(&mut renderer, second);
        // now it holds one that does not
        let third = frame(12, flat_text("nor does this"), 200.0);
        assert_eq!(next_frame(&mut renderer, &third), Damage::Whole(Reason::TextOverflow));
    }

    #[test]
    fn a_part_lies_in_the_last_rows_of_the_surface_it_is_drawn_on() {
        // 300 x 70 pixels at (100, 200) of a screen 1080 high, on a surface of 320 x 128:
        // the rows 200..270 of the screen are the rows 58..128 of that surface, and the
        // frame is moved so that the screen's row 200 is the surface's row 58.
        let rect = ScreenRect { x: 100, y: 200, width: 300, height: 70 };
        let part = Recording::Part { origin: (100.0, 752.0), cull: [0.0, 58.0, 300.0, 70.0] };
        assert_eq!(part_of(rect, 1080), ((320, 128), part));
        // a rect of whole steps
        let rect = ScreenRect { x: 0, y: 0, width: 64, height: 128 };
        let part = Recording::Part { origin: (0.0, 952.0), cull: [0.0, 0.0, 64.0, 128.0] };
        assert_eq!(part_of(rect, 1080), ((64, 128), part));
    }

    #[test]
    fn a_gl_context_keeps_no_frame_unless_it_says_so() {
        assert!(!DefaultGLContext.keeps_frame());
        assert!(KeepingGLContext.keeps_frame());
    }

    #[test]
    fn every_reason_has_a_slot_of_its_own() {
        assert_eq!(Reason::NotDrawn as usize + 1, Reason::COUNT, "the last reason");
    }
}
