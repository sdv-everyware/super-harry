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
use crate::graphics::{FontInfo, GlContextFactory, Renderer};
use crate::looper::observer::SimpleRenderObserver;
use crate::user_input::{RawUserInputEvent, TouchEvent, UserInputEvent};
#[allow(deprecated)]
use crate::utils::channel_ext::Importance;
use dc_bundle::design_compose_definition::DesignComposeDefinition;
use display_list::DisplayList;
use display_list::DisplayListAppearance;
use external_image::ExternalImage;
use har_graphics_types::{Resource, ResourceManagerMessage, VectorImage};
use har_monitoring::latency_tokens::resolution_token::ResolveLatencyToken;
use har_types::resources::{RawImageData, ResourceManagerError, ResourceToken};
use rustutils::bump::BumpMmap;
use squoosh::drawable::bounds::Size;
use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Display, Formatter};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{mpsc, Arc};

/// A factory method that can produce a renderer with generic resources loaded.
pub type RenderFactory = dyn Fn(&mut dyn Renderer) -> Result<(), Error>;

/// Defines the display id.
#[derive(Clone, Debug, Copy, PartialEq, Eq, Hash)]
pub struct DisplayId(u32);

impl DisplayId {
    /// Creates a new `DisplayId`.
    pub fn new(id: u32) -> DisplayId {
        DisplayId(id)
    }

    /// Returns the raw underlying `u32` value of the display ID.
    ///
    /// This can be useful for interfacing with systems that expect a plain integer ID.
    pub fn get_raw_id(&self) -> u32 {
        self.0
    }
}

impl Display for DisplayId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Options for the Looper implementation.
#[derive(Clone, Debug)]
pub struct LooperOptions {
    /// The id of the physical display where this is rendered.
    /// Note: This is not always the looper's internal display id.
    pub display_id: Option<DisplayId>,
    /// Platform-specific parameters to identify a specific display.
    pub display_params: HashMap<String, String>,
    /// The physical width of the display in pixels.
    pub width: u32,
    /// The physical height of the display in pixels
    pub height: u32,
    /// Dots Per Inch for the display, used to scale content from logical to physical pixels.
    pub dpi: f32,
    /// The root node id for this display
    pub root_node_id: String,
    /// Flag to force screenshot generation (typically used in tooling, tests).
    pub take_screenshots: bool,
    /// ID for the telltale that encodes DriverUI health pixels.
    pub driverui_health_node_id: String,
}

/// The LayoutHelperManager exists to provide LayoutHelper instances, as well as to keep the
/// instances up to date with application / renderer state (e.g. loaded fonts.).
///
/// The Layout helper may depend on resources (e.g. GL-bindings or Impeller Typography Context),
/// which can not be accessed across different threads. Hence LayoutHelpers are provided and
/// updated using a collective "LayoutHelperManager".
pub trait LayoutHelperManager {
    /// Creates a new thread-local LayoutHelper.
    fn new_layout_helper(&self) -> Result<impl LayoutHelper + Send + 'static, Error>;

    /// Applies any updates necessary to the provided LayoutHelper
    fn update_helper_if_needed(&self, layout_helper: &mut impl LayoutHelper) -> Result<(), Error>;

    /// Clears all loaded fonts in the layout helper manager (or its instances).
    fn clear_fonts(&self) -> Result<(), Error> {
        Ok(())
    }
}

/// Structure containing the full metrics returned from a text layout measurement pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMeasurement {
    /// The bounding box size dimensions of the text content.
    pub size: Size,
    /// The vertical depth from the top of the text line box to its alphabetic baseline.
    pub baseline: f32,
}

/// Helper to support rendering of dynamic layouts.
/// NOTE: The default rendering will support dynamic layouts based on design definition node sizes,
/// but if custom measurements are provided using this helper, layouts can be more accurate.
pub trait LayoutHelper {
    /// Loads a new font into the layout helper.
    ///
    /// # Safety
    ///
    /// The provided font data must be a valid TrueType font or OpenType font or font collection.
    unsafe fn load_font(&mut self, fonts: Vec<FontInfo>, data: &'static [u8]) -> Result<(), Error>;

    /// Returns a set of already loaded fonts.
    fn loaded_fonts(&self) -> Result<HashSet<FontInfo>, Error>;

    /// Clears all loaded fonts in the layout helper.
    fn clear_fonts(&mut self) -> Result<(), Error> {
        Ok(())
    }

    /// Returns the loaded generation of fonts.
    fn loaded_generation(&self) -> u64 {
        0
    }

    /// Sets the loaded generation of fonts.
    fn set_loaded_generation(&mut self, _gen: u64) {}

    /// Measures the size of an entry to be rendered (e.g. text paragraph size).
    fn measure_appearance(
        &self,
        appearance: &DisplayListAppearance,
    ) -> Result<Option<TextMeasurement>, Error>;
}

/// Helps setting up a renderer
pub trait RendererHelper {
    /// Initializes the renderer:
    /// - loads fonts and resources
    fn initialize_renderer(&self, renderer: &mut dyn Renderer) -> Result<(), Error>;

    /// Loads deferred fonts and resources after the initial fast startup
    fn load_deferred_fonts(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
        Ok(())
    }

    /// Clears loaded fonts in the renderer.
    fn clear_fonts(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
        Ok(())
    }
}

/// Screenshot data returned from a single render.
pub struct Screenshot {
    /// The display ID this screenshot applies to
    pub display_id: DisplayId,
    /// width of the returned screenshot image in pixels.
    pub width: u32,
    /// height of the returned screenshot image in pixels.
    pub height: u32,
    /// Image data as RGBA8.
    pub data: Vec<u8>,
}

/// Possible output from a single loop iteration.
#[derive(Default)]
pub struct TickOutput {
    /// A possible vector of screenshots.
    /// Usually only used in tooling or debug.
    pub screenshots: Option<Vec<Screenshot>>,
}

impl TickOutput {
    /// Adds a screenshot to the `TickOutput`.
    pub fn add_screenshot(&mut self, screenshot: Screenshot) {
        if self.screenshots.is_none() {
            self.screenshots = Some(Vec::new());
        }
        self.screenshots.as_mut().unwrap().push(screenshot);
    }
}

pub use crate::graphics::{HarGlDisplay, HAR_GL_DEFAULT_DISPLAY};

/// A UI looper.
///
/// # Safety
///
/// Implementors must ensure that the implementation of get_egl_display() is safe
/// (see Implementation safety note).
pub unsafe trait Looper<FactoryType: RendererHelper>: Sized {
    /// Create the looper.
    /// This method might initialize the display, opengl and other components for rendering.
    ///
    /// # Arguments
    ///
    /// * `options`: The main looper args
    /// * `renderer_factory`: To create a renderer the looper can use
    /// * `on_frame_complete_callback`: A callback that is invoked when a frame rendering is
    ///   complete. It receives a `RenderToken` representing the completed work, which should be
    ///   returned to the `RenderBudget`.
    fn new<FrameCallbackType: Fn(RenderToken) + 'static>(
        options: LooperOptions,
        renderer_factory: FactoryType,
        on_frame_complete_callback: FrameCallbackType,
    ) -> Result<Self, Error>;

    /// Run the looper synchronously for a single loop.
    fn tick(&mut self, looper_message: LooperMessage) -> Result<TickOutput, Error>;

    /// Runs the looper and renders frames when a new display list is received.
    /// This method should only return when the UI looper finished.
    /// This call consumes self and might run forever.
    fn start(self, looper_rx: Receiver<LooperMessage>) -> Result<(), Error>;

    /// Changes the dpi of the renderer
    fn update_size(
        &mut self,
        display_id: DisplayId,
        dpi: f32,
        width: u32,
        height: u32,
    ) -> Result<(), Error>;

    /// Adds a display
    fn add_display(&mut self, options: LooperOptions) -> Result<(), Error>;

    /// Registers the listener for UI input events.
    fn set_ui_event_listener<EventHandlerType: 'static + UiEventListener>(
        &mut self,
        event_handler: EventHandlerType,
    ) -> Result<(), Error>;

    /// Sets a rendering observer that will receive FrameMetadata during rendering.
    /// - `observer`: The observer to set.
    fn set_observer(&mut self, observer: SimpleRenderObserver);

    /// Returns the raw EGL display associated with the given display ID.
    ///
    /// The raw form of the display is returned in order to be API agnostic (since
    /// there are several APIs in use across platforms). The value returned should
    /// be wrapped in an appropriate Rusty structure (e.g.: khronos_egl::Display)
    /// as soon as it is received.
    ///
    /// # Implementation safety
    ///
    /// Implementors must ensure that the returned HarGlDisplay contains a valid
    /// EGL Display pointer associated with the provided `DisplayId`, or that
    /// None is returned if there is no valid display.
    fn get_egl_display(&self, display_id: &DisplayId) -> Option<HarGlDisplay>;

    /// Returns the GL context factory associated with this looper.
    ///
    /// This can be used by external renderers to create their own GL contexts
    /// that are compatible with the contexts used by the HAR renderer.
    fn get_context_factory(&self) -> Option<Arc<dyn GlContextFactory>>;
}

/// Default memory capacity (64 MiB) allocated up front for virtual memory mapping.
/// Virtual address space is reserved without committing physical pages until written.
pub const DEFAULT_MMAP_CAPACITY: usize = 64 * 1024 * 1024;

/// Default memory threshold (4 MiB) above which physical pages are lazy-freed
/// (`madvise(MADV_FREE)`) when recycling a memory-mapped bump allocator storage.
pub const DEFAULT_MADVISE_THRESHOLD: usize = 4 * 1024 * 1024;

/// A memory-mapped bump allocator storage.
///
/// This struct wraps `BumpMmap` to provide memory-mapped storage for bump allocations.
/// The storage only holds the mapping itself (`BumpMmap`), avoiding self-referential
/// fields or transmuted `'static` lifetimes in struct instances.
pub struct MmappedBump {
    mmap: BumpMmap,
}

impl std::fmt::Debug for MmappedBump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MmappedBump").field("mmap_len", &self.mmap.len()).finish()
    }
}

impl MmappedBump {
    /// Creates a new `MmappedBump` with the specified memory capacity.
    /// Allocates virtual address space up front using MAP_NORESERVE.
    pub fn new(capacity: usize) -> Self {
        let capacity = if capacity == 0 { DEFAULT_MMAP_CAPACITY } else { capacity };
        let mmap = BumpMmap::new(capacity).expect("Failed to allocate BumpMmap");
        Self { mmap }
    }

    /// Informs the OS kernel to lazy-free physical memory pages beyond the specified byte
    /// threshold.
    ///
    /// Memory up to `threshold` remains resident in physical RAM to ensure page-fault-free
    /// performance for typical frames, while any excess memory used by unusually large
    /// burst frames is returned to the OS under memory pressure.
    pub fn madv_free_after(&mut self, threshold: usize) {
        if let Err(e) = self.mmap.madv_free_after(threshold) {
            log::warn!("Failed to madv_free_after({}) on BumpMmap: {:?}", threshold, e);
        }
    }

    /// Creates a temporary `Bump` allocator backed by this `MmappedBump`'s storage.
    pub fn as_bump(&mut self) -> rustutils::bump::Bump<'_> {
        rustutils::bump::Bump::new_slice(self.mmap.as_slice())
    }

    /// Returns the capacity of the memory-mapped storage.
    pub fn capacity(&self) -> usize {
        self.mmap.len()
    }
}

/// A token that represents permission to render a frame.
///
/// This is used to implement a render budget system. The reducer holds a budget of tokens.
/// When it wants to render a frame, it must acquire a token. The token is passed to the
/// looper along with the display list. When the looper finishes rendering the frame,
/// it returns the token to the reducer via a callback.
///
/// The `RenderToken` also carries the memory allocators (`Bump` arenas) used for the frame's
/// data structures.
#[derive(Debug)]
pub struct RenderToken {
    /// The primary allocator for this frame's data.
    bump: MmappedBump,
    /// Additional bump instances we store for returning with this token.
    /// These are on the heap and were merged from other tokens.
    additional_storages: std::vec::Vec<MmappedBump>,
}

impl RenderToken {
    /// Returns a temporary `Bump` allocator.
    pub fn as_bump(&mut self) -> rustutils::bump::Bump<'_> {
        self.bump.as_bump()
    }

    /// Merges another token into this one.
    ///
    /// The other token's allocators are moved into this token, preserving their memory
    /// for future reuse. This is useful when multiple display lists (and thus multiple tokens)
    /// are coalesced into a single frame update.
    pub fn merge(&mut self, other: RenderToken) {
        let RenderToken { bump, additional_storages } = other;
        self.additional_storages.push(bump);
        self.additional_storages.extend(additional_storages);
    }

    /// Creates a new `RenderToken` with the given allocator.
    pub fn new(bump: MmappedBump) -> Self {
        Self { bump, additional_storages: Vec::new() }
    }

    /// Creates a mock `RenderToken` for testing.
    #[cfg(test)]
    pub fn zero() -> Self {
        let mmap = MmappedBump::new(DEFAULT_MMAP_CAPACITY);
        Self::new(mmap)
    }

    /// Splits off the additional storages into a new `RenderToken`, if any exist.
    ///
    /// This allows returning excess memory to the budget immediately, rather than holding it
    /// until the main token is returned.
    ///
    /// Returns `None` if there are no additional storages.
    pub fn split_additional(&mut self) -> Option<RenderToken> {
        if self.additional_storages.is_empty() {
            return None;
        }
        let mut storages = std::mem::take(&mut self.additional_storages);
        // We need a main bump for the new token.
        // We can pop one from storages because we know it is not empty.
        let main_bump = storages.pop().unwrap();
        Some(RenderToken { bump: main_bump, additional_storages: storages })
    }

    /// Provides access to the allocator to build view descriptors, and then bundles
    /// the result into a `ViewDescriptors` object.
    ///
    /// This encapsulates the unsafe lifetime extension required for the self-referential
    /// `ViewDescriptors` struct.
    pub fn with_view_descriptors<F>(mut self, build_fn: F) -> ViewDescriptors
    where
        F: for<'b> FnOnce(
            &mut rustutils::bump::Bump<'b>,
        ) -> rustutils::bump::VecRef<'b, ViewDescriptor<'b>>,
    {
        let vec_static = {
            let mut bump = self.bump.as_bump();
            let vec = build_fn(&mut bump);
            // SAFETY:
            // Transmuting the lifetime of VecRef to 'static is safe because the underlying
            // storage is allocated in the RenderToken's bump arena, and both the token and
            // the VecRef are bundled together inside the returned ViewDescriptors struct,
            // which guarantees that the arena outlives the references.
            unsafe {
                std::mem::transmute::<
                    rustutils::bump::VecRef<'_, ViewDescriptor<'_>>,
                    rustutils::bump::VecRef<'static, ViewDescriptor<'static>>,
                >(vec)
            }
        };
        // SAFETY: vec_static was allocated directly from self's bump arena.
        unsafe { ViewDescriptors::from_vec(self, vec_static) }
    }

    /// Returns the capacity of the primary allocator.
    pub fn bump_capacity(&self) -> usize {
        self.bump.capacity()
    }

    /// Provides fallible access to the allocator to build view descriptors.
    pub fn try_with_view_descriptors<F, E>(
        mut self,
        build_fn: F,
    ) -> Result<ViewDescriptors, (Self, E)>
    where
        F: for<'b> FnOnce(
            &mut rustutils::bump::Bump<'b>,
        ) -> Result<rustutils::bump::VecRef<'b, ViewDescriptor<'b>>, E>,
    {
        let res_static = {
            let mut bump = self.bump.as_bump();
            match build_fn(&mut bump) {
                Ok(vec) => {
                    // SAFETY:
                    // Transmuting the lifetime of VecRef to 'static is safe because the underlying
                    // storage is allocated in the RenderToken's bump arena, and both the token and
                    // the VecRef are bundled together inside the returned ViewDescriptors struct,
                    // which guarantees that the arena outlives the references.
                    let vec_static = unsafe {
                        std::mem::transmute::<
                            rustutils::bump::VecRef<'_, ViewDescriptor<'_>>,
                            rustutils::bump::VecRef<'static, ViewDescriptor<'static>>,
                        >(vec)
                    };
                    Ok(vec_static)
                }
                Err(err) => Err(err),
            }
        };
        match res_static {
            // SAFETY: vec_static was allocated directly from self's bump arena.
            Ok(vec_static) => Ok(unsafe { ViewDescriptors::from_vec(self, vec_static) }),
            Err(err) => Err((self, err)),
        }
    }
}

/// Manages the budget of render tokens.
///
/// The budget limits how many frames can be "in flight" (queued for rendering but not yet
/// completed). This prevents the reducer from running too far ahead of the renderer.
///
/// It also manages a pool of `Bump` allocators, recycling them when tokens are returned.
pub struct RenderBudget {
    initial_capacity: usize,
    memory_capacity: usize,
    madvise_threshold: usize,
    /// The pool of available allocators.
    bumps: Vec<MmappedBump>,
}

impl RenderBudget {
    /// Creates a new render budget with the specified initial token count and
    /// maximum memory capacity per token in bytes. Uses the default 4 MiB madvise threshold.
    pub fn new(initial_tokens: usize, memory_capacity: usize) -> Self {
        Self::new_with_madvise_threshold(initial_tokens, memory_capacity, None)
    }

    /// Creates a new render budget with a custom madvise threshold for memory recycling.
    ///
    /// `madvise_threshold` specifies the byte offset after which physical memory pages are
    /// lazy-freed back to the OS via `madvise(MADV_FREE)` when render tokens are returned to
    /// the pool.
    /// If `None`, defaults to 4 MiB (`DEFAULT_MADVISE_THRESHOLD`).
    pub fn new_with_madvise_threshold(
        initial_tokens: usize,
        memory_capacity: usize,
        madvise_threshold: Option<usize>,
    ) -> Self {
        // Internally add 1 to the token budget to account for the looper holding one token
        // for the active frame. This ensures that the client-facing configuration matches
        // the expected pipeline behavior (e.g. requesting 2 tokens gives true double-buffered
        // pipelined execution).
        let adjusted_tokens = if initial_tokens > 0 { initial_tokens + 1 } else { 0 };
        let capacity = if memory_capacity == 0 { DEFAULT_MMAP_CAPACITY } else { memory_capacity };
        let threshold = madvise_threshold.unwrap_or(DEFAULT_MADVISE_THRESHOLD);
        let result = Self {
            initial_capacity: adjusted_tokens,
            memory_capacity: capacity,
            madvise_threshold: threshold,
            bumps: (0..adjusted_tokens).map(|_| MmappedBump::new(capacity)).collect(),
        };
        log::info!(
            "Creating render budget size of {} (requested: {}). Memory capacity: {} bytes. Madvise threshold: {} bytes.",
            adjusted_tokens,
            initial_tokens,
            capacity,
            threshold
        );
        result
    }

    /// Returns a render token to the budget, replenishing it and recycling its allocators.
    pub fn return_render_token(&mut self, token: RenderToken) {
        let RenderToken { mut bump, additional_storages } = token;
        bump.madv_free_after(self.madvise_threshold);
        self.bumps.push(bump);

        for mut storage in additional_storages {
            storage.madv_free_after(self.madvise_threshold);
            self.bumps.push(storage);
        }

        if self.initial_capacity == 0 {
            // Under unlimited budget, clamp the pool size to a reasonable cache limit (e.g. 4)
            // to avoid page thrashing via repeated mmap/munmap on every frame.
            if self.bumps.len() > 4 {
                self.bumps.truncate(4);
            }
        } else if self.bumps.len() > self.initial_capacity {
            // Note: Total MmappedBump instances in the system are strictly bounded by
            // initial_capacity (set during RenderBudget::new). Merged tokens return their
            // constituent bumps here, but the overall count across the system cannot exceed
            // initial_capacity.
            log::debug!(
                "Render budget exceeded initial capacity ({}). Current: {}",
                self.initial_capacity,
                self.bumps.len()
            );
        }
    }

    /// Tries to acquire a render token from the budget.
    ///
    /// Returns `Some(RenderToken)` if a token is available (budget > 0), or `None` otherwise.
    /// If the initial capacity was 0 (unlimited), this always returns a token.
    ///
    /// The returned token will contain a fresh or recycled `Bump` allocator.
    pub fn try_acquire_render_token(&mut self) -> Option<RenderToken> {
        let capacity = self.memory_capacity;
        let token = if self.initial_capacity == 0 {
            Some(RenderToken::new(self.bumps.pop().unwrap_or_else(|| {
                log::trace!("Creating new MmappedBump instance.");
                MmappedBump::new(capacity)
            })))
        } else {
            if self.bumps.is_empty() {
                log::trace!("Render budget is empty, cannot acquire render token.");
            }
            self.bumps.pop().map(RenderToken::new)
        };
        if let Some(t) = &token {
            log::trace!("Acquired render token with bump capacity: {} bytes", t.bump_capacity());
        }
        token
    }
}

/// A field wrapper that enforces the presence of a value until it is explicitly consumed.
/// This replaces direct use of `Option` to better signal intent: the value is always expected
/// to be present during the object's valid lifetime, and `Option::None` is only for
/// the consumed/dropped state.
#[derive(Debug)]
struct ConsumableField<T>(Option<T>);

impl<T> ConsumableField<T> {
    fn new(value: T) -> Self {
        Self(Some(value))
    }

    /// Consumes the value held by this `ConsumableField`, returning `Some(T)` if a value was
    /// present, or `None` if it was already consumed.
    ///
    /// After this method is called and returns `Some(T)`, the lifecycle of the contained object
    /// is considered over within this `ConsumableField` instance. Any subsequent attempts
    /// to access the field via `as_ref()` or `as_mut()` will result in a panic,
    /// as it signifies an invariant violation (accessing a consumed field).
    fn take(&mut self) -> Option<T> {
        self.0.take()
    }

    fn as_ref(&self) -> &T {
        self.0.as_ref().expect("Invariant violation: Field accessed after consumption")
    }

    fn as_mut(&mut self) -> &mut T {
        self.0.as_mut().expect("Invariant violation: Field accessed after consumption")
    }
}

/// A collection of view descriptors that are part of the same frame update.
///
/// It also carries a `RenderToken` which accounts for the cost of rendering these views
/// and owns the memory allocator (`Bump`) used by the view descriptors.
///
/// The fields are wrapped in `Option` to allow explicit control over drop order via the `Drop`
/// implementation, independent of field definition order.
#[derive(Debug)]
pub struct ViewDescriptors {
    // CRITICAL SAFETY DROP ORDER:
    // Because the lifetimes of the references inside `views` were transmuted to `'static`,
    // the Rust borrow checker cannot statically verify their dependency on the allocator
    // inside `token`.
    // We must guarantee that `views` (which contains borrows to the bump arena) is dropped
    // first, releasing any allocated structures and running their drops, before the allocator
    // in `token` is dropped and the underlying memory-mapped storage is unmapped.
    // In Rust, struct fields are dropped in declaration order (top to bottom).
    // Therefore, `views` MUST be declared BEFORE `token`.
    views: ConsumableField<rustutils::bump::VecRef<'static, ViewDescriptor<'static>>>,
    token: ConsumableField<RenderToken>,
    /// The next frame is being made already: an animation runs (`RedrawPacer`).
    next_frame_follows: bool,
}

impl ViewDescriptors {
    /// Consumes the `ViewDescriptors` and returns the `RenderToken`.
    ///
    /// This is used to return the token (and its allocator) to the render budget
    /// after the frame has been rendered.
    pub fn into_render_token(mut self) -> RenderToken {
        // CRITICAL SAFETY DROP ORDER:
        // We must explicitly drop and invalidate the views (which hold
        // references into the bump arena) before extracting and moving the
        // `RenderToken` out of `self`. This prevents returning a token whose
        // backing memory map is recycled/reset while any active references
        // inside the views are held.
        drop(self.views.take());
        // Take the token. This is safe to unwrap because `token` is always
        // Some during the valid lifetime of the struct, and this consumes
        // `self`.
        self.token.take().expect("Invariant violation: token was None in into_render_token")
    }

    /// Returns a slice of `ViewDescriptor`s bounded to the lifetime `'a` of `&self`.
    ///
    /// The returned slice is allocated in the `Bump` arena owned by this instance.
    /// By bounding the lifetime of the returned descriptors to `'a`, internal `'static`
    /// transmuted lifetimes do not escape outside of `ViewDescriptors`.
    pub fn views<'a>(&'a self) -> &'a [ViewDescriptor<'a>] {
        let views: &[ViewDescriptor<'static>] = self.views.as_ref();
        // SAFETY: Transmuting lifetime parameter of ViewDescriptor from 'static to 'a bound to
        // &'a self ensures caller references cannot outlive `ViewDescriptors`.
        unsafe {
            std::mem::transmute::<&'a [ViewDescriptor<'static>], &'a [ViewDescriptor<'a>]>(views)
        }
    }

    /// Takes and returns the latency token for the view descriptor at `index`, if present.
    pub fn take_latency_token(&mut self, index: usize) -> Option<ResolveLatencyToken> {
        let views: &mut [ViewDescriptor<'static>] = self.views.as_mut();
        views.get_mut(index).and_then(|v| v.latency_token.take())
    }

    /// Splits off the additional storages from the underlying `RenderToken`, if any exist.
    ///
    /// This allows returning excess memory to the budget immediately.
    pub fn return_spare_tokens(&mut self) -> Option<RenderToken> {
        // Safe to unwrap because `token` is only None after drop or into_render_token.
        self.token.as_mut().split_additional()
    }

    /// Creates a new `ViewDescriptors` collection from a `RenderToken` and a `Vec` allocated from
    /// it.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `vec` was allocated directly from the `Bump` arena owned by
    /// `token`.
    pub(crate) unsafe fn from_vec<'bump>(
        token: RenderToken,
        vec: rustutils::bump::VecRef<'bump, ViewDescriptor<'bump>>,
    ) -> Self {
        // SAFETY:
        // - Transmuting `VecRef<'bump, ViewDescriptor<'bump>>` to
        //   `VecRef<'static, ViewDescriptor<'static>>` changes only the
        //   lifetime parameters, preserving the size, alignment, and layout
        //   invariants of the type [1].
        // - Although the lifetime of the vector and the nested view
        //   descriptors are extended to `'static`, they borrow from the
        //   `RenderToken` allocator.
        // - We take ownership of the `RenderToken` and store it inside the
        //   same `ViewDescriptors` struct. Since the backing heap storage
        //   (allocated via mmap) address remains stable even when the token is
        //   moved, the references remain valid.
        // - The `Drop` implementation of `ViewDescriptors` drops the vector
        //   before the token is dropped/reclaimed, ensuring that no
        //   references can outlive the allocator backing them.
        //
        // [1] Per https://doc.rust-lang.org/stable/std/mem/fn.transmute.html:
        //
        //   transmute is semantically equivalent to a pointer cast of one
        //   type to another of the same size, but is even more unsafe
        //   because it allows violating Rust's memory safety guarantees.
        //   ...
        //   transmute can be used to extend or shorten a lifetime, which is
        //   highly unsafe.
        let views = unsafe {
            std::mem::transmute::<
                rustutils::bump::VecRef<'bump, ViewDescriptor<'bump>>,
                rustutils::bump::VecRef<'static, ViewDescriptor<'static>>,
            >(vec)
        };

        Self {
            views: ConsumableField::new(views),
            token: ConsumableField::new(token),
            next_frame_follows: false,
        }
    }

    /// Says whether the next frame follows this one at once, as while an animation runs.
    pub fn set_next_frame_follows(&mut self, follows: bool) {
        self.next_frame_follows = follows;
    }

    /// See `set_next_frame_follows`.
    pub fn next_frame_follows(&self) -> bool {
        self.next_frame_follows
    }

    /// Merges another `RenderToken` into the one owned by this `ViewDescriptors`.
    ///
    /// This allows coalescing memory allocators from multiple frames without exposing
    /// mutable access to the underlying `RenderToken`.
    pub fn merge_token(&mut self, other: RenderToken) {
        self.token.as_mut().merge(other);
    }

    /// Constructor helper for tests
    #[cfg(test)]
    pub fn new(token: RenderToken, views_vec: std::vec::Vec<ViewDescriptor<'static>>) -> Self {
        token.with_view_descriptors(|bump| {
            let mut views = bump.alloc_vec(views_vec.len()).unwrap();
            for v in views_vec {
                // SAFETY: Transmute shortens the lifetime from 'static to 'bump.
                // This is sound because 'static outlives 'bump, ViewDescriptor is invariant
                // due to VecRef in DisplayList, and ViewDescriptor is bundled inside
                // ViewDescriptors with the token allocator.
                let v_b: ViewDescriptor<'_> = unsafe { std::mem::transmute(v) };
                let _ = views.push(v_b);
            }
            views
        })
    }
}

/// The result of handling a user input event.
#[derive(Clone, Copy, Debug)]
pub enum HandleEventStatus {
    /// The event was consumed and should not be propagated further.
    Consumed,
    /// The event was not consumed and should be propagated to its pseudo-parent.
    NotConsumed,
}

/// A user input event handler.
pub trait UiEventListener {
    /// Handles a user input event.
    /// - `event`: The input event.
    /// - return `HandleEventStatus::Consumed` to mark the event consumed.
    /// - return `HandleEventStatus::NotConsumed` to let the event propagate to its pseudo-parent.
    ///   The pseudo-parent is the next possible node behind the current node, which is the container
    ///   in many cases, but also can be another node-tree behind them. In reverse rendering order.
    ///   The rendering order is governed by the document structure.
    ///
    ///   This method requires a mutable reference to allow the event handler to store state
    ///   related to the events being handled. For example, it might be necessary to keep track
    ///   of touch events to produce gestures.
    fn handle_event(&mut self, event: UserInputEvent) -> HandleEventStatus;

    /// Handles a container size change.
    fn handle_container_size_change(&self, _display_id: DisplayId, _width: u32, _height: u32) {}
}

/// Util struct for dispatching events.
pub struct UserInputDispatcher;
impl UserInputDispatcher {
    /// Dispatches user input to the given listener.
    /// - `node_ids`: The list of node ids that can possibly receive the event
    /// - `user_input`: The raw user input to process
    /// - `event_listener`: The UiEventListener to notify.
    #[allow(clippy::borrowed_box)]
    pub fn dispatch_raw_user_input(
        node_ids: Vec<String>,
        user_input: RawUserInputEvent,
        event_listener: &mut Box<dyn UiEventListener>,
    ) {
        // Iterate through nodes from the top-most one. Deliver events to the nodes in this
        // order and stop if the event was handled.
        let node_consumed_event = node_ids.into_iter().find(|node_id| {
            log::trace!("Found node {node_id:?} for event: {user_input:?}.");
            let consumed = event_listener.handle_event(UserInputEvent::TouchEvent(TouchEvent {
                triggering_event: user_input.clone(),
                node_id: node_id.clone(),
            }));

            if let HandleEventStatus::NotConsumed = consumed {
                event_listener.handle_event(UserInputEvent::RawUserInputEvent(user_input.clone()));
                // Event was processed. Do not continue event propagation.
                false
            } else {
                // Continue to the next node
                true
            }
        });
        if let Some(node_consumed_event) = node_consumed_event {
            log::trace!("Node {node_consumed_event:?} consumed {user_input:?}");
        } else {
            log::trace!("Event was not consumed {:?}. Delivering the raw event.", user_input);
            event_listener.handle_event(UserInputEvent::RawUserInputEvent(user_input));
        }
    }
}

#[derive(Debug)]
/// Describes a view to be rendered on a specific display.
pub struct ViewDescriptor<'bump> {
    /// The ID of the display where this view should be rendered.
    pub display_id: DisplayId,
    /// The list of display entries that make up this view.
    pub display_list: DisplayList<'bump>,
    /// Token for latency monitoring, to be resolved if/when the view is rendered.
    /// This token is used to track the time taken from when the view is requested
    /// until it is actually rendered on the screen.
    pub latency_token: Option<ResolveLatencyToken>,
}

impl<'bump> ViewDescriptor<'bump> {
    /// Creates a new `ViewDescriptor`.
    pub fn new(
        display_id: DisplayId,
        display_list: DisplayList<'bump>,
        latency_token: Option<ResolveLatencyToken>,
    ) -> ViewDescriptor<'bump> {
        ViewDescriptor { display_id, display_list, latency_token }
    }
}

/// Structure for storing image keys that should be loaded into the Renderer
/// for a given display.
#[derive(Clone, Default)]
pub struct ImageKeyMap(HashMap<DisplayId, HashSet<String>>);

impl std::ops::Deref for ImageKeyMap {
    type Target = HashMap<DisplayId, HashSet<String>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ImageKeyMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl std::fmt::Debug for ImageKeyMap {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("ImageKeyMap(")?;
        let mut map_formatter = f.debug_map();
        for (k, v) in &self.0 {
            let truncated_keys: Vec<String> = v
                .iter()
                .map(|key| {
                    if key.len() > 15 {
                        format!("{}...{}", &key[..6], &key[key.len() - 6..])
                    } else {
                        key.clone()
                    }
                })
                .collect();
            map_formatter.entry(k, &truncated_keys);
        }
        map_formatter.finish()?;
        f.write_str(")")
    }
}

impl ImageKeyMap {
    /// Creates an empty ImageKeyMap.
    pub fn new() -> Self {
        ImageKeyMap::default()
    }
}

/// Specifies which displays should be redrawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RedrawTarget {
    /// Redraw all registered displays.
    AllDisplays,
    /// Redraw only the specified displays.
    SpecificDisplays(Vec<DisplayId>),
}

/// A looper message that the looper receives and render.
#[derive(Debug)]
pub enum LooperMessage {
    /// Clears the specified displays.
    Clear(Vec<DisplayId>),
    /// A list of `ViewDescriptor`s, each describing a view to be rendered on a specific display.
    DisplayList(ViewDescriptors),
    /// A new `DesignComposeDefinition` (document) and a list of `ViewDescriptor`s to render.
    DocumentAndDisplayList(Arc<DesignComposeDefinition>, ViewDescriptors, ImageKeyMap),
    /// A list of `ViewDescriptor`s to render with a camera feed update.
    DisplayListAndCamera(ViewDescriptors),
    /// Registers an external rendering context for updates and sync messages.
    /// Note that in order for a single context to target multiple displays,
    /// each display and its supporting infrastructure must be able to share
    /// EGLImage instances. This is an implementation-specific behavior, but
    /// in general, if the displays are all driven by the same GPU and/or
    /// EGL Display, then this is very likely to be the case.
    /// The parameters are:
    /// - List of identifiers for the displays that this renderer is targeting
    /// - Unique identifier for the external context
    /// - Sender for messages from the Looper back to the external renderer
    RegisterExternalRenderer(Vec<DisplayId>, String, Sender<ExternalRendererMessage>),
    /// Registers an externally rendered scene for update messages. This will
    /// send notifications on the context's channel when a scene's visibility
    /// changes.
    /// Parameters are:
    /// - Id of the context that is rendering the scene
    /// - Tag (i.e.: node name) for the scene to be registered
    RegisterExternalScene(String, String),
    /// Sends an ExternalImage for rendering. If there are multiple displays
    /// in use, the image will be sent to all displays that are registered to
    /// the specified external renderer context
    /// Parameters are:
    /// - Unique identifier for the external context
    /// - Box containing the external image (the ExternalImage structure
    ///   contains the tag for the rendered scene as well as the image data).
    /// - Force redraw flag.
    Render(String, Box<dyn ExternalImage>, bool),
    /// Requests a redraw of the specified target without new content.
    RequestRedraw(RedrawTarget),
    /// Update size and dpi of the display.
    /// Parameters are:
    /// DPI: f32
    /// Width: u32
    /// Height: u32
    UpdateDisplaySize(DisplayId, f32, Size),
    /// Requests the looper to dispatch a user input event.
    DispatchUserInputEvent(UserInputEvent),

    /// A message from the `ResourceManager`.
    ResourceManagerMessage(ResourceManagerMessage),
    /// Exits the looper thread.
    Exit,
    /// Adds a new display to the looper.
    ///
    /// The parameters are:
    /// - Configuration options for the new display (boxed to reduce message size).
    /// - Sender for the result of the operation, allowing the caller to wait for completion or handle errors.
    AddDisplay(Box<LooperOptions>, Sender<Result<(), Error>>),
}

/// Helper to determine if two sets of view descriptors target the same display IDs,
/// regardless of the ordering within the slices.
fn display_id_sets_equal(a: &[ViewDescriptor<'_>], b: &[ViewDescriptor<'_>]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for v_a in a {
        if !b.iter().any(|v_b| v_b.display_id == v_a.display_id) {
            return false;
        }
    }
    true
}

/// Filter messages to reduce backpressure.
///
/// This function will drop messages that we don't need to render because a new frame is already
/// available. Example if we get 2 display lists for the same display, we only take the most recent one
///
/// - `input`: A list of messages to reduce to decrease back pressure
/// - `output`: A list of messages to render
struct PendingFrame {
    vd: ViewDescriptors,
    doc: Option<(Arc<DesignComposeDefinition>, ImageKeyMap)>,
    camera: bool,
}

impl PendingFrame {
    fn new(
        vd: ViewDescriptors,
        doc: Option<(Arc<DesignComposeDefinition>, ImageKeyMap)>,
        camera: bool,
    ) -> Self {
        Self { vd, doc, camera }
    }

    fn into_message(self) -> LooperMessage {
        if let Some((d, k)) = self.doc {
            LooperMessage::DocumentAndDisplayList(d, self.vd, k)
        } else if self.camera {
            LooperMessage::DisplayListAndCamera(self.vd)
        } else {
            LooperMessage::DisplayList(self.vd)
        }
    }

    fn merge_or_flush(
        self,
        output: &mut Vec<LooperMessage>,
        mut new_vd: ViewDescriptors,
        new_doc: Option<(Arc<DesignComposeDefinition>, ImageKeyMap)>,
        new_camera: bool,
    ) -> Self {
        // DESIGN DECISION: We only coalesce (merge) updates if the set of
        // target DisplayIds is identical and there is no conflict between document
        // loading and camera feed updates. We must NOT merge updates targeting
        // disjoint or partially overlapping displays.
        let doc_conflict = (self.doc.is_some() && new_camera) || (self.camera && new_doc.is_some());
        if doc_conflict || !display_id_sets_equal(self.vd.views(), new_vd.views()) {
            output.push(self.into_message());
            Self { vd: new_vd, doc: new_doc, camera: new_camera }
        } else {
            new_vd.merge_token(self.vd.into_render_token());
            Self { vd: new_vd, doc: new_doc.or(self.doc), camera: self.camera || new_camera }
        }
    }
}

/// How long a redraw waits for a frame that was announced (`RedrawPacer`). A frame of an
/// animation is there much sooner. One that is not there by then is late, and what asked for
/// the redraw (a camera that has new pixels) is not held up with it.
pub const REDRAW_WAITS_FOR_FRAME: std::time::Duration = std::time::Duration::from_millis(100);

/// Decides whether a redraw is drawn now or left to the frame that follows.
///
/// A redraw draws the last display list again, for an image in it that has new pixels (a
/// frame of a camera that is drawn in the scene). While an animation runs, the next display
/// list is on its way and shows those pixels as well. Drawing the old one again in between
/// takes the looper as long as a frame of the animation, which then waits: with a camera on
/// the screen an animation showed only every second frame it could.
#[derive(Debug, Default)]
pub struct RedrawPacer {
    /// When the last frame was drawn, if it said that the next one follows.
    awaited_since: Option<std::time::Instant>,
}

impl RedrawPacer {
    /// A frame was drawn at `now`. `next_follows` is its `ViewDescriptors::next_frame_follows`.
    pub fn frame_drawn(&mut self, next_follows: bool, now: std::time::Instant) {
        self.awaited_since = next_follows.then_some(now);
    }

    /// Whether a redraw asked for at `now` is drawn. Not while the frame that follows is
    /// awaited: that frame shows what the redraw is for.
    pub fn redraw_now(&self, now: std::time::Instant) -> bool {
        self.awaited_since
            .is_none_or(|since| now.saturating_duration_since(since) >= REDRAW_WAITS_FOR_FRAME)
    }
}

/// Filters a sequence of incoming looper messages.
///
/// This filters out redundant/superseded updates (such as multiple resource loads or
/// intermediate frames under high load) to avoid lag and ensure optimal rendering throughput.
pub fn filter_messages(input: Vec<LooperMessage>) -> Vec<LooperMessage> {
    let mut output = Vec::new();
    let mut pending: Option<PendingFrame> = None;
    let mut render_messages: HashMap<(String, String), (Box<dyn ExternalImage>, bool)> =
        HashMap::new();
    let mut redraw_target: Option<RedrawTarget> = None;

    // Pass 1: Identify the index of the last update for each token.
    // This helps us filter out superseded updates while maintaining order.
    let mut last_update_indices: HashMap<ResourceToken, usize> = HashMap::new();
    for (i, message) in input.iter().enumerate() {
        if let LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(token, _)) =
            message
        {
            last_update_indices.insert(*token, i);
        }
    }

    for (i, message) in input.into_iter().enumerate() {
        match message {
            LooperMessage::DisplayList(vd) => {
                pending = Some(match pending.take() {
                    Some(frame) => frame.merge_or_flush(&mut output, vd, None, false),
                    None => PendingFrame::new(vd, None, false),
                });
            }
            LooperMessage::DocumentAndDisplayList(doc, vd, image_keys) => {
                pending = Some(match pending.take() {
                    Some(frame) => {
                        frame.merge_or_flush(&mut output, vd, Some((doc, image_keys)), false)
                    }
                    None => PendingFrame::new(vd, Some((doc, image_keys)), false),
                });
            }
            LooperMessage::DisplayListAndCamera(vd) => {
                pending = Some(match pending.take() {
                    Some(frame) => frame.merge_or_flush(&mut output, vd, None, true),
                    None => PendingFrame::new(vd, None, true),
                });
            }
            LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(token, data)) => {
                if let Some(&last_index) = last_update_indices.get(&token) {
                    if i == last_index {
                        if let Some(frame) = pending.take() {
                            output.push(frame.into_message());
                        }
                        output.push(LooperMessage::ResourceManagerMessage(
                            ResourceManagerMessage::Update(token, data),
                        ));
                    }
                }
            }

            LooperMessage::Render(context_id, image, force_redraw) => {
                let tag = image.tag().to_string();
                render_messages.insert((context_id, tag), (image, force_redraw));
            }
            LooperMessage::RequestRedraw(target) => {
                redraw_target = match (redraw_target.take(), target) {
                    (None, t) => Some(t),
                    (Some(RedrawTarget::AllDisplays), _) | (_, RedrawTarget::AllDisplays) => {
                        Some(RedrawTarget::AllDisplays)
                    }
                    (
                        Some(RedrawTarget::SpecificDisplays(mut a)),
                        RedrawTarget::SpecificDisplays(b),
                    ) => {
                        for id in b {
                            if !a.contains(&id) {
                                a.push(id);
                            }
                        }
                        Some(RedrawTarget::SpecificDisplays(a))
                    }
                };
            }
            LooperMessage::Exit => return vec![LooperMessage::Exit],
            other => {
                if let Some(frame) = pending.take() {
                    output.push(frame.into_message());
                }
                output.push(other);
            }
        }
    }

    let has_display_list = pending.is_some();
    for ((context_id, _), (image, force_redraw)) in render_messages {
        let force_redraw = if has_display_list { false } else { force_redraw };
        if force_redraw {
            redraw_target = Some(RedrawTarget::AllDisplays);
        }
        output.push(LooperMessage::Render(context_id, image, false));
    }

    if let Some(frame) = pending {
        output.push(frame.into_message());
    } else if let Some(target) = redraw_target {
        output.push(LooperMessage::RequestRedraw(target));
    }

    output
}

impl LooperMessage {
    /// Extracts the view descriptors from the looper message and optionally updates the renderer.
    pub fn extract_view_descriptor(
        self,
    ) -> (Option<ViewDescriptors>, Option<Arc<DesignComposeDefinition>>) {
        match self {
            LooperMessage::DisplayList(dl) => (Some(dl), None),
            LooperMessage::DocumentAndDisplayList(doc, dl, _) => {
                // Load the images from the new doc.
                (Some(dl), Some(doc))
            }
            LooperMessage::DisplayListAndCamera(dl) => (Some(dl), None),
            _ => (None, None),
        }
    }
}

/// Loads any resources (images, etc..) from the document.
pub fn load_resources_from_doc(
    renderer: &mut dyn Renderer,
    doc: &DesignComposeDefinition,
) -> Result<(), Error> {
    // Load the images from the new doc.
    renderer.load_images(doc, None)?;
    Ok(())
}

/// Represents an external renderer that integrates with the HAR looper.
pub struct ExternalRenderer {
    /// The list of display IDs that this external renderer targets.
    pub displays: Vec<DisplayId>,
    /// A unique identifier for this external renderer context.
    pub context_id: String,
    /// A sender channel for messages from the looper back to this external renderer.
    pub message_port: Sender<ExternalRendererMessage>,
}

/// Represents an externally rendered scene managed by the HAR looper.
pub struct ExternalScene {
    /// The ID of the external renderer context responsible for this scene.
    pub context_id: String,
    /// A tag (typically a node name) identifying this scene.
    pub tag: String,
    /// Indicates whether this scene is currently considered visible.
    pub scene_visible: bool,
    /// The width of the external rendering node bounds.
    pub width: u32,
    /// The height of the external rendering node bounds.
    pub height: u32,
}

/// Messages sent from the HAR looper to external renderers.
#[derive(Debug)]
pub enum ExternalRendererMessage {
    /// Whether the scene identified by the specified tag is currently visible
    /// on the specified display. Also contains the dynamic dimensions bounds from
    /// the layout engine.
    SceneVisible(String, DisplayId, bool, u32, u32),
    /// Indicates that HAR has started rendering a frame
    RenderStart,
    /// Indicates that HAR has finished swapping buffers and has presented a new
    /// frame
    SwapComplete,
    /// A point of a touch (or mouse) sequence that belongs to the scene with the tag `tag`.
    /// A sequence belongs to a scene when it starts inside the scene's node where no
    /// interactive node of the document takes it; all its points then come here, up to its
    /// end, wherever they are. The position is in display pixels from the node's top left
    /// corner.
    Touch {
        /// Tag of the scene.
        tag: String,
        /// Whether the point starts, moves or ends.
        event_type: crate::user_input::RawInputEventType,
        /// The finger; 0 for a device that names none.
        pointer_id: u64,
        /// Horizontal position in the node.
        x: f64,
        /// Vertical position in the node.
        y: f64,
    },
}

/// Deprecated: The `Importance` trait is scheduled to be removed in favor of using IterAvailable.
#[allow(deprecated)]
impl Importance for ExternalRendererMessage {
    fn is_important(&self) -> bool {
        match &self {
            // SceneVisible should be processed.
            ExternalRendererMessage::SceneVisible(_, _, _, _, _) => true,
            // RenderStart can be dropped if the external renderer has fallen behind.
            ExternalRendererMessage::RenderStart => false,
            // SwapComplete can be dropped if the external renderer has fallen behind.
            ExternalRendererMessage::SwapComplete => false,
            // A dropped point can leave a finger down in the scene.
            ExternalRendererMessage::Touch { .. } => true,
        }
    }
}

/// Creates a new `ResourceManagerClient`.
///
/// # Arguments
///
/// * `sender` - The sender part of a channel to send messages on.
/// * `conv` - A conversion function to transform a `ResourceManagerMessage<T>` into the
///   channel's message type `U`.
pub fn create_resource_manager_client(
    sender: mpsc::Sender<LooperMessage>,
) -> ResourceManagerClient {
    ResourceManagerClient { sender }
}

/// `ResourceManagerClient` provides a public interface for interacting with the `ResourceManager`.
/// It allows for loading and updating resources asynchronously. It is generic over the resource
/// type `T` and the message type `U` that is sent over the channel.
#[derive(Clone)]
pub struct ResourceManagerClient {
    sender: Sender<LooperMessage>,
}

impl ResourceManagerClient {
    /// Loads data into the `ResourceManager`.
    ///
    /// # Arguments
    ///
    /// * `data` - The data to be loaded.
    ///
    /// # Returns
    ///
    /// A `Result` which is `Ok` containing a `ResourceToken` for the newly loaded resource,
    /// or an `Err` with a `ResourceManagerError`.
    pub fn load(&self, data: RawImageData) -> Result<ResourceToken, ResourceManagerError> {
        self.send_load_message(Resource::Raster(Arc::new(data)))
    }

    /// Loads vector data into the `ResourceManager`.
    pub fn load_vector(&self, data: VectorImage) -> Result<ResourceToken, ResourceManagerError> {
        self.send_load_message(Resource::Vector(Arc::new(data)))
    }

    fn send_load_message(&self, resource: Resource) -> Result<ResourceToken, ResourceManagerError> {
        let (response_sender, response_receiver) = mpsc::channel();
        let message = ResourceManagerMessage::Load(resource, response_sender);
        self.sender
            .send(LooperMessage::ResourceManagerMessage(message))
            .map_err(|e| ResourceManagerError::SendError(e.to_string()))?;
        log::info!("Message sent, waiting");
        response_receiver.recv()?
    }

    /// Updates an existing resource in the `ResourceManager`.
    ///
    /// # Arguments
    ///
    /// * `token` - The `ResourceToken` of the resource to be updated.
    /// * `data` - The new data.
    ///
    /// # Returns
    ///
    /// A `Result` which is `Ok` on successful update, or an `Err` with a `ResourceManagerError`.
    pub fn update(
        &self,
        token: ResourceToken,
        data: RawImageData,
    ) -> Result<(), ResourceManagerError> {
        log::trace!("Update {token:?} with raw data: {data:?}");
        let message = ResourceManagerMessage::Update(token, Resource::Raster(Arc::new(data)));
        self.sender
            .send(LooperMessage::ResourceManagerMessage(message))
            .map_err(|e| ResourceManagerError::SendError(e.to_string()))
    }
}

#[cfg(test)]
mod display_id_tests {
    use super::*;

    #[test]
    fn test_display_id_new() {
        let display_id = DisplayId::new(42);
        assert_eq!(display_id.get_raw_id(), 42);
    }

    #[test]
    fn test_display_id_display() {
        let display_id = DisplayId::new(123);
        assert_eq!(format!("{}", display_id), "123");
    }
}

#[cfg(test)]
mod tick_output_tests {
    use super::*;

    #[test]
    fn test_tick_output_add_screenshot() {
        let mut tick_output = TickOutput::default();
        assert!(tick_output.screenshots.is_none());

        let screenshot1 =
            Screenshot { display_id: DisplayId::new(0), width: 10, height: 10, data: vec![] };
        tick_output.add_screenshot(screenshot1);
        assert_eq!(tick_output.screenshots.as_ref().unwrap().len(), 1);

        let screenshot2 =
            Screenshot { display_id: DisplayId::new(1), width: 20, height: 20, data: vec![] };
        tick_output.add_screenshot(screenshot2);
        assert_eq!(tick_output.screenshots.as_ref().unwrap().len(), 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user_input::RawInputEventType;
    use display_list::DisplayListEntry;
    use squoosh::drawable::bounds::Rect;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::mpsc::channel;

    // Mock ExternalImage for testing Render messages
    #[derive(Debug)]
    struct MockExternalImage {
        tag_name: String,
    }
    impl ExternalImage for MockExternalImage {
        fn width(&self) -> u32 {
            10
        }
        fn height(&self) -> u32 {
            10
        }
        fn tag(&self) -> &str {
            &self.tag_name
        }

        /// # Safety
        ///
        /// This is safe because it is unimplemented.
        unsafe fn bind_texture_backing(&self) -> Result<(), external_image::Error> {
            unimplemented!("MockExternalImage::bind_texture_backing")
        }
    }

    // Helper to create a simple ViewDescriptor with a unique element for identification
    #[cfg(test)]
    fn create_view_descriptor(display_id: u32, entry_id: u32) -> ViewDescriptor<'static> {
        let entry = DisplayListEntry {
            bounds: Rect::new(0f32, 0f32, 15f32, 16f32),
            absolute_bounds: Rect::new(0f32, 0f32, 15f32, 16f32),
            appearance: DisplayListAppearance::Image {
                name: ResourceToken::new(entry_id as _, 00u64),
                width: 17,
                height: 18,
                fill: true,
                opacity: 1f32,
            },
            name: Some(format!("entry_{}", entry_id).into()),
            interactive: false,
        };
        let backing =
            Box::leak(vec![core::mem::MaybeUninit::new(0u8); 1024 * 1024].into_boxed_slice());
        let bump = Box::leak(Box::new(rustutils::bump::Bump::new_slice(backing)));
        let mut entries = bump.alloc_vec(1).unwrap();
        let _ = entries.push(entry);
        let display_list = DisplayList::new(entries);
        ViewDescriptor::new(DisplayId::new(display_id), display_list, None)
    }

    // Helper to create a mock document
    fn create_mock_doc() -> Arc<DesignComposeDefinition> {
        Arc::new(DesignComposeDefinition::default())
    }

    // Helper to check if a specific entry exists in a display list
    fn list_contains_entry(list: &[DisplayListEntry], entry_id: u32) -> bool {
        let expected_name = format!("entry_{}", entry_id);
        list.iter()
            .any(|entry| entry.name.as_ref().map(|n| n.as_ref()) == Some(expected_name.as_str()))
    }

    /// Checks if any ViewDescriptor in the slice matches the display_id
    /// AND its display_list contains the specified rect_id.
    fn view_descriptor_contains_entry_for_display(
        descriptors: &[ViewDescriptor],
        display_id: u32,
        entry_id: u32,
    ) -> bool {
        descriptors
            .iter()
            .find(|desc| desc.display_id.get_raw_id() == display_id) // Find the descriptor for the display
            .is_some_and(|desc| list_contains_entry(&desc.display_list, entry_id))
    }

    #[test]
    fn test_empty_input() {
        let input = vec![];
        let output = filter_messages(input);
        assert!(output.is_empty(), "expected to be empty");
    }

    #[test]
    fn test_single_display_list_multiple_displays() {
        let input = vec![LooperMessage::DisplayList(ViewDescriptors::new(
            RenderToken::zero(),
            vec![create_view_descriptor(0, 1), create_view_descriptor(2, 3)],
        ))];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::DisplayList(v)
            if v.views().len() == 2 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 1) &&
            view_descriptor_contains_entry_for_display(v.views(), 2, 3),
        ));
    }

    #[test]
    fn test_multiple_display_lists_same_display() {
        let input = vec![
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
            // Same display, later list
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 2)],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should only contain the last ViewDescriptor (entry_id 2)
        assert!(matches!(&output[0], LooperMessage::DisplayList(v)
             if v.views().len() == 1 &&
             view_descriptor_contains_entry_for_display(v.views(), 0, 2),
        ));
    }

    #[test]
    fn test_multiple_display_lists_different_displays() {
        let input = vec![
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(1, 1)],
            )),
            // Later for display 0. This is unusual, but let's test it anyway.
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 2)],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 3);

        if let LooperMessage::DisplayList(descriptors) = &output[0] {
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 0, 1));
        } else {
            panic!("Expected DisplayList");
        }
        if let LooperMessage::DisplayList(descriptors) = &output[1] {
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 1, 1));
        } else {
            panic!("Expected DisplayList");
        }
        if let LooperMessage::DisplayList(descriptors) = &output[2] {
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 0, 2));
        } else {
            panic!("Expected DisplayList");
        }
    }

    #[test]
    fn test_display_list_and_camera() {
        let input = vec![
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
            LooperMessage::DisplayListAndCamera(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 2)],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should be DisplayListAndCamera with the latest descriptor (entry_id 2)
        assert!(matches!(&output[0], LooperMessage::DisplayListAndCamera(v)
            if v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 2),
        ));
    }

    #[test]
    fn test_camera_then_display_list_same_display() {
        let input = vec![
            LooperMessage::DisplayListAndCamera(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
            // Overwrites previous
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 2)],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should still be DisplayListAndCamera because camera was updated, but with entry 2
        assert!(matches!(&output[0], LooperMessage::DisplayListAndCamera(v)
            if v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 2),
        ));
    }

    #[test]
    fn test_document_invalidates_cache() {
        let doc = create_mock_doc();
        // Descriptor associated with the doc
        let vd_doc = create_view_descriptor(0, 10);
        let input = vec![
            // Should be discarded by the next message
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                ViewDescriptors::new(RenderToken::zero(), vec![vd_doc]),
                ImageKeyMap::new(),
            ),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should only contain the DocumentAndDisplayList message
        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 10),
        ));
    }

    #[test]
    fn test_document_then_display_list() {
        let doc = create_mock_doc();
        let vd_doc = create_view_descriptor(0, 10);
        let vd_after_doc = create_view_descriptor(0, 11);
        let input = vec![
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                ViewDescriptors::new(RenderToken::zero(), vec![vd_doc]),
                ImageKeyMap::new(),
            ),
            // Should be kept because it's an update after a doc change.
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![vd_after_doc],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // First message should contain the DocumentAndDisplayList message
        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 11),
        ));
    }

    #[test]
    fn test_document_then_camera() {
        let doc = create_mock_doc();
        let vd_doc = create_view_descriptor(0, 10);
        let vd_camera_after_doc = create_view_descriptor(0, 12);
        let input = vec![
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                ViewDescriptors::new(RenderToken::zero(), vec![vd_doc]),
                ImageKeyMap::new(),
            ),
            // Should be kept because it's an update after a doc change.
            LooperMessage::DisplayListAndCamera(ViewDescriptors::new(
                RenderToken::zero(),
                vec![vd_camera_after_doc],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 2);
        assert!(
            matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, _, _) if Arc::ptr_eq(d, &doc))
        );
        assert!(
            matches!(&output[1], LooperMessage::DisplayListAndCamera(v) if view_descriptor_contains_entry_for_display(v.views(), 0, 12))
        );
    }

    #[test]
    fn test_important_messages_pass_through() {
        let (tx, _) = channel();
        let display_id = DisplayId::new(0);
        let context_id = "ctx1".to_string();
        let tag = "tag1".to_string();
        let image: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });

        let input = vec![
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
            LooperMessage::RegisterExternalRenderer(
                vec![display_id],
                context_id.clone(),
                tx.clone(),
            ), // Important
            LooperMessage::RegisterExternalScene(context_id.clone(), tag.clone()),
            LooperMessage::Render(context_id.clone(), image, false),
        ];

        // Need a new image for the assertion as the previous one was moved
        let expected_image: Box<dyn ExternalImage> =
            Box::new(MockExternalImage { tag_name: tag.clone() });

        let output = filter_messages(input);
        assert_eq!(output.len(), 4); // 3 important + 1 consolidated DisplayList

        // Check the consolidated DisplayList is first (chronological order)
        assert!(matches!(&output[0], LooperMessage::DisplayList(v)
            if v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 1),
        ));

        // Check important messages are present and in order
        assert!(matches!(&output[1], LooperMessage::RegisterExternalRenderer(d, id, _)
            if d == &vec![display_id] && id == &context_id));
        assert!(matches!(&output[2], LooperMessage::RegisterExternalScene(id, t)
            if id == &context_id && t == &tag));
        assert!(matches!(&output[3], LooperMessage::Render(id, img, _)
            if id == &context_id && img.tag() == expected_image.tag()));
    }

    #[test]
    fn test_exit_message_clears_all() {
        let (tx, _) = channel();
        let display_id = DisplayId::new(0);
        let context_id = "ctx1".to_string();
        let tag = "tag1".to_string();
        let image: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });

        let input = vec![
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
            LooperMessage::RegisterExternalRenderer(
                vec![display_id],
                context_id.clone(),
                tx.clone(),
            ),
            // Exit message should be the only one returned
            LooperMessage::Exit,
            LooperMessage::RegisterExternalScene(context_id.clone(), tag.clone()),
            LooperMessage::Render(context_id.clone(), image, false),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::Exit));
    }

    #[test]
    fn test_complex_mix() {
        let doc = create_mock_doc();
        let (tx, _) = channel();
        let display_id0 = DisplayId::new(0);
        let context_id = "ctx1".to_string();

        let input = vec![
            // This message will be invalidated by the next message.
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1), create_view_descriptor(1, 2)],
            )),
            // This message turns DLs into DisplayListAndCamera, to flag a camera update.
            // The camera update detail should be kept for later, but the DL will be invalidated
            // later.
            LooperMessage::DisplayListAndCamera(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 3)],
            )),
            // Important messages are always delivered.
            LooperMessage::RegisterExternalRenderer(
                vec![display_id0],
                context_id.clone(),
                tx.clone(),
            ),
            // This message will be invalidated by the next message.
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(1, 4)],
            )),
            // This message invalidates the previous one
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(1, 5)],
            )),
            // This message invalidates existing DisplayList or DisplayListAndCamera messages.
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                ViewDescriptors::new(
                    RenderToken::zero(),
                    vec![create_view_descriptor(0, 6), create_view_descriptor(2, 7)],
                ),
                ImageKeyMap::new(),
            ),
            // This message arrives after a new DocumentAndDisplayList, this will override the
            // display list in the previous message. Then this message will be dropped.
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 8)],
            )),
            // But this message adds a dl for a new display so it will be kept.
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(2, 9)],
            )),
        ];

        let output = filter_messages(input);
        assert_eq!(output.len(), 7);

        if let LooperMessage::DisplayList(descriptors) = &output[0] {
            assert_eq!(descriptors.views().len(), 2);
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 0, 1));
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 1, 2));
        } else {
            panic!("Expected DisplayList");
        }

        if let LooperMessage::DisplayListAndCamera(descriptors) = &output[1] {
            assert_eq!(descriptors.views().len(), 1);
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 0, 3));
        } else {
            panic!("Expected DisplayListAndCamera");
        }

        assert!(matches!(&output[2], LooperMessage::RegisterExternalRenderer(d, id, _)
            if d == &vec![display_id0] &&
            id == &context_id));

        if let LooperMessage::DisplayList(descriptors) = &output[3] {
            assert_eq!(descriptors.views().len(), 1);
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 1, 5));
        } else {
            panic!("Expected DisplayList");
        }

        if let LooperMessage::DocumentAndDisplayList(d, descriptors, _) = &output[4] {
            assert!(Arc::ptr_eq(d, &doc));
            assert_eq!(descriptors.views().len(), 2);
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 0, 6));
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 2, 7));
        } else {
            panic!("Expected DocumentAndDisplayList");
        }

        if let LooperMessage::DisplayList(descriptors) = &output[5] {
            assert_eq!(descriptors.views().len(), 1);
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 0, 8));
        } else {
            panic!("Expected DisplayList");
        }

        if let LooperMessage::DisplayList(descriptors) = &output[6] {
            assert_eq!(descriptors.views().len(), 1);
            assert!(view_descriptor_contains_entry_for_display(descriptors.views(), 2, 9));
        } else {
            panic!("Expected DisplayList");
        }
    }

    #[test]
    fn test_no_additional_dl_after_doc_update() {
        let doc = create_mock_doc();
        let input = vec![
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                ViewDescriptors::new(RenderToken::zero(), vec![create_view_descriptor(0, 10)]),
                ImageKeyMap::new(),
            ), // vd_doc moved
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should only contain the DocumentAndDisplayList message
        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 10),
        ));
    }

    #[test]
    fn test_dl_added_if_no_doc() {
        let input = vec![LooperMessage::DisplayList(ViewDescriptors::new(
            RenderToken::zero(),
            vec![create_view_descriptor(0, 1)],
        ))];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::DisplayList(v)
            if v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 1),
        ));
    }

    #[test]
    fn test_update_display_size_passes_through() {
        let display_id = DisplayId::new(0);
        let dpi = 160.0;
        let size = Size::new(1024.0, 768.0);
        let input = vec![LooperMessage::UpdateDisplaySize(display_id, dpi, size)];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::UpdateDisplaySize(d, dp, s)
            if *d == display_id &&
            *dp == dpi &&
            *s == size,
        ));
    }

    #[test]
    fn test_document_with_image_keys_then_display_list() {
        let doc = create_mock_doc();
        let vd_doc = create_view_descriptor(0, 10);
        let vd_after_doc = create_view_descriptor(0, 11);

        let mut image_keys = ImageKeyMap::new();
        image_keys.0.insert(DisplayId::new(0), HashSet::from(["image1".to_string()]));

        let input = vec![
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                ViewDescriptors::new(RenderToken::zero(), vec![vd_doc]),
                image_keys.clone(),
            ),
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![vd_after_doc],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);

        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, ik)
            if Arc::ptr_eq(d, &doc) &&
            v.views().len() == 1 &&
            view_descriptor_contains_entry_for_display(v.views(), 0, 11) &&
            ik.len() == 1 &&
            ik.get(&DisplayId::new(0)).unwrap().contains("image1"),
        ));
    }

    struct MockEventListener {
        node_id_to_consume: String,
        actual_event: MockResult,
    }
    impl UiEventListener for MockEventListener {
        fn handle_event(&mut self, event: UserInputEvent) -> HandleEventStatus {
            self.actual_event.replace(event.clone());

            // Consume when the given node id was found.
            if let UserInputEvent::TouchEvent(touch_event) = &event {
                if touch_event.node_id == self.node_id_to_consume {
                    HandleEventStatus::Consumed
                } else {
                    HandleEventStatus::NotConsumed
                }
            } else {
                HandleEventStatus::NotConsumed
            }
        }
    }

    #[derive(Clone, Debug, Default)]
    struct MockResult(Rc<RefCell<Option<UserInputEvent>>>);
    impl MockResult {
        fn replace(&self, user_input_event: UserInputEvent) {
            let mut mut_content =
                self.0.try_borrow_mut().expect("Cannot mut borrow internal state");
            mut_content.replace(user_input_event);
        }

        fn actual(&self) -> Option<UserInputEvent> {
            self.0.borrow().clone()
        }
    }
    impl MockEventListener {
        fn new(node_id_to_consume: impl Into<String>, mock_result: &MockResult) -> Self {
            Self {
                node_id_to_consume: node_id_to_consume.into(),
                actual_event: mock_result.clone(),
            }
        }
    }

    fn create_raw_user_input(event_type: RawInputEventType) -> RawUserInputEvent {
        RawUserInputEvent {
            display_id: DisplayId::new(0),
            x: 1.0,
            y: 2.0,
            event_type,
            pointer_id: None,
        }
    }

    #[test]
    fn test_dispatch_raw_user_input_no_nodes_not_consumed() {
        // GIVEN
        let mock_result = MockResult::default();
        let mut event_listener: Box<dyn UiEventListener> =
            Box::new(MockEventListener::new("node1", &mock_result));

        // WHEN
        UserInputDispatcher::dispatch_raw_user_input(
            vec![],
            create_raw_user_input(RawInputEventType::TouchMove),
            &mut event_listener,
        );

        // THEN
        let actual = mock_result.actual().unwrap();
        assert!(matches!(
            actual,
            UserInputEvent::RawUserInputEvent(RawUserInputEvent {
                display_id: DisplayId(0),
                x: 1.0,
                y: 2.0,
                event_type: RawInputEventType::TouchMove,
                pointer_id: None
            })
        ));
    }

    #[test]
    fn test_dispatch_raw_user_input_consumed() {
        // GIVEN
        let mock_result = MockResult::default();
        let mut event_listener: Box<dyn UiEventListener> =
            Box::new(MockEventListener::new("node1", &mock_result));
        let node_id = "node1";

        // WHEN
        UserInputDispatcher::dispatch_raw_user_input(
            vec![node_id.to_string()],
            create_raw_user_input(RawInputEventType::TouchEnd),
            &mut event_listener,
        );

        // THEN
        let actual = mock_result.actual().unwrap();
        assert!(matches!(
            actual,
            UserInputEvent::TouchEvent(TouchEvent {
                triggering_event: RawUserInputEvent {
                    display_id: DisplayId(0),
                    x: 1.0,
                    y: 2.0,
                    event_type: RawInputEventType::TouchEnd,
                    pointer_id: None
                },
                node_id: _
            })
        ));

        if let UserInputEvent::TouchEvent(touch_event) = actual {
            assert_eq!(touch_event.node_id, node_id.to_string())
        } else {
            panic!("Wrong event received: {:?}", actual)
        }
    }

    #[test]
    fn test_dispatch_raw_user_input_not_consumed() {
        // GIVEN
        let mock_result = MockResult::default();
        let mut event_listener: Box<dyn UiEventListener> =
            Box::new(MockEventListener::new("node-not-exists", &mock_result));
        let node_id = "node1";

        // WHEN
        UserInputDispatcher::dispatch_raw_user_input(
            vec![node_id.to_string()],
            create_raw_user_input(RawInputEventType::TouchEnd),
            &mut event_listener,
        );

        // THEN
        let actual = mock_result.actual().unwrap();
        assert!(matches!(
            actual,
            UserInputEvent::RawUserInputEvent(RawUserInputEvent {
                display_id: DisplayId(0),
                x: 1.0,
                y: 2.0,
                event_type: RawInputEventType::TouchEnd,
                pointer_id: None
            })
        ));
    }

    #[test]
    fn test_dispatch_raw_user_input_multiple_nodes_first_consumes() {
        // GIVEN
        let mock_result = MockResult::default();
        let mut event_listener: Box<dyn UiEventListener> =
            Box::new(MockEventListener::new("node1", &mock_result));
        let node_id = "node1";

        // WHEN
        UserInputDispatcher::dispatch_raw_user_input(
            vec!["node1".to_string(), "node2".to_string()],
            create_raw_user_input(RawInputEventType::TouchMove),
            &mut event_listener,
        );

        // THEN
        let actual = mock_result.actual().unwrap();
        assert!(matches!(
            actual,
            UserInputEvent::TouchEvent(TouchEvent {
                triggering_event: RawUserInputEvent {
                    display_id: DisplayId(0),
                    x: 1.0,
                    y: 2.0,
                    event_type: RawInputEventType::TouchMove,
                    pointer_id: None
                },
                node_id: _
            })
        ));

        if let UserInputEvent::TouchEvent(touch_event) = actual {
            assert_eq!(touch_event.node_id, node_id.to_string())
        } else {
            panic!("Wrong event received: {:?}", actual)
        }
    }

    #[test]
    fn test_dispatch_raw_user_input_multiple_nodes() {
        // GIVEN
        let mock_result = MockResult::default();
        let mut event_listener: Box<dyn UiEventListener> =
            Box::new(MockEventListener::new("node2", &mock_result));
        let node_id = "node2";

        // WHEN
        UserInputDispatcher::dispatch_raw_user_input(
            vec!["node1".to_string(), "node2".to_string()],
            create_raw_user_input(RawInputEventType::TouchMove),
            &mut event_listener,
        );

        // THEN
        let actual = mock_result.actual().unwrap();
        assert!(matches!(
            actual,
            UserInputEvent::TouchEvent(TouchEvent {
                triggering_event: RawUserInputEvent {
                    display_id: DisplayId(0),
                    x: 1.0,
                    y: 2.0,
                    event_type: RawInputEventType::TouchMove,
                    pointer_id: None
                },
                node_id: _
            })
        ));

        if let UserInputEvent::TouchEvent(touch_event) = actual {
            assert_eq!(touch_event.node_id, node_id.to_string())
        } else {
            panic!("Wrong event received: {:?}", actual)
        }
    }

    #[cfg(test)]
    mod extract_view_descriptor_tests {
        use super::*;
        use std::sync::mpsc::channel;
        use std::sync::Arc;

        #[test]
        fn test_extract_from_display_list() {
            let view_descriptors = vec![create_view_descriptor(1, 101)];
            let message = LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                view_descriptors,
            ));

            let (extracted_views, doc) = message.extract_view_descriptor();
            let extracted_views = extracted_views.unwrap();

            assert_eq!(extracted_views.views().len(), 1);
            assert_eq!(extracted_views.views()[0].display_id.get_raw_id(), 1);
            assert!(list_contains_entry(&extracted_views.views()[0].display_list, 101));
            assert!(doc.is_none());
        }

        #[test]
        fn test_extract_from_document_and_display_list() {
            let view_descriptors = vec![create_view_descriptor(2, 102)];
            let test_doc = create_mock_doc();
            let message = LooperMessage::DocumentAndDisplayList(
                test_doc.clone(),
                ViewDescriptors::new(RenderToken::zero(), view_descriptors),
                ImageKeyMap::new(),
            );

            let (extracted_views, doc) = message.extract_view_descriptor();
            let extracted_views = extracted_views.unwrap();

            assert_eq!(extracted_views.views().len(), 1);
            assert_eq!(extracted_views.views()[0].display_id.get_raw_id(), 2);
            assert!(list_contains_entry(&extracted_views.views()[0].display_list, 102));
            assert!(doc.is_some());
            assert!(Arc::ptr_eq(&doc.unwrap(), &test_doc));
        }

        #[test]
        fn test_extract_from_display_list_and_camera() {
            let view_descriptors = vec![create_view_descriptor(3, 103)];
            let message = LooperMessage::DisplayListAndCamera(ViewDescriptors::new(
                RenderToken::zero(),
                view_descriptors,
            ));

            let (extracted_views, doc) = message.extract_view_descriptor();
            let extracted_views = extracted_views.unwrap();

            assert_eq!(extracted_views.views().len(), 1);
            assert_eq!(extracted_views.views()[0].display_id.get_raw_id(), 3);
            assert!(list_contains_entry(&extracted_views.views()[0].display_list, 103));
            assert!(doc.is_none());
        }

        #[test]
        fn test_extract_from_register_external_renderer() {
            let (tx, _) = channel::<ExternalRendererMessage>();
            let displays = vec![DisplayId::new(4), DisplayId::new(5)];
            let message = LooperMessage::RegisterExternalRenderer(
                displays.clone(),
                "test_id".to_string(),
                tx,
            );

            let (extracted_views, doc) = message.extract_view_descriptor();
            assert!(extracted_views.is_none());
            assert!(doc.is_none());
        }

        #[test]
        fn test_extract_from_other_messages() {
            let (_, _) = channel::<ExternalRendererMessage>();
            let image: Box<dyn ExternalImage> =
                Box::new(MockExternalImage { tag_name: "tag".to_string() });
            let messages = vec![
                LooperMessage::RegisterExternalScene("id".to_string(), "tag".to_string()),
                LooperMessage::Render("id".to_string(), image, false),
                LooperMessage::UpdateDisplaySize(DisplayId::new(1), 1.0, Size::new(1.0, 1.0)),
                LooperMessage::Exit,
                LooperMessage::DispatchUserInputEvent(UserInputEvent::RawUserInputEvent(
                    create_raw_user_input(RawInputEventType::TouchMove),
                )),
            ];

            for message in messages {
                let (views, doc) = message.extract_view_descriptor();
                assert!(views.is_none());
                assert!(doc.is_none());
            }
        }

        #[test]
        fn test_filter_resource_manager_update() {
            let token1 = ResourceToken::new(1, 0);
            let token2 = ResourceToken::new(2, 0);
            let data1 = RawImageData::new(vec![1], 1, 1);
            let data2 = RawImageData::new(vec![2], 1, 1);
            let data3 = RawImageData::new(vec![3], 1, 1);

            let input = vec![
                LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(
                    token1,
                    Resource::Raster(Arc::new(data1.clone())),
                )),
                LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(
                    token2,
                    Resource::Raster(Arc::new(data3.clone())),
                )),
                LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(
                    token1,
                    Resource::Raster(Arc::new(data2.clone())),
                )),
            ];

            let output = filter_messages(input);
            assert_eq!(output.len(), 2);

            if let LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(t, d)) =
                &output[0]
            {
                assert_eq!(*t, token2);
                if let Resource::Raster(d) = d {
                    assert_eq!(d.data, data3.data);
                } else {
                    panic!("Expected Resource::Raster");
                }
            } else {
                panic!("Unexpected message at 0");
            }

            if let LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(t, d)) =
                &output[1]
            {
                assert_eq!(*t, token1);
                if let Resource::Raster(d) = d {
                    assert_eq!(d.data, data2.data);
                } else {
                    panic!("Expected Resource::Raster");
                }
            } else {
                panic!("Unexpected message at 1");
            }
        }
    }

    #[test]
    fn test_render_message_consolidation() {
        let context_id = "ctx1".to_string();
        let tag = "tag1".to_string();
        let image1: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });
        let image2: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });

        // Multiple Renders, same tag. Only last one kept.
        // Also has DisplayList, so force should be false.
        let input = vec![
            LooperMessage::Render(context_id.clone(), image1, true),
            LooperMessage::Render(context_id.clone(), image2, true),
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
        ];

        let output = filter_messages(input);
        assert_eq!(output.len(), 2);

        if let LooperMessage::Render(id, img, force_redraw) = &output[0] {
            assert_eq!(id, &context_id);
            assert_eq!(img.tag(), tag);
            assert!(!force_redraw); // Should be false
        } else {
            panic!("Expected Render");
        }

        assert!(matches!(&output[1], LooperMessage::DisplayList(_)));
    }

    #[test]
    fn test_a_redraw_waits_for_the_frame_that_follows() {
        let start = std::time::Instant::now();
        let after = |ms: u64| start + std::time::Duration::from_millis(ms);
        let mut pacer = RedrawPacer::default();
        assert!(pacer.redraw_now(start), "no frame was drawn yet");

        // A frame of an animation: the next one is on its way, and shows the camera's frame.
        pacer.frame_drawn(true, start);
        assert!(!pacer.redraw_now(after(1)));
        assert!(!pacer.redraw_now(after(99)));
        assert!(pacer.redraw_now(after(100)), "the frame is late: the camera does not wait");

        // The frames keep coming: each one is waited for anew.
        pacer.frame_drawn(true, after(120));
        assert!(!pacer.redraw_now(after(150)));

        // The last frame of the animation: nothing follows, a redraw is drawn at once.
        pacer.frame_drawn(false, after(160));
        assert!(pacer.redraw_now(after(161)));
    }

    #[test]
    fn test_merged_frames_say_what_the_last_one_says() {
        let frame = |follows: bool| {
            let mut frame =
                ViewDescriptors::new(RenderToken::zero(), vec![create_view_descriptor(0, 1)]);
            frame.set_next_frame_follows(follows);
            LooperMessage::DisplayList(frame)
        };
        let follows = |input: Vec<LooperMessage>| {
            let output = filter_messages(input);
            assert_eq!(output.len(), 1, "the frames merge into the last one");
            match &output[0] {
                LooperMessage::DisplayList(frame) => frame.next_frame_follows(),
                other => panic!("Expected a display list, got {other:?}"),
            }
        };
        assert!(!follows(vec![frame(true), frame(false)]), "the animation ended");
        assert!(follows(vec![frame(false), frame(true)]), "an animation started");
    }

    #[test]
    fn test_render_force_to_request_redraw() {
        let context_id = "ctx1".to_string();
        let tag = "tag1".to_string();
        let image: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });

        // Render only (force_redraw=true converted to RequestRedraw(AllDisplays)).
        let input = vec![LooperMessage::Render(context_id.clone(), image, true)];
        let output = filter_messages(input);
        assert_eq!(output.len(), 2);
        if let LooperMessage::Render(id, img, force_redraw) = &output[0] {
            assert_eq!(id, &context_id);
            assert_eq!(img.tag(), tag);
            assert!(!force_redraw); // Should be false
        } else {
            panic!("Expected Render");
        }
        assert!(matches!(&output[1], LooperMessage::RequestRedraw(RedrawTarget::AllDisplays)));
    }

    #[test]
    fn test_request_redraw_consolidation() {
        // Single RequestRedraw
        let input1 = vec![LooperMessage::RequestRedraw(RedrawTarget::SpecificDisplays(vec![
            DisplayId::new(1),
        ]))];
        let output1 = filter_messages(input1);
        assert_eq!(output1.len(), 1);
        assert!(
            matches!(&output1[0], LooperMessage::RequestRedraw(RedrawTarget::SpecificDisplays(ids)) if ids == &vec![DisplayId::new(1)])
        );

        // Multiple RequestRedraw. Merged.
        let input2 = vec![
            LooperMessage::RequestRedraw(RedrawTarget::SpecificDisplays(vec![DisplayId::new(1)])),
            LooperMessage::RequestRedraw(RedrawTarget::SpecificDisplays(vec![DisplayId::new(2)])),
        ];
        let output2 = filter_messages(input2);
        assert_eq!(output2.len(), 1);
        if let LooperMessage::RequestRedraw(RedrawTarget::SpecificDisplays(ids)) = &output2[0] {
            assert!(ids.contains(&DisplayId::new(1)));
            assert!(ids.contains(&DisplayId::new(2)));
            assert_eq!(ids.len(), 2);
        } else {
            panic!("Expected RequestRedraw");
        }

        // Specific + All -> All
        let input3 = vec![
            LooperMessage::RequestRedraw(RedrawTarget::SpecificDisplays(vec![DisplayId::new(1)])),
            LooperMessage::RequestRedraw(RedrawTarget::AllDisplays),
        ];
        let output3 = filter_messages(input3);
        assert_eq!(output3.len(), 1);
        assert!(matches!(&output3[0], LooperMessage::RequestRedraw(RedrawTarget::AllDisplays)));
    }

    #[test]
    fn test_request_redraw_and_render_force_consolidation() {
        let context_id = "ctx1".to_string();
        let tag = "tag1".to_string();
        let image: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });

        // Mix of Render(force=true) and RequestRedraw. Render(force=true) implies AllDisplays.
        let input = vec![
            LooperMessage::Render(context_id.clone(), image, true),
            LooperMessage::RequestRedraw(RedrawTarget::SpecificDisplays(vec![DisplayId::new(1)])),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 2);
        assert!(matches!(&output[0], LooperMessage::Render(_, _, false)));
        assert!(matches!(&output[1], LooperMessage::RequestRedraw(RedrawTarget::AllDisplays)));
    }

    #[test]
    fn test_request_redraw_and_display_list() {
        // RequestRedraw and DisplayList. RequestRedraw dropped.
        let input = vec![
            LooperMessage::RequestRedraw(RedrawTarget::AllDisplays),
            LooperMessage::DisplayList(ViewDescriptors::new(
                RenderToken::zero(),
                vec![create_view_descriptor(0, 1)],
            )),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::DisplayList(_)));
    }

    #[test]
    fn test_resource_manager_client_channel_concurrency_stress() {
        use crate::resource_manager::ResourceManager;
        use std::sync::mpsc;
        use std::sync::{Arc, Barrier, Mutex};
        use std::thread;

        let mut manager = ResourceManager::new();
        let (tx, rx) = mpsc::channel::<LooperMessage>();

        // Spawn a thread to act as the looper processing messages
        let looper_handle = thread::spawn(move || {
            while let Ok(msg) = rx.recv() {
                match msg {
                    LooperMessage::ResourceManagerMessage(rm_msg) => {
                        manager.handle_message(rm_msg);
                    }
                    LooperMessage::Exit => break,
                    _ => {}
                }
            }
        });

        let client = create_resource_manager_client(tx.clone());
        let num_threads = 10;
        let ops_per_thread = 100;
        let barrier = Arc::new(Barrier::new(num_threads));
        let mut handles = vec![];
        let all_tokens = Arc::new(Mutex::new(Vec::new()));

        for t_idx in 0..num_threads {
            let client_clone = client.clone();
            let barrier_clone = barrier.clone();
            let all_tokens_clone = all_tokens.clone();

            handles.push(thread::spawn(move || {
                barrier_clone.wait();
                let mut local_tokens = vec![];

                for i in 0..ops_per_thread {
                    let unique_val = (t_idx * 10000 + i) as u32;
                    let data = RawImageData::new(unique_val.to_be_bytes().to_vec(), 1, 1);

                    // Concurrently load
                    let token = client_clone.load(data).unwrap();
                    local_tokens.push(token);

                    // Concurrently update
                    if i % 2 == 0 {
                        let new_data =
                            RawImageData::new((unique_val + 1000).to_be_bytes().to_vec(), 1, 1);
                        client_clone.update(token, new_data).unwrap();
                    }
                }

                all_tokens_clone.lock().unwrap().extend(local_tokens);
            }));
        }

        for h in handles {
            h.join().unwrap();
        }

        // Exit the looper
        tx.send(LooperMessage::Exit).unwrap();
        looper_handle.join().unwrap();

        // Verify tokens are unique
        let tokens = all_tokens.lock().unwrap();
        let token_set: std::collections::HashSet<ResourceToken> = tokens.iter().cloned().collect();
        assert_eq!(token_set.len(), tokens.len());
    }
}
