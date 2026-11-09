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

use display_list::DisplayList;
use display_list::DisplayListAppearance;
use display_list::DisplayListEntry;
use external_image::ExternalImage;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{
    ContextApi, ContextAttributes, ContextAttributesBuilder, PossiblyCurrentContext,
};
use glutin::display::{AsRawDisplay, GetGlDisplay};
use glutin::prelude::*;
use glutin::surface::{Surface, SurfaceAttributes, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use har_monitoring::fps_monitor::FpsMonitor;
use har_platform_api::error::Error;
use har_platform_api::graphics::DisplayRotation;
use har_platform_api::graphics::GLContext;
use har_platform_api::graphics::GLContextError;
use har_platform_api::graphics::GlContextFactory;
use har_platform_api::graphics::Renderer;
use har_platform_api::looper::observer::SimpleRenderObserver;
use har_platform_api::looper::ExternalRendererMessage;
use har_platform_api::looper::ExternalScene;
use har_platform_api::looper::HarGlDisplay;
use har_platform_api::looper::TickOutput;
use har_platform_api::looper::ViewDescriptor;
use har_platform_api::looper::{load_resources_from_doc, RedrawTarget, UiEventListener};
use har_platform_api::looper::{DisplayId, Looper, LooperMessage, LooperOptions, RendererHelper};
use har_platform_api::looper::{ExternalRenderer, UserInputDispatcher};
use har_platform_api::user_input::key_code::KeyCode;
use har_platform_api::user_input::KeyEvent;
use har_platform_api::user_input::UserInputEvent;
use har_platform_api::user_input::{KeyAction, RawUserInputEvent};
use impeller_renderer::ImpellerRenderer;
use log::{debug, error, info, trace, warn};
use raw_window_handle::HasRawWindowHandle;
use std::collections::HashMap;
use std::ffi::CString;
use std::num::NonZeroU32;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use std::time::Instant;
use winit::event::Event;
use winit::event::Event::UserEvent;
use winit::event::TouchPhase;
use winit::event::VirtualKeyCode;
use winit::event::WindowEvent;
use winit::event::{ElementState, MouseButton};
use winit::event_loop::EventLoopBuilder;
use winit::event_loop::EventLoopProxy;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::{Window, WindowBuilder, WindowId};

use har_platform_api::user_input::RawInputEventType;

fn parse_display_rotation(s: &str) -> Result<DisplayRotation, Error> {
    match s {
        "CW0" => Ok(DisplayRotation::CW0),
        "CW90" => Ok(DisplayRotation::CW90),
        "CW180" => Ok(DisplayRotation::CW180),
        "CW270" => Ok(DisplayRotation::CW270),
        _ => Err(Error::Msg(format!("Invalid DisplayRotation: {}", s))),
    }
}

use har_platform_api::user_input::interactions::InteractionHelper;
#[cfg(feature = "memory-profile")]
use memory_stats::memory_stats;

#[cfg(not(target_os = "linux"))]
panic!("This implementation only supports linux.");

#[cfg(feature = "headless")]
panic!("This implementation can't be use for headless builds as it creates windows.");

// Number of times we attempt to create a GL context. Meant to handle Nvidia instability on some development platforms.
const GL_RETRIES: i32 = 3;
// Time to wait before GL retries.
const GL_WAIT_INTERVAL: Duration = Duration::from_millis(300);
// The FPS limit to avoid render too often.
const FPS_LIMIT: u64 = 120;
// The expected duration of a frame when rendering at the FPS limit.
const TARGET_FRAME_DURATION: Duration = Duration::from_millis(1000u64 / FPS_LIMIT);

/// Linux implementation of the main application looper.
pub struct LooperImpl<FactoryType: RendererHelper> {
    event_loop: EventLoop<LooperMessage>,
    windows: HashMap<WindowId, WindowContext>,
    display_to_window_id: HashMap<DisplayId, WindowId>,
    renderer_factory: FactoryType,
    event_handler: Option<Box<dyn UiEventListener>>,
    /// Observer for render events.
    pub observer: Option<SimpleRenderObserver>,
    external_context_to_window_ids: HashMap<String, Vec<WindowId>>,
    fps_monitor: FpsMonitor,
}

struct WindowContext {
    display_id: DisplayId,
    window_context: ThreadsafeLinuxGLContext,
    renderer: Box<dyn Renderer>,

    /// External renderers registered to this window by context id.
    external_renderers: HashMap<String, ExternalRenderer>,

    /// External scenes registered to this window.
    external_scenes: Vec<ExternalScene>,
    interaction_helper: InteractionHelper,
}

impl WindowContext {
    pub(crate) fn make_current(&self) {
        let window_context = &self.window_context;
        window_context.make_current();
    }

    fn update_ext_scene_visibility(&mut self, view: &ViewDescriptor) {
        // Reduce the display list to a list of external image tags.
        let external_images = view
            .display_list
            .iter()
            .filter_map(|e| match &e.appearance {
                DisplayListAppearance::ExternalImage { tag, rect, .. } => Some((tag.clone(), rect)),
                _ => None,
            })
            .collect::<HashMap<String, _>>();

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
            if renderer.displays.contains(&view.display_id) {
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
                            .expect("Failed to update external renderer");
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
                        .expect("Failed to update external renderer");
                }
            }
        }
    }
}

impl WindowContext {
    fn winit_window_id(&self) -> WindowId {
        self.window_context.window_id()
    }
}

/// A Winit based looper implementation for linux
///
/// # Safety: See get_egl_display() for implementation safety notes.
unsafe impl<FactoryType: 'static + RendererHelper> Looper<FactoryType> for LooperImpl<FactoryType> {
    /// Starts the looper that will never return normally.
    /// * `options`: The main looper args
    /// * `renderer_factory`: To create a renderer the looper can use
    /// * `looper_rx`: The receive channel to control the looper
    fn new(
        options: LooperOptions,
        renderer_factory: FactoryType,
    ) -> Result<LooperImpl<FactoryType>, Error> {
        let event_loop = EventLoopBuilder::<LooperMessage>::with_user_event().build();
        let mut looper = LooperImpl {
            event_loop,
            windows: HashMap::new(),
            display_to_window_id: HashMap::new(),
            renderer_factory,
            event_handler: None,
            observer: None,
            external_context_to_window_ids: HashMap::new(),
            fps_monitor: FpsMonitor::new("render"),
        };
        looper.add_display(options)?;

        Ok(looper)
    }

    // Run the looper synchronously for a single loop.
    fn tick(&mut self, _looper_message: LooperMessage) -> Result<TickOutput, Error> {
        Err(Error::from("Synchronous looper not implemented on Linux due to use of Winit. Please use the `harry-headless` feature."))
    }

    fn start(self, looper_rx: Receiver<LooperMessage>) -> Result<(), Error> {
        // We need a proxy to send winit-specific events. The application code does not know about winit.
        let proxy: EventLoopProxy<LooperMessage> = self.event_loop.create_proxy();

        // TODO: Join this thread after the main looper finished.
        let _converter_thread_handle = thread::spawn(move || {
            for dl in looper_rx {
                if let Err(err) = proxy.send_event(dl) {
                    error!("Error converting to UserEvent: {:?}", err);
                    return;
                }
            }
        });
        let mut last_dl_for_window: HashMap<WindowId, DisplayList> = HashMap::new();
        let mut window_redraw_request_count = HashMap::new();
        let mut last_frame_time = Instant::now();

        let mut mouse_x = 0f64;
        let mut mouse_y = 0f64;

        // Destructure self into parts that can be moved independently.
        let LooperImpl {
            mut event_handler,
            mut windows,
            display_to_window_id,
            mut external_context_to_window_ids,
            event_loop,
            mut fps_monitor,
            ..
        } = self;
        let mut event_handler = event_handler.take();

        event_loop.run(move |event, _, control_flow| {
            // Request the looper to wait for a `requestRedraw` message to avoid continuous redraws.
            *control_flow = ControlFlow::Wait;

            match event {
                Event::LoopDestroyed => *control_flow = ControlFlow::Exit,
                Event::WindowEvent { ref event, window_id } => {
                    let display_id = display_to_window_id
                        .iter()
                        .find(|(_, &value)| value == window_id)
                        .map(|(&display_id, _)| display_id);
                    if event == &winit::event::WindowEvent::CloseRequested {
                        *control_flow = ControlFlow::Exit
                    } else if let WindowEvent::KeyboardInput { input, .. } = event {
                        if let Some(keycode) = input
                            .virtual_keycode
                            .and_then(|virtual_keycode| Self::winit_to_har_keycode(virtual_keycode))
                        {
                            if let Some(event_listener) = &mut event_handler {
                                let key_event = KeyEvent {
                                    code: keycode,
                                    action: match input.state {
                                        ElementState::Pressed => KeyAction::Press,
                                        ElementState::Released => KeyAction::Release,
                                    },
                                };
                                event_listener
                                    .as_mut()
                                    .handle_event(UserInputEvent::KeyEvent(key_event));
                            }
                        }
                    } else if let WindowEvent::CursorMoved { position, .. } = event {
                        if let Some(display_id) = display_id {
                            let user_input = RawUserInputEvent {
                                display_id,
                                x: position.x,
                                y: position.y,
                                event_type: RawInputEventType::MouseMove,
                                pointer_id: Some(0),
                            };
                            Self::deliver_raw_input_event(
                                &mut windows,
                                &mut event_handler,
                                &window_id,
                                user_input,
                            );
                        }
                        // save the last known mouse position
                        mouse_x = position.x;
                        mouse_y = position.y;
                    } else if let WindowEvent::MouseInput { state, button, .. } = event {
                        if let Some(display_id) = display_id {
                            let user_input = RawUserInputEvent {
                                display_id,
                                x: mouse_x,
                                y: mouse_y,
                                event_type: if state == &ElementState::Pressed {
                                    RawInputEventType::MouseDown
                                } else {
                                    RawInputEventType::MouseUp
                                },
                                pointer_id: Some(match button {
                                    MouseButton::Left => 0,
                                    MouseButton::Right => 1,
                                    MouseButton::Middle => 2,
                                    MouseButton::Other(other) => *other as _,
                                } as _),
                            };
                            Self::deliver_raw_input_event(
                                &mut windows,
                                &mut event_handler,
                                &window_id,
                                user_input,
                            );
                        } else {
                            warn!("Cannot find display for mouse event {:?}", event);
                        }
                    } else if let WindowEvent::Touch(touch) = event {
                        info!("Touch event {:?}", touch);
                        if let Some(display_id) = display_id {
                            let user_input = RawUserInputEvent {
                                display_id,
                                x: touch.location.x,
                                y: touch.location.y,
                                event_type: match touch.phase {
                                    TouchPhase::Started => RawInputEventType::TouchStart,
                                    TouchPhase::Moved => RawInputEventType::TouchMove,
                                    TouchPhase::Ended => RawInputEventType::TouchEnd,
                                    TouchPhase::Cancelled => RawInputEventType::TouchEnd,
                                },
                                pointer_id: Some(touch.id),
                            };
                            Self::deliver_raw_input_event(
                                &mut windows,
                                &mut event_handler,
                                &window_id,
                                user_input,
                            );
                        } else {
                            warn!("Cannot find the display for window id: {:?}", window_id);
                        }
                    } else if let WindowEvent::Resized(physical_size) = event {
                        if let Some(event_handler) = event_handler.as_ref() {
                            if let Some(display_id) = display_id {
                                event_handler.handle_container_size_change(
                                    display_id,
                                    physical_size.width,
                                    physical_size.height,
                                );
                                let context = windows.get_mut(&window_id);
                                if let Some(context) = context {
                                    context
                                        .window_context
                                        .resize(physical_size.width, physical_size.height);

                                    context.make_current();

                                    // # Safety: We make the context current above, so it's safe to
                                    // resize the renderer.
                                    unsafe {
                                        context.renderer.set_size(
                                            physical_size.width,
                                            physical_size.height,
                                            context.renderer.get_current_dpi(),
                                        );
                                    }
                                }
                            } else {
                                warn!(
                                    "Cannot dispatch window resized event. \
                                    Cannot find display_id for window {window_id:?}."
                                );
                            }
                        }
                    }
                }
                // For continuous rendering, this event is recommended over RedrawRequested.
                Event::MainEventsCleared => {
                    #[cfg(feature = "memory-profile")]
                    if let Some(usage) = memory_stats() {
                        info!("Memory pys: {} virt: {}", usage.physical_mem, usage.virtual_mem);
                    } else {
                        warn!("Couldn't get the current memory usage");
                    }
                    let mut token = fps_monitor.frame_start();
                    for (window_id, window) in &mut windows {
                        if let Some(display_list) = last_dl_for_window.get(window_id) {
                            for renderer in &mut window.external_renderers.values() {
                                renderer
                                    .message_port
                                    .send(ExternalRendererMessage::RenderStart)
                                    .expect("Failed to update external renderer");
                            }
                            token.render_started();
                            Self::render(window, display_list);
                            token.render_finished();
                            for renderer in &mut window.external_renderers.values() {
                                renderer
                                    .message_port
                                    .send(ExternalRendererMessage::SwapComplete)
                                    .expect("Failed to update external renderer");
                            }
                        } else {
                            warn!("Not drawing, display list is missing.");
                        }
                    }
                    fps_monitor.complete_frame(token);
                    // A simple way to artificially limit the FPS.
                    let now = Instant::now();
                    let complete_frame_duration = now.duration_since(last_frame_time);
                    let wait_time = TARGET_FRAME_DURATION.saturating_sub(complete_frame_duration);
                    if !wait_time.is_zero() {
                        trace!("Delaying rendering of the next frame by {:?}.", wait_time);
                        thread::sleep(wait_time);
                    }
                    last_frame_time = now;
                }
                UserEvent(message) => {
                    // TODO(325311139): This section of code should be improved.
                    if let LooperMessage::Exit = message {
                        log::info!("Received Exit request. Leaving looper.");
                        *control_flow = ControlFlow::Exit;
                    } else if let LooperMessage::ResourceManagerMessage(message) = message {
                        log::trace!("Received ResourceManagerMessage {:?}", message);
                        for window_context in windows.values_mut() {
                            window_context
                                .renderer
                                .handle_resource_manager_message(message.clone());
                        }
                    } else if let LooperMessage::Render(context_id, external_image, _force_redraw) =
                        message
                    {
                        let Some(window_ids) = external_context_to_window_ids.get(&context_id)
                        else {
                            log::warn!(
                                "Failed to render external image '{}', \
                                    external renderer {} not registered to any windows",
                                external_image.tag(),
                                context_id
                            );
                            return;
                        };
                        if window_ids.is_empty() {
                            log::warn!(
                                "Failed to render external image '{}', \
                                    external context '{}' not found",
                                external_image.tag(),
                                context_id
                            );
                            return;
                        }

                        // Put the external image in a reference counter and distribute it to
                        // the windows that need it.
                        let external_image: Arc<dyn ExternalImage> = external_image.into();
                        for id in window_ids {
                            log::trace!(
                                "Window {:?}: Loading external image {}",
                                id,
                                external_image.tag()
                            );
                            if let Some(window_context) = windows.get_mut(id) {
                                let renderer = &mut window_context.renderer;
                                if let Err(e) = renderer.load_external_image(external_image.clone())
                                {
                                    error!("Failed to render external image: via error: {:?}", e);
                                }
                                Self::request_redraw(
                                    &mut window_redraw_request_count,
                                    id,
                                    window_context,
                                );
                                log::trace!("External rendering complete, redraw requested");
                            } else {
                                log::trace!("External rendering complete, redraw not requested");
                            }
                        }
                    } else if let LooperMessage::RequestRedraw(target) = message {
                        log::trace!("Received RequestRedraw({:?}) message", target);
                        for (window_id, window_context) in &mut windows {
                            let should_redraw = match &target {
                                RedrawTarget::AllDisplays => true,
                                RedrawTarget::SpecificDisplays(ids) => {
                                    ids.contains(&window_context.display_id)
                                }
                            };
                            if should_redraw {
                                Self::request_redraw(
                                    &mut window_redraw_request_count,
                                    window_id,
                                    window_context,
                                );
                            }
                        }
                    } else if let LooperMessage::RegisterExternalRenderer(
                        displays,
                        context_id,
                        sender,
                    ) = message
                    {
                        let window_ids = displays
                            .iter()
                            .filter_map(|d| display_to_window_id.get(d))
                            .map(|id| id.to_owned())
                            .collect::<Vec<WindowId>>();
                        for id in &window_ids {
                            if let Some(window_context) = windows.get_mut(id) {
                                let renderer = ExternalRenderer {
                                    displays: displays.clone(),
                                    context_id: context_id.clone(),
                                    message_port: sender.clone(),
                                };
                                log::info!(
                                    "Registering external renderer '{}' on window {:?}",
                                    context_id,
                                    id
                                );
                                window_context
                                    .external_renderers
                                    .insert(context_id.clone(), renderer);
                            }
                        }
                        external_context_to_window_ids.insert(context_id, window_ids);
                    } else if let LooperMessage::RegisterExternalScene(context_id, tag) = message {
                        let Some(window_ids) = external_context_to_window_ids.get(&context_id)
                        else {
                            log::warn!(
                                "Failed to register external scene '{}', \
                                    external context '{}' not found",
                                tag,
                                context_id
                            );
                            return;
                        };
                        for id in window_ids {
                            let Some(window_context) = windows.get_mut(id) else {
                                log::warn!(
                                    "Failed to register external scene '{}', \
                                        window for external context '{}' not found",
                                    tag,
                                    context_id
                                );
                                return;
                            };
                            if window_context.external_renderers.contains_key(&context_id) {
                                log::info!(
                                    "Registering external scene '{}' on window {:?}",
                                    tag,
                                    window_context.winit_window_id()
                                );
                                let scene = ExternalScene {
                                    context_id: context_id.clone(),
                                    scene_visible: false,
                                    tag: tag.clone(),
                                    width: 0,
                                    height: 0,
                                };
                                window_context.external_scenes.push(scene);
                            }
                        }
                    } else if let LooperMessage::DispatchUserInputEvent(event) = message {
                        if let Some(event_listener) = &mut event_handler {
                            let _ = event_listener.handle_event(event);
                        } else {
                            warn!("Not dispatching input event, no listener was set.");
                        }
                    } else {
                        let new_image_available =
                            matches!(message, LooperMessage::DisplayListAndCamera { .. });
                        let (view_descriptors, doc, image_keys) = match message {
                            LooperMessage::DocumentAndDisplayList(doc, dl, image_keys) => {
                                (dl, Some(doc), Some(image_keys))
                            }
                            _ => {
                                let (dl, doc) = message.extract_view_descriptor();
                                (dl, doc, None)
                            }
                        };

                        for mut view_descriptor in view_descriptors {
                            if let Some(winit_window_id) =
                                display_to_window_id.get(&view_descriptor.display_id)
                            {
                                let window_context = windows.get_mut(winit_window_id);
                                if let Some(window_context) = window_context {
                                    // In case a new document or image was dispatched, take care of
                                    // loading them on the renderer.
                                    if doc.is_some() || new_image_available {
                                        window_context.make_current();
                                        // Document swap needs a current gl context.
                                        if let (Some(doc), Some(image_keys)) =
                                            (doc.as_ref(), image_keys.as_ref())
                                        {
                                            let keys = image_keys
                                                .get(&view_descriptor.display_id)
                                                .cloned();
                                            if keys.is_some() {
                                                log::info!(
                                                    "Loading {} images for display {}",
                                                    keys.as_ref().map_or(0, |k| k.len()),
                                                    view_descriptor.display_id
                                                );
                                            } else {
                                                log::warn!(
                                                    "Image key set missing for display {}",
                                                    view_descriptor.display_id
                                                );
                                            }
                                            (*window_context.renderer)
                                                .load_images(doc, keys)
                                                .expect("Cannot load images from the document.");
                                        } else if let Some(ref doc) = doc {
                                            // Fallback for old messages that don't have image keys
                                            log::info!("Got new document, but image_keys missing!");
                                            load_resources_from_doc(
                                                &mut *window_context.renderer,
                                                doc,
                                            )
                                            .expect("Cannot load images from the document.");
                                        }
                                        // Load images/resources from the document and display list.
                                        if new_image_available {
                                            // # Safety: The Renderer's context was made current
                                            // above, so it's safe to load images.
                                            unsafe {
                                                if let Err(_e) = (*window_context.renderer)
                                                    .load_additional_images(
                                                        &view_descriptor.display_list,
                                                    )
                                                {
                                                    debug!(
                                                        "Loading images for document on display {}",
                                                        view_descriptor.display_id
                                                    );
                                                }
                                            }
                                        }
                                    }

                                    // Update visibility of external renderers based on the
                                    // contents of the new display list.
                                    window_context.update_ext_scene_visibility(&view_descriptor);

                                    last_dl_for_window
                                        .insert(*winit_window_id, view_descriptor.display_list);

                                    // increment the redraw request count for the window.
                                    window_redraw_request_count.insert(
                                        *winit_window_id,
                                        window_redraw_request_count
                                            .get(winit_window_id)
                                            .cloned()
                                            .unwrap_or(0u32)
                                            .wrapping_add(1u32),
                                    );
                                    let _ = &window_context.window_context.request_redraw();
                                    if let Some(token) = view_descriptor.latency_token.take() {
                                        token.resolve();
                                    }
                                } else {
                                    error!(
                                        "Received user event for window '{:?}',\
                                         but it does not exist.",
                                        view_descriptor.display_id
                                    );
                                }
                            }
                        }
                    }
                }
                _ => (),
            }
        });
    }

    // Update DPI and size of the renderer from the looper
    fn update_size(
        &mut self,
        display_id: DisplayId,
        dpi: f32,
        width: u32,
        height: u32,
    ) -> Result<(), Error> {
        if let Some(window_id) = self.display_to_window_id.get_mut(&display_id) {
            if let Some(window_context) = self.windows.get_mut(window_id) {
                // # Safety: This context is private and only used by the looper thread,
                // so it's safe to make its GL context current. We need to make it current
                // in order to update the size of the rendering surface.
                unsafe {
                    window_context.make_current();
                    (*window_context.renderer).set_size(width, height, dpi);
                }
            }
        }
        Ok(())
    }

    fn add_display(&mut self, options: LooperOptions) -> Result<(), Error> {
        // Make a window and an OpenGL context.
        let display_id = options.display_id.unwrap_or(DisplayId::new(0));
        if self.display_to_window_id.contains_key(&display_id) {
            return Err(Error::Msg(format!(
                "Display {:?} already exists. Are you creating multiple displays with the same id?",
                display_id
            )));
        }
        let window_builder = WindowBuilder::new()
            .with_inner_size(winit::dpi::PhysicalSize::new(options.width, options.height))
            .with_resizable(true)
            .with_title(format!("harry #{}", display_id));

        let display_builder = DisplayBuilder::new().with_window_builder(Some(window_builder));
        let template = ConfigTemplateBuilder::new();
        let (window, gl_config) =
            display_builder
                .build(&self.event_loop, template, |configs| {
                    // Find the config with the maximum number of samples, so our triangle will
                    // be smooth.
                    configs
                        .reduce(|accum, config| {
                            if config.num_samples() > accum.num_samples() {
                                config
                            } else {
                                accum
                            }
                        })
                        .unwrap()
                })
                .unwrap();

        let window = window.expect("Cannot create window");
        let attrs = window.build_surface_attributes(<_>::default());

        fn create_window_surface(
            gl_config: &glutin::config::Config,
            attrs: &SurfaceAttributes<WindowSurface>,
        ) -> Surface<WindowSurface> {
            for attempt in 1..=GL_RETRIES {
                if let Ok(gl_surface) =
                    // SAFETY: The `gl_config` and `attrs` are valid and owned by this thread.
                    unsafe { gl_config.display().create_window_surface(gl_config, attrs) }
                {
                    return gl_surface;
                }
                warn!(
                    "Failed to create gl_window surface on try {}. Trying again in {}ms.",
                    attempt,
                    GL_WAIT_INTERVAL.as_millis()
                );
                thread::sleep(GL_WAIT_INTERVAL);
            }
            panic!(
                "Failed to create gl window surface via winit+glutin after {} retries.",
                GL_RETRIES
            );
        }

        let gl_surface = create_window_surface(&gl_config, &attrs);
        let raw_window_handle = Some(window.raw_window_handle());

        let context_attributes = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::Gles(None))
            .build(raw_window_handle);

        fn get_context_current(
            gl_surface: &Surface<WindowSurface>,
            gl_config: &glutin::config::Config,
            context_attributes: &ContextAttributes,
        ) -> PossiblyCurrentContext {
            for attempt in 1..=GL_RETRIES {
                // SAFETY: The `gl_config` and `context_attributes` are valid and owned by this
                // thread.
                let not_current_gl_context = unsafe {
                    gl_config.display().create_context(gl_config, context_attributes).unwrap()
                };

                if let Ok(gl_context_current) = not_current_gl_context.make_current(gl_surface) {
                    return gl_context_current;
                }
                warn!(
                    "Failed to get current GL context on try {}. Trying again in {}ms.",
                    attempt,
                    GL_WAIT_INTERVAL.as_millis()
                );
                thread::sleep(GL_WAIT_INTERVAL);
            }
            panic!(
                "Failed to create gl window surface via winit+glutin after {} retries.",
                GL_RETRIES
            );
        }

        let gl_context_current = get_context_current(&gl_surface, &gl_config, &context_attributes);

        // Create the renderer
        let context_holder = ThreadsafeLinuxGLContext::new(gl_context_current, gl_surface, window);

        let mut renderer =
            {
                let impeller_gl_context = ImpellerGLContext {
                    display: gl_config.display().clone(),
                    window_context: context_holder.clone(),
                };
                Box::new(ImpellerRenderer::new(impeller_gl_context).map_err(|e| {
                    Error::Msg(format!("ImpellerRenderer creation failed: {:?}", e))
                })?)
            };

        self.renderer_factory.initialize_renderer(&mut *renderer)?;

        // # Safety: The context is current after just being created, so it's safe to set
        // the size of the rendering surface.
        unsafe {
            renderer.set_size(options.width, options.height, options.dpi);
        }
        if let Some(rotation) = options.display_params.get("display_rotation") {
            let rotation = parse_display_rotation(rotation)?;
            renderer.set_display_rotation(rotation);
        }

        let window_context = WindowContext {
            display_id,
            window_context: context_holder,
            renderer,
            external_renderers: HashMap::new(),
            external_scenes: vec![],
            interaction_helper: InteractionHelper::new(vec![]),
        };
        let window_id = window_context.winit_window_id();

        self.display_to_window_id.insert(display_id, window_id);
        info!(
            "Created window #{} with window id: {:?} for display: {}",
            display_id,
            window_id,
            options
                .display_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| { "no-display-id".to_string() })
        );
        self.windows.insert(window_id, window_context);

        Ok(())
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

    // # Safety: The EGL display associated with the display's context must be
    // valid, or context creation would have failed.
    fn get_egl_display(&self, display_id: &DisplayId) -> Option<HarGlDisplay> {
        if let Some(window_id) = self.display_to_window_id.get(display_id) {
            if let Some(window) = self.windows.get(window_id) {
                if let Ok(holder) = window.window_context.context_holder.lock() {
                    if let Some(context) = &holder.context {
                        let glutin::display::RawDisplay::Egl(display_ptr) =
                            context.display().raw_display();
                        return Some(HarGlDisplay::from_ptr(display_ptr));
                    }
                }
            }
        }
        None
    }

    fn get_context_factory(&self) -> Option<Arc<dyn GlContextFactory>> {
        None
    }
}

impl<FactoryType: 'static + RendererHelper> LooperImpl<FactoryType> {
    fn deliver_raw_input_event(
        windows: &mut HashMap<WindowId, WindowContext>,
        event_handler: &mut Option<Box<dyn UiEventListener>>,
        window_id: &WindowId,
        user_input: RawUserInputEvent,
    ) {
        let Some(event_handler) = event_handler else {
            log::trace!("Not handling event, no listener set.");
            return;
        };
        let window_context = windows.get_mut(window_id);
        if let Some(window_context) = window_context {
            // Resolve and send the node id if any.
            let node_ids = window_context
                .interaction_helper
                .find_nodes_for_event(user_input.x as _, user_input.y as _);
            UserInputDispatcher::dispatch_raw_user_input(node_ids, user_input, event_handler);
        } else {
            warn!("Cannot find the window: {window_id:?}");
        }
    }

    fn render(window: &mut WindowContext, display_list: &[DisplayListEntry]) {
        window.make_current();

        // # Safety: The Renderer's context was made current above, so it's
        // safe to render.
        unsafe {
            window.renderer.render(display_list);
        }
        // Update the interaction helper with interactive nodes from the current frame.
        window.interaction_helper = InteractionHelper::from_display_list(display_list);
    }

    fn request_redraw(
        window_redraw_request_count: &mut HashMap<WindowId, u32>,
        window_id: &WindowId,
        window_context: &WindowContext,
    ) {
        window_redraw_request_count.insert(
            *window_id,
            window_redraw_request_count.get(window_id).cloned().unwrap_or(0u32).wrapping_add(1u32),
        );
        let _ = &window_context.window_context.request_redraw();
    }

    fn winit_to_har_keycode(winit_keycode: VirtualKeyCode) -> Option<KeyCode> {
        match winit_keycode {
            VirtualKeyCode::Key1 => Some(KeyCode::Key1),
            VirtualKeyCode::Key2 => Some(KeyCode::Key2),
            VirtualKeyCode::Key3 => Some(KeyCode::Key3),
            VirtualKeyCode::Key4 => Some(KeyCode::Key4),
            VirtualKeyCode::Key5 => Some(KeyCode::Key5),
            VirtualKeyCode::Key6 => Some(KeyCode::Key6),
            VirtualKeyCode::Key7 => Some(KeyCode::Key7),
            VirtualKeyCode::Key8 => Some(KeyCode::Key8),
            VirtualKeyCode::Key9 => Some(KeyCode::Key9),
            VirtualKeyCode::Key0 => Some(KeyCode::Key0),
            VirtualKeyCode::A => Some(KeyCode::A),
            VirtualKeyCode::B => Some(KeyCode::B),
            VirtualKeyCode::C => Some(KeyCode::C),
            VirtualKeyCode::D => Some(KeyCode::D),
            VirtualKeyCode::E => Some(KeyCode::E),
            VirtualKeyCode::F => Some(KeyCode::F),
            VirtualKeyCode::G => Some(KeyCode::G),
            VirtualKeyCode::H => Some(KeyCode::H),
            VirtualKeyCode::I => Some(KeyCode::I),
            VirtualKeyCode::J => Some(KeyCode::J),
            VirtualKeyCode::K => Some(KeyCode::K),
            VirtualKeyCode::L => Some(KeyCode::L),
            VirtualKeyCode::M => Some(KeyCode::M),
            VirtualKeyCode::N => Some(KeyCode::N),
            VirtualKeyCode::O => Some(KeyCode::O),
            VirtualKeyCode::P => Some(KeyCode::P),
            VirtualKeyCode::Q => Some(KeyCode::Q),
            VirtualKeyCode::R => Some(KeyCode::R),
            VirtualKeyCode::S => Some(KeyCode::S),
            VirtualKeyCode::T => Some(KeyCode::T),
            VirtualKeyCode::U => Some(KeyCode::U),
            VirtualKeyCode::V => Some(KeyCode::V),
            VirtualKeyCode::W => Some(KeyCode::W),
            VirtualKeyCode::X => Some(KeyCode::X),
            VirtualKeyCode::Y => Some(KeyCode::Y),
            VirtualKeyCode::Z => Some(KeyCode::Z),
            VirtualKeyCode::Escape => Some(KeyCode::Escape),
            VirtualKeyCode::F1 => Some(KeyCode::F1),
            VirtualKeyCode::F2 => Some(KeyCode::F2),
            VirtualKeyCode::F3 => Some(KeyCode::F3),
            VirtualKeyCode::F4 => Some(KeyCode::F4),
            VirtualKeyCode::F5 => Some(KeyCode::F5),
            VirtualKeyCode::F6 => Some(KeyCode::F6),
            VirtualKeyCode::F7 => Some(KeyCode::F7),
            VirtualKeyCode::F8 => Some(KeyCode::F8),
            VirtualKeyCode::F9 => Some(KeyCode::F9),
            VirtualKeyCode::F10 => Some(KeyCode::F10),
            VirtualKeyCode::F11 => Some(KeyCode::F11),
            VirtualKeyCode::F12 => Some(KeyCode::F12),
            VirtualKeyCode::Insert => Some(KeyCode::Insert),
            VirtualKeyCode::Home => Some(KeyCode::Home),
            VirtualKeyCode::Delete => Some(KeyCode::Delete),
            VirtualKeyCode::End => Some(KeyCode::End),
            VirtualKeyCode::PageDown => Some(KeyCode::PageDown),
            VirtualKeyCode::PageUp => Some(KeyCode::PageUp),
            VirtualKeyCode::Left => Some(KeyCode::Left),
            VirtualKeyCode::Up => Some(KeyCode::Up),
            VirtualKeyCode::Right => Some(KeyCode::Right),
            VirtualKeyCode::Down => Some(KeyCode::Down),
            VirtualKeyCode::Back => Some(KeyCode::Backspace),
            VirtualKeyCode::Return => Some(KeyCode::Enter),
            VirtualKeyCode::Space => Some(KeyCode::Space),
            VirtualKeyCode::Numpad0 => Some(KeyCode::Numpad0),
            VirtualKeyCode::Numpad1 => Some(KeyCode::Numpad1),
            VirtualKeyCode::Numpad2 => Some(KeyCode::Numpad2),
            VirtualKeyCode::Numpad3 => Some(KeyCode::Numpad3),
            VirtualKeyCode::Numpad4 => Some(KeyCode::Numpad4),
            VirtualKeyCode::Numpad5 => Some(KeyCode::Numpad5),
            VirtualKeyCode::Numpad6 => Some(KeyCode::Numpad6),
            VirtualKeyCode::Numpad7 => Some(KeyCode::Numpad7),
            VirtualKeyCode::Numpad8 => Some(KeyCode::Numpad8),
            VirtualKeyCode::Numpad9 => Some(KeyCode::Numpad9),
            VirtualKeyCode::NumpadAdd => Some(KeyCode::NumpadAdd),
            VirtualKeyCode::NumpadDivide => Some(KeyCode::NumpadDivide),
            VirtualKeyCode::NumpadDecimal => Some(KeyCode::NumpadDecimal),
            VirtualKeyCode::NumpadEnter => Some(KeyCode::NumpadEnter),
            VirtualKeyCode::NumpadMultiply => Some(KeyCode::NumpadMultiply),
            VirtualKeyCode::NumpadSubtract => Some(KeyCode::NumpadSubtract),
            VirtualKeyCode::LAlt => Some(KeyCode::LeftAlt),
            VirtualKeyCode::LControl => Some(KeyCode::LeftControl),
            VirtualKeyCode::LShift => Some(KeyCode::LeftShift),
            VirtualKeyCode::LWin => Some(KeyCode::LeftSuper),
            VirtualKeyCode::RAlt => Some(KeyCode::RightAlt),
            VirtualKeyCode::RControl => Some(KeyCode::RightControl),
            VirtualKeyCode::RShift => Some(KeyCode::RightShift),
            VirtualKeyCode::RWin => Some(KeyCode::RightSuper),
            VirtualKeyCode::Tab => Some(KeyCode::Tab),
            VirtualKeyCode::Pause => Some(KeyCode::Pause),
            VirtualKeyCode::Capital => Some(KeyCode::CapsLock),
            VirtualKeyCode::Scroll => Some(KeyCode::ScrollLock),
            VirtualKeyCode::Numlock => Some(KeyCode::NumLock),
            VirtualKeyCode::Snapshot => Some(KeyCode::PrintScreen),
            VirtualKeyCode::Apps => Some(KeyCode::Menu),
            _ => None,
        }
    }
}

/// Holds the GL context, surface, and window for a Linux window.
pub struct LinuxContextHolder {
    context: Option<PossiblyCurrentContext>,
    surface: Surface<WindowSurface>,
    window: Window,
}

impl LinuxContextHolder {
    fn new(
        context: PossiblyCurrentContext,
        surface: Surface<WindowSurface>,
        window: Window,
    ) -> LinuxContextHolder {
        LinuxContextHolder { context: Some(context), surface, window }
    }
    fn make_current(&self) {
        let context = &self.context;
        context
            .as_ref()
            .unwrap()
            .make_current(&self.surface)
            .expect("Cannot make context current.");
    }
}

/// An Arc+Mutex based wrapper for a display context. Same interface.
/// This is needed because our multi-display support needs to call
/// `make_current` but Impeller needs to correctly invoke `swap_buffers`
/// at the correct time.
///
#[derive(Clone)]
struct ThreadsafeLinuxGLContext {
    context_holder: Arc<Mutex<LinuxContextHolder>>,
}

impl ThreadsafeLinuxGLContext {
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new(
        context: PossiblyCurrentContext,
        surface: Surface<WindowSurface>,
        window: Window,
    ) -> ThreadsafeLinuxGLContext {
        ThreadsafeLinuxGLContext {
            context_holder: Arc::new(Mutex::new(LinuxContextHolder::new(context, surface, window))),
        }
    }
    pub fn make_current(&self) {
        let holder = self.context_holder.lock().unwrap();
        holder.make_current();
    }
    pub fn swap_buffers(&self) -> bool {
        let mut holder = self.context_holder.lock().unwrap();
        let context = holder.context.take().unwrap();
        let success = holder.surface.swap_buffers(&context).is_ok();
        let _ = holder.context.insert(context);
        success
    }
    pub fn resize(&self, width: u32, height: u32) {
        let holder = self.context_holder.lock().unwrap();
        holder.surface.resize(
            holder.context.as_ref().unwrap(),
            NonZeroU32::new(width).unwrap(),
            NonZeroU32::new(height).unwrap(),
        );
    }
    pub fn request_redraw(&self) {
        let holder = self.context_holder.lock().unwrap();
        holder.window.request_redraw()
    }
    pub fn window_id(&self) -> WindowId {
        let holder = self.context_holder.lock().unwrap();
        holder.window.id()
    }
}

struct ImpellerGLContext {
    display: glutin::display::Display,
    window_context: ThreadsafeLinuxGLContext,
}

// Impeller needs a GLContext implementation.
// SAFETY: See individual method documentation for implementation safety notes.
unsafe impl GLContext for ImpellerGLContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL library
    // function, or null.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        let addr = CString::new(name).expect("Invalid address");
        self.display.get_proc_address(&addr)
    }

    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        self.window_context.make_current();
        Ok(())
    }

    unsafe fn swap_buffers(&mut self) -> bool {
        self.window_context.swap_buffers()
    }

    // SAFETY: The Display associated with this context will be valid as long as the
    // context itself is valid. None will be returned if the context cannot be
    // properly accessed.
    fn get_egl_display(&self) -> Option<HarGlDisplay> {
        let holder = self.window_context.context_holder.lock().unwrap();
        if let Some(context) = &holder.context {
            let glutin::display::RawDisplay::Egl(display_ptr) = context.display().raw_display();
            return Some(HarGlDisplay::from_ptr(display_ptr));
        }
        None
    }
}
