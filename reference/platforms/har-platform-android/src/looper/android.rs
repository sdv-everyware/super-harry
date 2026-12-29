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

use display_list::DisplayListAppearance;
use external_image::ExternalImage;
use har_gl_context::DefaultHarGlContextFactory;
use har_gl_context::HarGlContextId;
use har_gl_context::HarGlContextManager;
use har_monitoring::fps_monitor::FpsMonitor;
use har_platform_api::error::Error;
use har_platform_api::graphics::GlContextFactory;
use har_platform_api::graphics::HarDirectRenderingContextId;
use har_platform_api::looper::observer::SimpleRenderObserver;
use har_platform_api::looper::scene_area::{scene_area_for_touch, SceneArea};
use har_platform_api::looper::ExternalScene;
use har_platform_api::looper::HarGlDisplay;
use har_platform_api::looper::{
    filter_messages, DisplayId, ExternalRenderer, ExternalRendererMessage, Looper, LooperMessage,
    LooperOptions, RedrawPacer, RedrawTarget, RenderToken, RendererHelper, TickOutput, UiEventListener,
    UserInputDispatcher, ViewDescriptor, ViewDescriptors,
};
use har_platform_api::power::{PowerAdvisor, PowerHints};
use har_platform_api::user_input::interactions::InteractionHelper;
use har_platform_api::user_input::RawInputEventType;
use har_platform_api::user_input::RawUserInputEvent;
use har_platform_api::user_input::UserInputEvent;
use har_platform_api::utils::channel_ext::IterAvailable;
use har_types::color_format::ColorFormat;

use har_platform_api::graphics::DisplayRotation;
use har_platform_api::graphics::GLContext;
use har_platform_api::graphics::GLContextError;
use har_platform_api::graphics::Renderer;
use impeller_renderer::ImpellerRenderer;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

const EGL_PROP_POLLING_INTERVAL_MS: u64 = 50;
const EGL_PROP_POLLING_TIMEOUT_MS: u64 = 10_000;

fn wait_for_egl_hardware_properties() {
    let start_wait = Instant::now();
    while rustutils::android::system_properties::read("ro.hardware.egl").ok().flatten().is_none()
        && rustutils::android::system_properties::read("persist.graphics.egl")
            .ok()
            .flatten()
            .is_none()
    {
        if start_wait.elapsed() > Duration::from_millis(EGL_PROP_POLLING_TIMEOUT_MS) {
            log::warn!("Timed out waiting for ro.hardware.egl property");
            break;
        }
        std::thread::sleep(Duration::from_millis(EGL_PROP_POLLING_INTERVAL_MS));
    }
}

/// Returns the way this build tells the device of the work of the looper.
fn power_hints() -> Box<dyn PowerHints> {
    #[cfg(feature = "power-hal")]
    return Box::new(crate::power_hal::PowerHal::default());
    #[cfg(not(feature = "power-hal"))]
    return Box::new(har_platform_api::power::NoPowerHints);
}

/// A looper implementation for Android.
pub struct LooperImpl<FactoryType: RendererHelper> {
    display_contexts: HashMap<DisplayId, DisplayContext>,
    renderer_factory: FactoryType,
    gl_context_factory: Arc<DefaultHarGlContextFactory>,
    gl_context_manager: Rc<RefCell<HarGlContextManager>>,
    event_handler: Option<Box<dyn UiEventListener>>,
    /// A render observer that can be used to inject logic before and after rendering.
    pub observer: Option<SimpleRenderObserver>,
    external_context_to_display_ids: HashMap<String, Vec<DisplayId>>,
    fps_monitor: FpsMonitor,
    last_view_descriptors: Option<ViewDescriptors>,
    render_complete_callback: Box<dyn Fn(RenderToken) + 'static>,
    /// The touch sequences that belong to an external scene, by display and pointer.
    scene_touches: HashMap<(DisplayId, u64), SceneTouch>,
    /// Tells the device of user input and of the time the frames take, so that the frames
    /// are not computed at the low frequency of a governor that saw no load.
    power: PowerAdvisor,
    /// Leaves a redraw to the next frame of an animation that runs.
    redraw_pacer: RedrawPacer,
}

/// A touch sequence that an external scene owns from its start to its end.
struct SceneTouch {
    /// The external renderer that draws the scene.
    context_id: String,
    tag: String,
    /// The top left corner of the scene's node on the display when the sequence started: the
    /// renderer gets the points relative to it.
    origin: (f64, f64),
}

struct DisplayContext {
    display_id: DisplayId,
    context_id: HarGlContextId,
    renderer: Box<ImpellerRenderer>,
    external_renderers: HashMap<String, ExternalRenderer>,
    external_scenes: Vec<ExternalScene>,
    interaction_helper: InteractionHelper,
    /// The external images of the last display list, in paint order.
    scene_areas: Vec<SceneArea>,
    /// The place of each interactive node in the last display list (its last entry), by name:
    /// a node keeps a touch from a scene only when it is drawn over the scene.
    interactive_paint_order: HashMap<String, usize>,
}

impl DisplayContext {
    fn update_ext_scene_visibility(&mut self, view: &ViewDescriptor) {
        self.scene_areas = (view.display_list.iter().enumerate())
            .filter_map(|(paint_order, e)| match &e.appearance {
                DisplayListAppearance::ExternalImage { tag, rect, .. } => Some(SceneArea {
                    tag: tag.to_string(),
                    x: e.absolute_bounds.x,
                    y: e.absolute_bounds.y,
                    width: rect.width,
                    height: rect.height,
                    paint_order,
                }),
                _ => None,
            })
            .collect();
        self.interactive_paint_order = (view.display_list.iter().enumerate())
            .filter(|(_, e)| e.interactive)
            .filter_map(|(paint_order, e)| Some((e.name.as_ref()?.to_string(), paint_order)))
            .collect();
        // Reduce the display list to a list of external image tags.
        let external_images: HashMap<String, _> = (view.display_list.iter())
            .filter_map(|e| match &e.appearance {
                DisplayListAppearance::ExternalImage { tag, rect, .. } => {
                    Some((tag.to_string(), rect))
                }
                _ => None,
            })
            .collect();

        // For each registered external renderer update their scene visibility based on
        // whether their tag appears in the display list.
        for scene in &mut self.external_scenes {
            let Some(renderer) = self.external_renderers.get(&scene.context_id) else {
                log::warn!(
                    "Failed to find external renderer {} for external scene {}",
                    scene.context_id,
                    scene.tag
                );
                continue;
            };
            if let Some(rect) = external_images.get(&scene.tag) {
                let width = rect.width.round() as u32;
                let height = rect.height.round() as u32;
                if !scene.scene_visible || scene.width != width || scene.height != height {
                    scene.scene_visible = true;
                    scene.width = width;
                    scene.height = height;
                    renderer
                        .message_port
                        .send(ExternalRendererMessage::SceneVisible(
                            scene.tag.clone(),
                            self.display_id,
                            true,
                            width,
                            height,
                        ))
                        .expect("Failed to send message to external renderer");
                }
            } else if scene.scene_visible {
                scene.scene_visible = false;
                renderer
                    .message_port
                    .send(ExternalRendererMessage::SceneVisible(
                        scene.tag.clone(),
                        self.display_id,
                        false,
                        0,
                        0,
                    ))
                    .expect("Failed to send message to external renderer");
            }
        }
    }
}

/// A looper implementation for Android.
///
#[allow(clippy::arc_with_non_send_sync)]
/// # Safety: See get_egl_display() for implementation safety notes.
unsafe impl<FactoryType: RendererHelper> Looper<FactoryType> for LooperImpl<FactoryType> {
    /// Starts the looper that will never return normally.
    /// * `options`: The main looper args
    /// * `renderer_factory`: To create a renderer the looper can use
    /// * `looper_rx`: The receive channel to control the looper
    fn new<FrameCallbackType: Fn(RenderToken) + 'static>(
        options: LooperOptions,
        renderer_factory: FactoryType,
        on_frame_complete_callback: FrameCallbackType,
    ) -> Result<Self, Error> {
        wait_for_egl_hardware_properties();

        let factory = Arc::new(DefaultHarGlContextFactory::new());
        let manager = HarGlContextManager::new(factory.clone());
        let mut looper = LooperImpl {
            display_contexts: HashMap::new(),
            renderer_factory,
            event_handler: None,
            observer: None,
            gl_context_factory: factory,
            gl_context_manager: Rc::new(RefCell::new(manager)),
            external_context_to_display_ids: HashMap::new(),
            fps_monitor: FpsMonitor::new("render"),
            last_view_descriptors: None,
            render_complete_callback: Box::new(on_frame_complete_callback),
            scene_touches: HashMap::new(),
            power: PowerAdvisor::new(power_hints()),
            redraw_pacer: RedrawPacer::default(),
        };
        looper.add_display(options)?;
        Ok(looper)
    }

    // Run the looper synchronously for a single loop.
    fn tick(&mut self, message: LooperMessage) -> Result<TickOutput, Error> {
        if let LooperMessage::Render(context_id, external_image, force_redraw) = message {
            let Some(display_ids) = self.external_context_to_display_ids.get(&context_id) else {
                log::error!(
                    "Failed to render external image '{}', external context '{}' not registered",
                    external_image.tag(),
                    context_id
                );
                return Ok(TickOutput::default());
            };
            let external_image: Arc<dyn ExternalImage> = external_image.into();
            for id in display_ids {
                let Some(display_context) = self.display_contexts.get_mut(id) else {
                    // Not an error: a renderer registers for the displays it can serve, and
                    // the registration has said which of them the device does not have.
                    log::debug!(
                        "No display {} for the external image '{}'",
                        id,
                        external_image.tag()
                    );
                    continue;
                };
                if let Err(e) =
                    &display_context.renderer.load_external_image(external_image.clone())
                {
                    log::error!(
                        "Failed to render external image '{}': via error: {:?}",
                        external_image.tag(),
                        e
                    );
                }
            }

            if force_redraw {
                self.force_redraw(RedrawTarget::AllDisplays);
            }
        } else if let LooperMessage::RequestRedraw(target) = message {
            self.force_redraw(target);
        } else if let LooperMessage::RegisterExternalRenderer(displays, context_id, sender) =
            message
        {
            for display_id in &displays {
                let Some(display_context) = self.display_contexts.get_mut(display_id) else {
                    log::error!(
                        "Failed to register external renderer '{}' on display {:?}, \
                        display context not found",
                        context_id,
                        display_id
                    );
                    continue;
                };
                log::info!(
                    "Registering external renderer '{}' on display {:?}",
                    context_id,
                    display_id
                );
                let renderer = ExternalRenderer {
                    displays: displays.clone(),
                    context_id: context_id.clone(),
                    message_port: sender.clone(),
                };
                display_context.external_renderers.insert(context_id.clone(), renderer);
            }
            // All of them: a display can be added later (AddDisplay).
            self.external_context_to_display_ids.insert(context_id, displays.clone());
        } else if let LooperMessage::RegisterExternalScene(context_id, tag) = message {
            let Some(display_ids) = self.external_context_to_display_ids.get(&context_id) else {
                log::error!(
                    "Failed to register external scene '{}', external context '{}' not registered",
                    tag,
                    context_id
                );
                return Ok(TickOutput::default());
            };
            for id in display_ids {
                let Some(display_context) = self.display_contexts.get_mut(id) else {
                    log::error!(
                        "Failed to register external scene '{}' on display {:?}, \
                        display context not found",
                        context_id,
                        id
                    );
                    continue;
                };
                log::info!("Registering external scene '{}' on display '{:?}", tag, id);
                let scene = ExternalScene {
                    context_id: context_id.clone(),
                    scene_visible: false,
                    tag: tag.clone(),
                    width: 0,
                    height: 0,
                };
                display_context.external_scenes.push(scene);
            }
        } else if let LooperMessage::Clear(display_ids) = message {
            for id in display_ids {
                if let Some(display_context) = self.display_contexts.get_mut(&id) {
                    // SAFETY:
                    // 1. The looper runs entirely on a single thread, ensuring no other
                    //    thread is using this OpenGL context concurrently when calling
                    //    `make_current`.
                    // 2. We verify `make_current` succeeds (via `Ok(_)`) before calling
                    //    `clear`, ensuring the context is current on the calling thread
                    //    when clearing.
                    unsafe {
                        match display_context.renderer.make_current() {
                            Ok(_) => {
                                if let Err(e) = display_context.renderer.clear() {
                                    log::error!("Failed to clear renderer: {:?}", e);
                                }
                            }
                            Err(e) => {
                                log::error!("Failed to make display context current: {:?}", e);
                            }
                        }
                    }
                }
            }
            if let Some(last) = self.last_view_descriptors.take() {
                let token = last.into_render_token();
                (self.render_complete_callback)(token);
            }
        } else if let LooperMessage::ResourceManagerMessage(rm_msg) = message {
            log::trace!("Received ResourceManagerMessage {:?}", rm_msg);
            for window_context in self.display_contexts.values_mut() {
                window_context.renderer.handle_resource_manager_message(rm_msg.clone());
            }
        } else {
            let mut token = self.fps_monitor.frame_start();
            let new_image_available = matches!(message, LooperMessage::DisplayListAndCamera { .. });
            let (view_descriptors, new_doc, image_keys) = match message {
                LooperMessage::DocumentAndDisplayList(doc, dl, image_keys) => {
                    (Some(dl), Some(doc), Some(image_keys))
                }
                LooperMessage::DisplayListAndCamera(dl) => (Some(dl), None, None),
                LooperMessage::DisplayList(dl) => (Some(dl), None, None),
                _ => {
                    let (dl, doc) = message.extract_view_descriptor();
                    (dl, doc, None)
                }
            };

            if let Some(mut views) = view_descriptors {
                let render_result = (|| -> Result<(), Error> {
                    for view_descriptor in views.views() {
                        let current_display_id = view_descriptor.display_id;
                        let display_context = self.display_contexts.get_mut(&current_display_id);
                        if let Some(display_context) = display_context {
                            // Set a GL context associate with current target display as current.
                            // # Safety: No other thread has access to any renderer context.
                            unsafe {
                                display_context.renderer.make_current().unwrap_or_else(|e| {
                                    panic!(
                                        "Failed to set a current context for a display {}: {:?}",
                                        current_display_id.get_raw_id(),
                                        e
                                    )
                                });
                            }

                            if let Some(new_doc) = &new_doc {
                                self.renderer_factory
                                    .clear_fonts(&mut *display_context.renderer)?;
                                let keys = image_keys
                                    .as_ref()
                                    .and_then(|ik| ik.get(&current_display_id).cloned());
                                display_context
                                    .renderer
                                    .load_images(new_doc, keys)
                                    .expect("Error loading images from looper message");
                                if let Err(e) = self
                                    .renderer_factory
                                    .load_deferred_fonts(&mut *display_context.renderer)
                                {
                                    log::error!("Failed to load deferred fonts: {:?}", e);
                                    todo!("Failed to load deferred fonts: {:?}", e);
                                }
                            }
                            if new_image_available {
                                // # Safety: The renderer's context was made current above,
                                // so it's safe to load new images.
                                unsafe {
                                    display_context
                                        .renderer
                                        .load_additional_images(&view_descriptor.display_list)?;
                                }
                            }

                            // Update visibility of external renderers based on the contents of the
                            // display list.
                            display_context.update_ext_scene_visibility(view_descriptor);

                            // Let external renderers know that a new frame is starting to render.
                            for renderer in display_context.external_renderers.values() {
                                let _ = renderer
                                    .message_port
                                    .send(ExternalRendererMessage::RenderStart);
                            }

                            token.render_started();
                            // # Safety: The renderer's context was made current
                            // above, so it's safe to render.
                            unsafe {
                                // Render the display list
                                display_context.renderer.render(&view_descriptor.display_list);
                            }
                            token.render_finished();
                            display_context.interaction_helper =
                                InteractionHelper::from_display_list(&view_descriptor.display_list);

                            // Let external renderers know that a new frame is now visible.
                            for renderer in display_context.external_renderers.values() {
                                let _ = renderer
                                    .message_port
                                    .send(ExternalRendererMessage::SwapComplete);
                            }
                        }
                    }

                    for i in 0..views.views().len() {
                        if let Some(token) = views.take_latency_token(i) {
                            token.resolve();
                        }
                    }
                    Ok(())
                })();

                self.redraw_pacer.frame_drawn(views.next_frame_follows(), Instant::now());
                let previous = self.last_view_descriptors.replace(views);
                if let Some(prev) = previous {
                    let token = prev.into_render_token();
                    (self.render_complete_callback)(token);
                }
                if let Some(spare) =
                    self.last_view_descriptors.as_mut().and_then(|vd| vd.return_spare_tokens())
                {
                    (self.render_complete_callback)(spare);
                }

                render_result?;
            }
            // The work on the frame, not the time it waited for the display: that wait is
            // as long at any CPU speed and would hide whether the work has time to spare.
            let rendered = token.render_duration();
            self.fps_monitor.complete_frame(token);
            self.power.on_frame(rendered);
        }
        Ok(TickOutput::default())
    }

    fn start(mut self, looper_rx: Receiver<LooperMessage>) -> Result<(), Error> {
        // Take all available messages (or block for the next message).
        for looper_messages in IterAvailable::from(looper_rx) {
            let size = looper_messages.len();
            let filtered_messages = filter_messages(looper_messages);
            // Filtering can also add a message: a Render that forces a redraw comes out with a
            // RequestRedraw. A plain difference overflowed on a zone client's first frame and
            // took the looper down.
            let reduced = size.saturating_sub(filtered_messages.len());
            if reduced > 0 {
                log::trace!(
                    "Reduced message count by {} messages. New size {}",
                    reduced,
                    filtered_messages.len()
                );
            }
            for looper_message in filtered_messages {
                if let LooperMessage::Exit = looper_message {
                    log::trace!("Exit request received. Stopping the looper.");
                    if let Some(last) = self.last_view_descriptors.take() {
                        let token = last.into_render_token();
                        (self.render_complete_callback)(token);
                    }
                    return Ok(());
                }
                if let LooperMessage::AddDisplay(options, response_sender) = looper_message {
                    log::info!("AddDisplay request received. Initializing new display.");
                    let result = self.add_display(*options);
                    if let Err(ref e) = result {
                        log::error!("Failed to add display: {:?}", e);
                    }
                    let _ = response_sender.send(result);
                    continue;
                }
                if let LooperMessage::UpdateDisplaySize(display_id, dpi, size) = looper_message {
                    let _ =
                        self.update_size(display_id, dpi, size.width as u32, size.height as u32);
                    continue;
                }
                if let LooperMessage::DispatchUserInputEvent(event) = looper_message {
                    log::debug!("Handling event: {event:?}");
                    self.power.on_input(Instant::now());
                    if let UserInputEvent::RawUserInputEvent(raw) = &event {
                        if self.route_to_scene(raw) {
                            continue;
                        }
                    }
                    if let Some(event_listener) = &mut self.event_handler {
                        if let UserInputEvent::RawUserInputEvent(user_input) = event {
                            // Resolve and send the node id if any.
                            if let Some(context) = self.display_contexts.get(&user_input.display_id)
                            {
                                let node_ids = context
                                    .interaction_helper
                                    .find_nodes_for_event(user_input.x as _, user_input.y as _);
                                UserInputDispatcher::dispatch_raw_user_input(
                                    node_ids,
                                    user_input,
                                    event_listener,
                                );
                            } else {
                                log::warn!("Context is none for {:?}", &user_input.display_id);
                                // Event was not handled, because display was not found.
                                // Deliver this without processing.
                                event_listener
                                    .handle_event(UserInputEvent::RawUserInputEvent(user_input));
                            }
                        } else {
                            log::debug!("Delivering event without processing {event:?}");
                            event_listener.handle_event(event);
                        }
                    } else {
                        log::warn!("Not dispatching input event {event:?}, no listener was set.");
                    }
                    // No need to update the display for an input event.
                    continue;
                }
                self.tick(looper_message)?;
            }
        }

        Ok(())
    }

    fn update_size(
        &mut self,
        display_id: DisplayId,
        dpi: f32,
        width: u32,
        height: u32,
    ) -> Result<(), Error> {
        if let Some(display_context) = self.display_contexts.get_mut(&display_id) {
            // # Safety: This context is private and only used by the looper thread,
            // so it's safe to make its GL context current. We need to make it current
            // in order to update the size of the rendering surface.
            unsafe {
                if let Err(err) = display_context.renderer.make_current() {
                    log::warn!("Failed to call make_current in `update_size`: {:?}", err);
                }
                display_context.renderer.set_size(width, height, dpi);
            }
        }
        Ok(())
    }

    fn add_display(&mut self, options: LooperOptions) -> Result<(), Error> {
        let display_id =
            options.display_id.ok_or_else(|| Error::Msg("Display id is not specified".into()))?;
        // Before anything is created for it.
        if self.display_contexts.contains_key(&display_id) {
            return Err(Error::Msg(format!("Display #{} already exists.", display_id)));
        }

        // Client build (feature "client"): this process draws for a HAR master, which shows
        // the frames in a node of its document. It opens no display of its own, so nothing
        // below this block runs for it. Without this block the build fails: nothing else
        // uses `zone_context_id`.
        if cfg!(feature = "client") {
            let context_id = HarGlContextId::WaylandSurface(
                super::zone_client::zone_context_id(display_id, &options),
            );
            log::info!("Creating HAR Wayland surface context with id: {:?}", context_id);
            return self.add_display_with_context(display_id, context_id, options);
        }

        // Without a path: the card that drives displays, card0 on most devices.
        let display_path = options
            .display_params
            .get("path")
            .cloned()
            .unwrap_or_else(har_gl_context::default_display_device);

        let mut connector_interface = options
            .display_params
            .get("connector_interface")
            .or_else(|| options.display_params.get("display_interface"))
            .or_else(|| options.display_params.get("interface"))
            .cloned();

        let mut display_interface_id = options
            .display_params
            .get("interface_id")
            .or_else(|| options.display_params.get("display_interface_id"))
            .map(|v| str::parse::<u32>(v).map_err(|e| Error::Msg(e.to_string())))
            .transpose()?;

        if connector_interface.is_none() && display_interface_id.is_none() {
            if let Some(name) = options
                .display_params
                .get("connector_name")
                .or_else(|| options.display_params.get("connector"))
            {
                if let Some((iface, id_str)) = name.rsplit_once('-') {
                    connector_interface = Some(iface.to_string());
                    if let Ok(id) = id_str.parse::<u32>() {
                        display_interface_id = Some(id);
                    }
                } else {
                    connector_interface = Some(name.clone());
                }
            }
        }

        let edid_hash = options
            .display_params
            .get("edid_hash")
            .map(|v| str::parse::<u64>(v).map_err(|e| Error::Msg(e.to_string())))
            .transpose()?;

        let z_order = options
            .display_params
            .get("z_order")
            .map(|v| str::parse::<u32>(v).map_err(|e| Error::Msg(e.to_string())))
            .transpose()?;

        let use_preferred_mode = options.display_params.get("use_preferred_mode");
        let use_preferred_mode = if let Some(value) = use_preferred_mode {
            str::parse::<bool>(value).map_err(|e| Error::Msg(e.to_string()))?
        } else {
            true
        };

        let use_exact_size = options.display_params.get("use_exact_size");
        let use_exact_size = if let Some(value) = use_exact_size {
            str::parse::<bool>(value).map_err(|e| Error::Msg(e.to_string()))?
        } else {
            true
        };

        let color_format = if let Some(format_string) = options.display_params.get("color_format") {
            match ColorFormat::from_str(format_string.as_str()) {
                Ok(format) => Some(format),
                Err(e) => {
                    log::warn!("Color format configuration is invalid: {:?}", e);
                    None
                }
            }
        } else {
            None
        };

        let msaa_samples = options.display_params.get("msaa_samples");
        let msaa_samples = if let Some(value) = msaa_samples {
            str::parse::<u32>(value).map_err(|e| Error::Msg(e.to_string()))?
        } else {
            1
        };

        let use_msaa_resolve_buffer = options.display_params.get("use_msaa_resolve_buffer");
        let use_msaa_resolve_buffer = if let Some(value) = use_msaa_resolve_buffer {
            str::parse::<bool>(value).map_err(|e| Error::Msg(e.to_string()))?
        } else {
            false
        };

        let context_id = HarGlContextId::DirectRendering(HarDirectRenderingContextId {
            path: display_path,
            connector_interface,
            interface_id: display_interface_id,
            edid_hash,
            z_order,
            width: Some(options.width),
            height: Some(options.height),
            samples: Some(msaa_samples),
            use_msaa_resolve_buffer,
            use_preferred_mode,
            use_exact_size,
            color_format,
        });
        log::info!("Creating HAR Direct Rendering context with id: {:?}", context_id);
        self.add_display_with_context(display_id, context_id, options)
    }

    fn set_ui_event_listener<EventHandlerType: 'static + UiEventListener>(
        &mut self,
        event_handler: EventHandlerType,
    ) -> Result<(), Error> {
        self.event_handler = Some(Box::new(event_handler));
        Ok(())
    }

    fn set_observer(&mut self, observer: SimpleRenderObserver) {
        self.observer = Some(observer);
    }

    // # Safety: The EGL Display associated with the display's context must be
    // valid, or context creation would have failed.
    fn get_egl_display(&self, display_id: &DisplayId) -> Option<HarGlDisplay> {
        if let Some(display_context) = self.display_contexts.get(display_id) {
            if let Ok(context) =
                self.gl_context_manager.borrow_mut().get_context(&display_context.context_id)
            {
                return context.get_egl_display();
            }
        }
        None
    }

    fn get_context_factory(&self) -> Option<Arc<dyn GlContextFactory>> {
        Some(self.gl_context_factory.clone())
    }
}

impl<FactoryType: RendererHelper> LooperImpl<FactoryType> {
    /// The second half of `add_display`: the renderer and the display context, for a context
    /// of any kind (a display of its own, or a zone of a master in a client build).
    fn add_display_with_context(
        &mut self,
        display_id: DisplayId,
        context_id: HarGlContextId,
        options: LooperOptions,
    ) -> Result<(), Error> {
        let impeller_gl_context = ImpellerGLContext {
            context_manager: self.gl_context_manager.clone(),
            context_id: context_id.clone(),
        };

        // # Safety: There may be multiple renderers (one per display, each with its own context),
        // but all only run on the looper thread. No other thread has access to any renderer
        // context.
        unsafe {
            log::info!("Attempting to make renderer context current ...");
            impeller_gl_context.make_current().map_err(|e| {
                Error::Msg(format!("Failed to make Impeller GL context current: {:?}", e))
            })?;
        }
        let renderer = match self.create_renderer(impeller_gl_context, &options) {
            Ok(renderer) => renderer,
            Err(e) => {
                // The display is not added: its context goes too, after its renderer.
                self.gl_context_manager.borrow_mut().remove_context(&context_id);
                return Err(e);
            }
        };
        let display_context = DisplayContext {
            display_id,
            context_id,
            renderer,
            external_renderers: HashMap::new(),
            external_scenes: vec![],
            interaction_helper: InteractionHelper::new(vec![]),
            scene_areas: Vec::new(),
            interactive_paint_order: HashMap::new(),
        };
        self.display_contexts.insert(display_id, display_context);
        Ok(())
    }

    /// Sends `event` to the external scene that owns its sequence, instead of to the app.
    /// A touch that starts on a visible scene's node, and on no interactive node drawn over
    /// the scene (`scene_area_for_touch`), starts a sequence of the scene; the scene keeps it
    /// until it ends, wherever the finger goes. Returns whether the event went to a scene.
    /// The scene gets the points relative to its node's layout position, the coordinates the
    /// hit test uses: a transform drawn on the node is not taken into account.
    fn route_to_scene(&mut self, event: &RawUserInputEvent) -> bool {
        let key = (event.display_id, event.pointer_id.unwrap_or(0));
        let Some(context) = self.display_contexts.get(&event.display_id) else {
            return false;
        };
        if matches!(event.event_type, RawInputEventType::TouchStart | RawInputEventType::MouseDown)
        {
            // A start that went to the app ends what an earlier sequence left behind.
            self.scene_touches.remove(&key);
            let nodes_at_point =
                context.interaction_helper.find_nodes_for_event(event.x as _, event.y as _);
            let Some(area) = scene_area_for_touch(
                &context.scene_areas,
                &context.interactive_paint_order,
                &nodes_at_point,
                event.x as f32,
                event.y as f32,
            ) else {
                return false;
            };
            let Some(scene) =
                context.external_scenes.iter().find(|s| s.tag == area.tag && s.scene_visible)
            else {
                return false;
            };
            self.scene_touches.insert(
                key,
                SceneTouch {
                    context_id: scene.context_id.clone(),
                    tag: area.tag.clone(),
                    origin: (area.x as f64, area.y as f64),
                },
            );
        }
        let Some(touch) = self.scene_touches.get(&key) else {
            return false;
        };
        if let Some(renderer) = context.external_renderers.get(&touch.context_id) {
            // A renderer that went away gets nothing; the sequence still ends here.
            let _ = renderer.message_port.send(ExternalRendererMessage::Touch {
                tag: touch.tag.clone(),
                event_type: event.event_type.clone(),
                pointer_id: key.1,
                x: event.x - touch.origin.0,
                y: event.y - touch.origin.1,
            });
        }
        if matches!(event.event_type, RawInputEventType::TouchEnd | RawInputEventType::MouseUp) {
            self.scene_touches.remove(&key);
        }
        true
    }

    /// Creates, initializes, sizes and turns the renderer of a display whose context is
    /// current.
    fn create_renderer(
        &self,
        impeller_gl_context: ImpellerGLContext,
        options: &LooperOptions,
    ) -> Result<Box<ImpellerRenderer>, Error> {
        let rotation = match options.display_params.get("display_rotation").map(String::as_str) {
            None => None,
            Some("CW0") => Some(DisplayRotation::CW0),
            Some("CW90") => Some(DisplayRotation::CW90),
            Some("CW180") => Some(DisplayRotation::CW180),
            Some("CW270") => Some(DisplayRotation::CW270),
            Some(rotation) => {
                return Err(Error::Msg(format!("Invalid DisplayRotation: {}", rotation)))
            }
        };
        // The renderer draws into what the context has: a display mode or a size that a
        // compositor chose may differ from the size asked for.
        let (width, height) = match impeller_gl_context.size() {
            Some(size) if size != (options.width, options.height) => {
                log::info!(
                    "The display is {}x{}, not {}x{} as asked: sizing the renderer to it",
                    size.0,
                    size.1,
                    options.width,
                    options.height
                );
                size
            }
            _ => (options.width, options.height),
        };
        let mut renderer = Box::new(
            ImpellerRenderer::new(impeller_gl_context)
                .map_err(|e| Error::Msg(format!("{:?}", e)))?,
        );

        log::info!("Initializing Renderer...");
        self.renderer_factory.initialize_renderer(&mut *renderer)?;

        // # Safety: The looper thread owns every context. set_size wraps the framebuffer that
        // is bound, so the display's context is made current again first.
        unsafe {
            log::info!("Setting surface size to {}x{} at {} dpi...", width, height, options.dpi);
            renderer.make_current()?;
            renderer.set_size(width, height, options.dpi);
        }
        if let Some(rotation) = rotation {
            renderer.set_display_rotation(rotation);
        }
        Ok(renderer)
    }

    fn force_redraw(&mut self, target: RedrawTarget) {
        #[cfg(feature = "tracing-android")]
        let _span = tracing::info_span!("looper: force_redraw", ?target).entered();
        // While an animation runs, its next frame shows what the redraw is for.
        if !self.redraw_pacer.redraw_now(Instant::now()) {
            return;
        }
        if let Some(view_descriptors) = &self.last_view_descriptors {
            let mut token = self.fps_monitor.frame_start();
            for view_descriptor in view_descriptors.views().iter() {
                let display_id = &view_descriptor.display_id;
                let display_list = &view_descriptor.display_list;
                let should_redraw = match &target {
                    RedrawTarget::AllDisplays => true,
                    RedrawTarget::SpecificDisplays(ids) => ids.contains(display_id),
                };

                if !should_redraw {
                    continue;
                }

                if let Some(display_context) = self.display_contexts.get_mut(display_id) {
                    // Set a GL context associate with current target display as current.
                    // SAFETY: The context is owned and used only by this thread. No
                    // other thread has access to the context.
                    unsafe {
                        display_context.renderer.make_current().unwrap_or_else(|e| {
                            panic!(
                                "Failed to set a current context for a display {}: {:?}",
                                display_id.get_raw_id(),
                                e
                            )
                        });
                    }
                    // A redraw has no new display list, but an image of the last one may have
                    // new pixels: a resource update only marks its texture, and the renderer
                    // uploads marked textures here, not while it renders. Without this a
                    // redraw drew the old pixels again, and an updated image (a camera
                    // frame) showed only with the next display list of the reducer.
                    // SAFETY: The renderer's context was made current above.
                    unsafe {
                        if let Err(e) = display_context.renderer.load_additional_images(display_list)
                        {
                            log::error!(
                                "Failed to load updated images for a redraw of display {}: {:?}",
                                display_id.get_raw_id(),
                                e
                            );
                        }
                    }

                    // Let external renderers know that a new frame is starting to render.
                    for renderer in display_context.external_renderers.values() {
                        let _ = renderer.message_port.send(ExternalRendererMessage::RenderStart);
                    }

                    token.render_started();
                    // SAFETY: The renderer's context was made current above, so it's safe
                    // to render.
                    unsafe {
                        // Render the display list
                        display_context.renderer.render(display_list);
                    }
                    token.render_finished();

                    // Let external renderers know that a new frame is now visible.
                    for renderer in display_context.external_renderers.values() {
                        let _ = renderer.message_port.send(ExternalRendererMessage::SwapComplete);
                    }
                } else {
                    log::warn!("Failed to find display context for display: {:?}", display_id);
                }
            }
            self.fps_monitor.complete_frame(token);
        }
        #[cfg(feature = "tracing-android")]
        drop(_span);
    }
}

struct ImpellerGLContext {
    context_manager: Rc<RefCell<HarGlContextManager>>,
    context_id: har_gl_context::HarGlContextId,
}

// Impeller needs a GLContext implementation.
// SAFETY: See individual method documentation for implementation safety notes.
unsafe impl GLContext for ImpellerGLContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL
    // library function, or null.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        har_gl_context::get_gl_proc_address(name) as *mut std::ffi::c_void
    }

    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        let mut manager = self.context_manager.borrow_mut();
        let context = manager.get_context(&self.context_id).map_err(|err| {
            GLContextError::Other(format!("Failed to find context for make_current {:?}", err))
        })?;
        // SAFETY: context is guaranteed to be valid
        unsafe { context.make_current() }.map_err(|err| {
            GLContextError::Other(format!("Unable to make GL context current {:?}", err))
        })?;
        Ok(())
    }

    unsafe fn swap_buffers(&mut self) -> bool {
        #[cfg(feature = "tracing-android")]
        let _span = tracing::info_span!("looper: swap_buffers").entered();
        let mut manager = self.context_manager.borrow_mut();
        let context = match manager.get_context(&self.context_id) {
            Err(_) => {
                return false;
            }
            Ok(c) => c,
        };
        // SAFETY:
        // This is using a valid context with valid buffers
        unsafe { context.swap_buffers() }
    }

    // SAFETY: The context will be a HarDirectRenderingContext, or in a client build a
    // HarWaylandSurfaceContext (the looper draws into a zone of a master over Wayland). Both
    // guarantee the validity of the Display pointer as long as the context itself is valid.
    fn get_egl_display(&self) -> Option<HarGlDisplay> {
        match self.context_manager.borrow_mut().get_context(&self.context_id) {
            Ok(context) => context.get_egl_display(),
            Err(_) => None,
        }
    }

    fn size(&self) -> Option<(u32, u32)> {
        self.context_manager.borrow_mut().get_context(&self.context_id).ok()?.size()
    }
}
