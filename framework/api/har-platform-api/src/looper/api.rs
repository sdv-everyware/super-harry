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
use har_monitoring::latency_tokens::resolution_token::ResolveLatencyToken;
use har_types::resources::{
    RawImageData, ResourceManagerError, ResourceManagerMessage, ResourceToken,
};
use squoosh::drawable::bounds::Size;
use std::collections::HashMap;
use std::collections::HashSet;
use std::ffi::c_void;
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

    /// Measures the size of an entry to be rendered (e.g. text paragraph size).
    fn measure_appearance(&self, appearance: &DisplayListAppearance)
        -> Result<Option<Size>, Error>;
}

/// Helps setting up a renderer
pub trait RendererHelper {
    /// Initializes the renderer:
    /// - loads fonts and resources
    fn initialize_renderer(&self, renderer: &mut dyn Renderer) -> Result<(), Error>;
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

/// An EGL display that can be shared between the HAR renderer and other
/// external renderers.  Represented here as a plain pointer to allow interop
/// between EGL/OpenGL ES APIs.
pub struct HarGlDisplay {
    display: *const c_void,
}

impl HarGlDisplay {
    /// Creates a `HarGlDisplay` from a raw pointer.
    pub fn from_ptr(display_ptr: *const c_void) -> Self {
        HarGlDisplay { display: display_ptr }
    }

    /// Returns the raw pointer to the EGL display.
    pub fn as_ptr(&self) -> *const c_void {
        self.display
    }
}

/// SAFETY: EGL Display pointers are thread-safe.
unsafe impl Send for HarGlDisplay {}

/// A UI looper.
///
/// # Safety
///
/// Implementors must ensure that the implementation of get_egl_display() is safe
/// (see Implementation safety note).
pub unsafe trait Looper<FactoryType: RendererHelper>: Sized {
    /// Create the looper.
    /// This method might initialize the display, opengl and other components for rendering.
    fn new(options: LooperOptions, renderer_factory: FactoryType) -> Result<Self, Error>;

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

    /// A frame of `display_id` was drawn: the display list the looper had last for it is on
    /// its way to the screen. harry's reducer paces its frames by this, one pre-render per
    /// frame drawn, instead of one per action (`reducer::Actions::FramePresented`).
    fn frame_presented(&mut self, _display_id: DisplayId) {}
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
pub struct ViewDescriptor {
    /// The ID of the display where this view should be rendered.
    pub display_id: DisplayId,
    /// The list of display entries that make up this view.
    pub display_list: DisplayList,
    /// Token for latency monitoring, to be resolved if/when the view is rendered.
    /// This token is used to track the time taken from when the view is requested
    /// until it is actually rendered on the screen.
    pub latency_token: Option<ResolveLatencyToken>,
}

impl ViewDescriptor {
    /// Creates a new `ViewDescriptor`.
    pub fn new(
        display_id: DisplayId,
        display_list: DisplayList,
        latency_token: Option<ResolveLatencyToken>,
    ) -> ViewDescriptor {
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
    /// A list of `ViewDescriptor`s, each describing a view to be rendered on a specific display.
    DisplayList(Vec<ViewDescriptor>),
    /// A new `DesignComposeDefinition` (document) and a list of `ViewDescriptor`s to render.
    DocumentAndDisplayList(Arc<DesignComposeDefinition>, Vec<ViewDescriptor>, ImageKeyMap),
    /// A list of `ViewDescriptor`s to render with a camera feed update.
    DisplayListAndCamera(Vec<ViewDescriptor>),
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
}

/// Filter messages to reduce backpressure.
///
/// This function will drop messages that we don't need to render because a new frame is already
/// available. Example if we get 2 display lists for the same display, we only take the most recent one
///
/// - `input`: A list of messages to reduce to decrease back pressure
/// - `output`: A list of messages to render
pub fn filter_messages(input: Vec<LooperMessage>) -> Vec<LooperMessage> {
    let mut output = Vec::new();
    let mut dl_per_display = HashMap::new();
    let mut camera_updated = false;
    let mut render_messages: HashMap<(String, String), (Box<dyn ExternalImage>, bool)> =
        HashMap::new();
    let mut redraw_target: Option<RedrawTarget> = None;
    let mut last_document: Option<(Arc<DesignComposeDefinition>, ImageKeyMap)> = None;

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
            LooperMessage::DisplayList(dl) => {
                // Save per-display DLs for the cache.
                for descriptor in dl {
                    let _ = dl_per_display.insert(descriptor.display_id.get_raw_id(), descriptor);
                }
            }
            LooperMessage::DocumentAndDisplayList(doc, dl, image_keys) => {
                // Invalidate existing cached DLs, because it is overwritten with a new document.
                // The new document should be still compatible with the old values/customizations, but
                // that is a assumption we cannot make without introducing risks.
                // Instead, we expect an update to each display after a document switch.
                dl_per_display.clear();
                cache_display_lists(&mut dl_per_display, dl);

                // Keep track of this message for later optimization
                last_document = Some((doc, image_keys));
            }
            LooperMessage::DisplayListAndCamera(dl) => {
                // Save that a camera update was triggered.
                camera_updated = true;
                // Save per-display DLs for the cache.
                cache_display_lists(&mut dl_per_display, dl);
            }
            LooperMessage::RegisterExternalRenderer(displays, id, sender) => {
                output.push(LooperMessage::RegisterExternalRenderer(displays, id, sender));
            }
            LooperMessage::RegisterExternalScene(id, tag) => {
                output.push(LooperMessage::RegisterExternalScene(id, tag));
            }
            LooperMessage::Render(context_id, image, force_redraw) => {
                let tag = image.tag().to_string();
                if force_redraw {
                    redraw_target = Some(RedrawTarget::AllDisplays);
                }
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
            LooperMessage::UpdateDisplaySize(display_id, dpi, size) => {
                output.push(LooperMessage::UpdateDisplaySize(display_id, dpi, size));
            }
            LooperMessage::Exit => return vec![LooperMessage::Exit],
            LooperMessage::DispatchUserInputEvent(event) => {
                output.push(LooperMessage::DispatchUserInputEvent(event));
            }
            LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(token, data)) => {
                if let Some(&last_index) = last_update_indices.get(&token) {
                    if i == last_index {
                        output.push(LooperMessage::ResourceManagerMessage(
                            ResourceManagerMessage::Update(token, data),
                        ));
                    }
                }
            }
            LooperMessage::ResourceManagerMessage(other) => {
                output.push(LooperMessage::ResourceManagerMessage(other));
            }
        }
    }

    let has_display_list = !dl_per_display.is_empty() || last_document.is_some() || camera_updated;
    for ((context_id, _), (image, force_redraw)) in render_messages {
        let force_redraw = if has_display_list { false } else { force_redraw };
        if force_redraw {
            match redraw_target {
                Some(RedrawTarget::AllDisplays) => {}
                _ => redraw_target = Some(RedrawTarget::AllDisplays),
            }
        }
        output.push(LooperMessage::Render(context_id, image, false));
    }

    let display_lists = dl_per_display.into_values().collect();

    let message_with_display_lists = if let Some((document, image_keys)) = last_document {
        Some(LooperMessage::DocumentAndDisplayList(document, display_lists, image_keys))
    } else if !display_lists.is_empty() {
        if camera_updated {
            Some(LooperMessage::DisplayListAndCamera(display_lists))
        } else {
            Some(LooperMessage::DisplayList(display_lists))
        }
    } else {
        redraw_target.map(LooperMessage::RequestRedraw)
    };

    if let Some(message_with_display_lists) = message_with_display_lists {
        output.push(message_with_display_lists);
    }

    output
}

/// Caches display lists per display ID.
///
/// If a `ViewDescriptor` for a given display ID already exists in `dl_per_display`,
/// it will be overwritten with the new one from `dl`.
fn cache_display_lists(dl_per_display: &mut HashMap<u32, ViewDescriptor>, dl: Vec<ViewDescriptor>) {
    for descriptor in dl {
        let _ = dl_per_display.insert(descriptor.display_id.get_raw_id(), descriptor);
    }
}

impl LooperMessage {
    /// Extracts the view descriptors from the looper message and optionally updates the renderer.
    pub fn extract_view_descriptor(
        self,
    ) -> (Vec<ViewDescriptor>, Option<Arc<DesignComposeDefinition>>) {
        match self {
            LooperMessage::DisplayList(dl) => (dl, None),
            LooperMessage::DocumentAndDisplayList(doc, dl, _) => {
                // Load the images from the new doc.
                (dl, Some(doc))
            }
            LooperMessage::DisplayListAndCamera(dl) => (dl, None),
            LooperMessage::RegisterExternalRenderer(displays, _, _) => {
                let views: Vec<ViewDescriptor> = displays
                    .iter()
                    .map(|d| ViewDescriptor::new(*d, DisplayList::new(), None))
                    .collect();
                (views, None)
            }
            LooperMessage::RegisterExternalScene(_, _) => (vec![], None),
            LooperMessage::Render(_, _, _) => (vec![], None),
            LooperMessage::RequestRedraw(_) => (vec![], None),
            LooperMessage::UpdateDisplaySize(_, _, _) => (vec![], None),
            LooperMessage::Exit => (vec![], None),
            LooperMessage::DispatchUserInputEvent(_) => (vec![], None),
            LooperMessage::ResourceManagerMessage(_) => (vec![], None),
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
        let (response_sender, response_receiver) = mpsc::channel();
        let message = ResourceManagerMessage::Load(data, response_sender);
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
        let message = ResourceManagerMessage::Update(token, data);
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
mod har_gl_display_tests {
    use super::*;

    #[test]
    fn test_har_gl_display_from_as_ptr() {
        let ptr = 0x1234 as *const c_void;
        let display = HarGlDisplay::from_ptr(ptr);
        assert_eq!(display.as_ptr(), ptr);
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
    fn create_view_descriptor(display_id: u32, entry_id: u32) -> ViewDescriptor {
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
            name: Some(format!("entry_{}", entry_id)),
            interactive: false,
        };
        let display_list = vec![entry].into();
        ViewDescriptor::new(DisplayId::new(display_id), display_list, None)
    }

    // Helper to create a mock document
    fn create_mock_doc() -> Arc<DesignComposeDefinition> {
        Arc::new(DesignComposeDefinition::default())
    }

    // Helper to check if a specific entry exists in a display list
    fn list_contains_entry(list: &[DisplayListEntry], entry_id: u32) -> bool {
        let expected_name = format!("entry_{}", entry_id);
        list.iter().any(|entry| entry.name == Some(expected_name.clone()))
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
        let input = vec![LooperMessage::DisplayList(vec![
            create_view_descriptor(0, 1),
            create_view_descriptor(2, 3),
        ])];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::DisplayList(v)
            if v.len() == 2 &&
            view_descriptor_contains_entry_for_display(v, 0, 1) &&
            view_descriptor_contains_entry_for_display(v, 2, 3),
        ));
    }

    #[test]
    fn test_multiple_display_lists_same_display() {
        let input = vec![
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
            // Same display, later list
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 2)]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should only contain the last ViewDescriptor (entry_id 2)
        assert!(matches!(&output[0], LooperMessage::DisplayList(v)
             if v.len() == 1 &&
             view_descriptor_contains_entry_for_display(v, 0, 2),
        ));
    }

    #[test]
    fn test_multiple_display_lists_different_displays() {
        let input = vec![
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
            LooperMessage::DisplayList(vec![create_view_descriptor(1, 1)]),
            // Later for display 0. This is unusual, but let's test it anyway.
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 2)]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::DisplayList(v) if v.len() == 2));

        // Check that the output contains the latest for each display
        if let LooperMessage::DisplayList(descriptors) = &output[0] {
            assert!(view_descriptor_contains_entry_for_display(descriptors, 0, 2));
            assert!(view_descriptor_contains_entry_for_display(descriptors, 1, 1));
        }
    }

    #[test]
    fn test_display_list_and_camera() {
        let input = vec![
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
            LooperMessage::DisplayListAndCamera(vec![create_view_descriptor(0, 2)]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should be DisplayListAndCamera with the latest descriptor (entry_id 2)
        assert!(matches!(&output[0], LooperMessage::DisplayListAndCamera(v)
            if v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 2),
        ));
    }

    #[test]
    fn test_camera_then_display_list_same_display() {
        let input = vec![
            LooperMessage::DisplayListAndCamera(vec![create_view_descriptor(0, 1)]),
            // Overwrites previous
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 2)]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should still be DisplayListAndCamera because camera was updated, but with entry 2
        assert!(matches!(&output[0], LooperMessage::DisplayListAndCamera(v)
            if v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 2),
        ));
    }

    #[test]
    fn test_document_invalidates_cache() {
        let doc = create_mock_doc();
        // Descriptor associated with the doc
        let vd_doc = create_view_descriptor(0, 10);
        let input = vec![
            // Should be discarded by the next message
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
            LooperMessage::DocumentAndDisplayList(doc.clone(), vec![vd_doc], ImageKeyMap::new()),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should only contain the DocumentAndDisplayList message
        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 10),
        ));
    }

    #[test]
    fn test_document_then_display_list() {
        let doc = create_mock_doc();
        let vd_doc = create_view_descriptor(0, 10);
        let vd_after_doc = create_view_descriptor(0, 11);
        let input = vec![
            LooperMessage::DocumentAndDisplayList(doc.clone(), vec![vd_doc], ImageKeyMap::new()),
            // Should be kept because it's an update after a doc change.
            LooperMessage::DisplayList(vec![vd_after_doc]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // First message should contain the DocumentAndDisplayList message
        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 11),
        ));
    }

    #[test]
    fn test_document_then_camera() {
        let doc = create_mock_doc();
        let vd_doc = create_view_descriptor(0, 10);
        let vd_camera_after_doc = create_view_descriptor(0, 12);
        let input = vec![
            LooperMessage::DocumentAndDisplayList(doc.clone(), vec![vd_doc], ImageKeyMap::new()),
            // Should be kept because it's an update after a doc change.
            LooperMessage::DisplayListAndCamera(vec![vd_camera_after_doc]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // First message should contain the DocumentAndDisplayList message, with updated display
        // lists.
        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 12),
        ));
    }

    #[test]
    fn test_important_messages_pass_through() {
        let (tx, _) = channel();
        let display_id = DisplayId::new(0);
        let context_id = "ctx1".to_string();
        let tag = "tag1".to_string();
        let image: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });

        let input = vec![
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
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

        // Check important messages are present and in order
        assert!(matches!(&output[0], LooperMessage::RegisterExternalRenderer(d, id, _)
            if d == &vec![display_id] && id == &context_id));
        assert!(matches!(&output[1], LooperMessage::RegisterExternalScene(id, t)
            if id == &context_id && t == &tag));
        assert!(matches!(&output[2], LooperMessage::Render(id, img, _)
            if id == &context_id && img.tag() == expected_image.tag()));

        // Check the consolidated DisplayList is last
        assert!(matches!(&output[3], LooperMessage::DisplayList(v)
            if v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 1),
        ));
    }

    #[test]
    fn test_exit_message_clears_all() {
        let (tx, _) = channel();
        let display_id = DisplayId::new(0);
        let context_id = "ctx1".to_string();
        let tag = "tag1".to_string();
        let image: Box<dyn ExternalImage> = Box::new(MockExternalImage { tag_name: tag.clone() });

        let input = vec![
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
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
            LooperMessage::DisplayList(vec![
                create_view_descriptor(0, 1),
                create_view_descriptor(1, 2),
            ]),
            // This message turns DLs into DisplayListAndCamera, to flag a camera update.
            // The camera update detail should be kept for later, but the DL will be invalidated
            // later.
            LooperMessage::DisplayListAndCamera(vec![create_view_descriptor(0, 3)]),
            // Important messages are always delivered.
            LooperMessage::RegisterExternalRenderer(
                vec![display_id0],
                context_id.clone(),
                tx.clone(),
            ),
            // This message will be invalidated by the next message.
            LooperMessage::DisplayList(vec![create_view_descriptor(1, 4)]),
            // This message invalidates the previous one
            LooperMessage::DisplayList(vec![create_view_descriptor(1, 5)]),
            // This message invalidates existing DisplayList or DisplayListAndCamera messages.
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                vec![create_view_descriptor(0, 6), create_view_descriptor(2, 7)],
                ImageKeyMap::new(),
            ),
            // This message arrives after a new DocumentAndDisplayList, this will override the
            // display list in the previous message. Then this message will be dropped.
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 8)]),
            // But this message adds a dl for a new display so it will be kept.
            LooperMessage::DisplayList(vec![create_view_descriptor(2, 9)]),
        ];

        let output = filter_messages(input);
        // Expected: RegisterExternalRenderer, DocumentAndDisplayList, DisplayListAndCamera
        assert_eq!(output.len(), 2);

        assert!(matches!(&output[0], LooperMessage::RegisterExternalRenderer(d, id, _)
            if d == &vec![display_id0] &&
            id == &context_id));
        assert!(matches!(&output[1], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            // Now has 2 displays worth of display lists, but their contents were accumulated from
            // messages after this DocumentAndDisplayList
            v.len() == 2,
        ));

        // Verify the descriptors in the Document message
        if let LooperMessage::DocumentAndDisplayList(_, descriptors, _) = &output[1] {
            assert!(view_descriptor_contains_entry_for_display(descriptors, 0, 8));
            assert!(view_descriptor_contains_entry_for_display(descriptors, 2, 9));
        } else {
            panic!("2nd item in the output is expected to be DocumentAndDisplayList")
        }
    }

    #[test]
    fn test_no_additional_dl_after_doc_update() {
        let doc = create_mock_doc();
        let input = vec![
            LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                vec![create_view_descriptor(0, 10)],
                ImageKeyMap::new(),
            ), // vd_doc moved
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        // Should only contain the DocumentAndDisplayList message
        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, _)
            if Arc::ptr_eq(d, &doc) &&
            v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 10),
        ));
    }

    #[test]
    fn test_dl_added_if_no_doc() {
        let input = vec![LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)])];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::DisplayList(v)
            if v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 1),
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
            LooperMessage::DocumentAndDisplayList(doc.clone(), vec![vd_doc], image_keys.clone()),
            LooperMessage::DisplayList(vec![vd_after_doc]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);

        assert!(matches!(&output[0], LooperMessage::DocumentAndDisplayList(d, v, ik)
            if Arc::ptr_eq(d, &doc) &&
            v.len() == 1 &&
            view_descriptor_contains_entry_for_display(v, 0, 11) &&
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
            let message = LooperMessage::DisplayList(view_descriptors);

            let (extracted_views, doc) = message.extract_view_descriptor();

            assert_eq!(extracted_views.len(), 1);
            assert_eq!(extracted_views[0].display_id.get_raw_id(), 1);
            assert!(list_contains_entry(&extracted_views[0].display_list, 101));
            assert!(doc.is_none());
        }

        #[test]
        fn test_extract_from_document_and_display_list() {
            let view_descriptors = vec![create_view_descriptor(2, 102)];
            let test_doc = create_mock_doc();
            let message = LooperMessage::DocumentAndDisplayList(
                test_doc.clone(),
                view_descriptors,
                ImageKeyMap::new(),
            );

            let (extracted_views, doc) = message.extract_view_descriptor();

            assert_eq!(extracted_views.len(), 1);
            assert_eq!(extracted_views[0].display_id.get_raw_id(), 2);
            assert!(list_contains_entry(&extracted_views[0].display_list, 102));
            assert!(doc.is_some());
            assert!(Arc::ptr_eq(&doc.unwrap(), &test_doc));
        }

        #[test]
        fn test_extract_from_display_list_and_camera() {
            let view_descriptors = vec![create_view_descriptor(3, 103)];
            let message = LooperMessage::DisplayListAndCamera(view_descriptors);

            let (extracted_views, doc) = message.extract_view_descriptor();

            assert_eq!(extracted_views.len(), 1);
            assert_eq!(extracted_views[0].display_id.get_raw_id(), 3);
            assert!(list_contains_entry(&extracted_views[0].display_list, 103));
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

            assert_eq!(extracted_views.len(), 2);
            assert!(extracted_views.iter().any(|v| v.display_id.get_raw_id() == 4));
            assert!(extracted_views.iter().any(|v| v.display_id.get_raw_id() == 5));
            assert!(extracted_views.iter().all(|v| v.display_list.is_empty()));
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
                assert!(views.is_empty());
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
                    data1.clone(),
                )),
                LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(
                    token2,
                    data3.clone(),
                )),
                LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(
                    token1,
                    data2.clone(),
                )),
            ];

            let output = filter_messages(input);
            assert_eq!(output.len(), 2);

            if let LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(t, d)) =
                &output[0]
            {
                assert_eq!(*t, token2);
                assert_eq!(d.data, data3.data);
            } else {
                panic!("Unexpected message at 0");
            }

            if let LooperMessage::ResourceManagerMessage(ResourceManagerMessage::Update(t, d)) =
                &output[1]
            {
                assert_eq!(*t, token1);
                assert_eq!(d.data, data2.data);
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
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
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
            LooperMessage::DisplayList(vec![create_view_descriptor(0, 1)]),
        ];
        let output = filter_messages(input);
        assert_eq!(output.len(), 1);
        assert!(matches!(&output[0], LooperMessage::DisplayList(_)));
    }
}
