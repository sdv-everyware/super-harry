/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! Protocol-agnostic looper implementation for Linux workstation environments.

use crate::looper::wayland_backend::WaylandWindowBackend;
use crate::looper::x11_backend::X11WindowBackend;
use har_gl_context::DefaultHarGlContextFactory;
use har_gl_context::{HarGlContextId, HarGlContextManager};
use har_platform_api::error::Error;
use har_platform_api::graphics::{
    DisplayRotation, GLContext, GlContextFactory, HarGlSurface, HarWindowContextId, PlatformEvent,
    Renderer, WindowBackend,
};
use har_platform_api::looper::observer::SimpleRenderObserver;
use har_platform_api::looper::{
    DisplayId, ExternalRenderer, ExternalRendererMessage, ExternalScene, HarGlDisplay, Looper,
    LooperMessage, LooperOptions, RenderToken, RendererHelper, TickOutput, UiEventListener,
    UserInputDispatcher, ViewDescriptor, ViewDescriptors,
};
use har_platform_api::user_input::interactions::InteractionHelper;
use har_platform_api::user_input::UserInputEvent;
use impeller_renderer::ImpellerRenderer;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

struct ImpellerGLContext {
    context_manager: Rc<RefCell<HarGlContextManager>>,
    context_id: HarGlContextId,
}

// SAFETY: See individual method documentation for implementation safety notes.
unsafe impl GLContext for ImpellerGLContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL
    // library function, or null.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        har_gl_context::get_gl_proc_address(name) as *mut std::ffi::c_void
    }

    unsafe fn make_current(&self) -> Result<(), har_platform_api::graphics::GLContextError> {
        let mut manager = self.context_manager.borrow_mut();
        let context = manager.get_context(&self.context_id).map_err(|err| {
            har_platform_api::graphics::GLContextError::Other(format!(
                "Failed to find context for make_current {:?}",
                err
            ))
        })?;
        // SAFETY: context is guaranteed to be valid.
        unsafe { context.make_current() }.map_err(|err| {
            har_platform_api::graphics::GLContextError::Other(format!(
                "Unable to make GL context current {:?}",
                err
            ))
        })?;
        Ok(())
    }

    unsafe fn swap_buffers(&mut self) -> bool {
        let mut manager = self.context_manager.borrow_mut();
        let context = match manager.get_context(&self.context_id) {
            Err(_) => {
                return false;
            }
            Ok(c) => c,
        };
        // SAFETY: This is using a valid context with valid buffers.
        unsafe { context.swap_buffers() }
    }

    // SAFETY: The context will be a HarWindowContext, which guarantees the validity
    // of the Display pointer as long as the context itself is valid.
    fn get_egl_display(&self) -> Option<HarGlDisplay> {
        match self.context_manager.borrow_mut().get_context(&self.context_id) {
            Ok(context) => context.get_egl_display(),
            Err(_) => None,
        }
    }
}

/// Holds state for a single active native window.
pub struct WindowContext {
    /// The native window backend abstraction.
    pub backend: Box<dyn WindowBackend>,
    /// The unique context identifier for this window.
    pub context_id: HarGlContextId,
    /// The renderer instance.
    pub renderer: Box<dyn Renderer>,
    /// The display ID.
    pub display_id: DisplayId,
    /// Current width.
    pub width: u32,
    /// Current height.
    pub height: u32,
    /// Helper for resolving hit-tested interactive nodes.
    pub interaction_helper: InteractionHelper,
}

/// Looper implementation for desktop Linux.
#[allow(dead_code)]
pub struct LooperImpl<FactoryType: RendererHelper> {
    /// Initial looper and display configuration options.
    options: LooperOptions,
    /// Factory for loading resources and initializing renderers.
    renderer_factory: FactoryType,
    /// Active window contexts mapped by their unique display identifier.
    windows: HashMap<DisplayId, WindowContext>,
    /// Shared GL context factory for creating window-attached graphics contexts.
    gl_context_factory: Arc<DefaultHarGlContextFactory>,
    /// Manager for cached HarGlContexts.
    gl_context_manager: Rc<RefCell<HarGlContextManager>>,
    /// Listener for propagating user input and window lifecycle events to the reducer.
    event_handler: Option<Box<dyn UiEventListener>>,
    /// Observer for frame metadata.
    pub observer: Option<SimpleRenderObserver>,
    /// High-availability performance monitor tracking frame-rates and latency tokens.
    fps_monitor: har_monitoring::fps_monitor::FpsMonitor,
    /// Registered external renderers streaming secondary content (e.g., camera streams).
    external_renderers: HashMap<String, ExternalRenderer>,
    /// Cached descriptions of external composition scenes.
    external_scenes: Vec<ExternalScene>,
    /// Cached display lists ready for rendering per display window.
    last_view_descriptors: Option<ViewDescriptors>,
    render_complete_callback: Box<dyn Fn(RenderToken) + 'static>,
}

/// When the Wayland server doesn't support server-side window decorations, we need
/// to add client-side decorations to the display list for the window. This function
/// alters the given display list to include the client-side decorations.
fn inject_csd_frame<'a>(
    win_ctx: &WindowContext,
    display_id: DisplayId,
    display_list: &[display_list::DisplayListEntry<'a>],
) -> Vec<display_list::DisplayListEntry<'a>> {
    use display_list::{DisplayListAppearance, DisplayListEntry};
    use har_graphics_types::Color;
    use har_graphics_types::{PathCommand, PathElement, WindingRule};
    use squoosh::drawable::bounds::Rect;
    use squoosh::drawable::shape::VectorPath;
    use squoosh::drawable::style::{Background, Stroke, StrokeAlign, StrokeWeight, Style};
    use squoosh::drawable::transform::Transform;

    let mut new_list = Vec::with_capacity(display_list.len() + 5);
    let wayland = win_ctx.backend.as_any().downcast_ref::<WaylandWindowBackend>().unwrap();
    let is_dark = wayland.csd_theme_is_dark();
    let is_active = wayland.is_window_active();
    let is_hovered = wayland.close_button_hovered();
    let w = win_ctx.width as f32;

    // Header rect
    let bg_color = if is_dark {
        if is_active {
            Color::from((0.14, 0.14, 0.14, 1.0))
        } else {
            Color::from((0.18, 0.18, 0.18, 1.0))
        }
    } else if is_active {
        Color::from((0.98, 0.98, 0.98, 1.0))
    } else {
        Color::from((0.92, 0.92, 0.92, 1.0))
    };
    let bg_style = Style {
        opacity: 1.0,
        background: vec![Background::Solid { color: bg_color, opacity: 1.0 }],
        ..Default::default()
    };

    new_list.push(DisplayListEntry {
        bounds: Rect::new(0.0, 0.0, w, 32.0),
        absolute_bounds: Rect::new(0.0, 0.0, w, 32.0),
        appearance: DisplayListAppearance::Rect {
            style: bg_style.into(),
            rect: Rect::new(0.0, 0.0, w, 32.0),
        },
        name: Some("CSD_Header".into()),
        interactive: false,
    });

    // Title text
    let text_bg = Background::Solid {
        color: if is_dark {
            if is_active {
                Color::from((1.0, 1.0, 1.0, 1.0))
            } else {
                Color::from((0.6, 0.6, 0.6, 1.0))
            }
        } else if is_active {
            Color::from((0.0, 0.0, 0.0, 1.0))
        } else {
            Color::from((0.4, 0.4, 0.4, 1.0))
        },
        opacity: 1.0,
    };
    let text_style = Style {
        opacity: 1.0,
        font_size: 14.0,
        font_weight: 700.0,
        font_family: Some("Roboto".into()),
        text_color: text_bg,
        ..Default::default()
    };

    new_list.push(DisplayListEntry {
        bounds: Rect::new(16.0, 4.0, w - 64.0, 24.0),
        absolute_bounds: Rect::new(16.0, 4.0, w - 64.0, 24.0),
        appearance: DisplayListAppearance::Text {
            area: Rect::new(16.0, 4.0, w - 64.0, 24.0),
            text: format!("HAR Display #{}", display_id).into(),
            style: text_style.into(),
        },
        name: Some("CSD_Title".into()),
        interactive: false,
    });

    // Close button background (only visible when hovered)
    let close_bg = if is_hovered {
        if is_dark {
            Color::from((0.25, 0.25, 0.25, 1.0))
        } else {
            Color::from((0.88, 0.88, 0.88, 1.0))
        }
    } else {
        Color::from((0.0, 0.0, 0.0, 0.0))
    };
    let close_bg_style = Style {
        opacity: 1.0,
        background: vec![Background::Solid { color: close_bg, opacity: 1.0 }],
        ..Default::default()
    };

    new_list.push(DisplayListEntry {
        bounds: Rect::new(w - 32.0, 4.0, 24.0, 24.0),
        absolute_bounds: Rect::new(w - 32.0, 4.0, 24.0, 24.0),
        appearance: DisplayListAppearance::RoundedRect {
            style: close_bg_style.into(),
            rect: Rect::new(w - 32.0, 4.0, 24.0, 24.0),
            corner_radius: [12.0, 12.0, 12.0, 12.0],
            corner_smoothing: 0.0,
        },
        name: Some("CSD_Close_BG".into()),
        interactive: false,
    });

    // Close button X icon
    let close_x_color = if is_hovered {
        Color::from((1.0, 1.0, 1.0, 1.0))
    } else if is_dark {
        if is_active {
            Color::from((1.0, 1.0, 1.0, 1.0))
        } else {
            Color::from((0.6, 0.6, 0.6, 1.0))
        }
    } else if is_active {
        Color::from((0.0, 0.0, 0.0, 1.0))
    } else {
        Color::from((0.4, 0.4, 0.4, 1.0))
    };
    let stroke_commands = vec![
        PathCommand::MoveTo { x: w - 24.0, y: 12.0 },
        PathCommand::LineTo { x: w - 16.0, y: 20.0 },
        PathCommand::MoveTo { x: w - 16.0, y: 12.0 },
        PathCommand::LineTo { x: w - 24.0, y: 20.0 },
    ];
    let stroke_path = VectorPath::from(vec![PathElement {
        commands: stroke_commands,
        winding_rule: WindingRule::NonZero,
    }]);
    let close_x_style = Style {
        opacity: 1.0,
        stroke: Stroke {
            stroke_align: StrokeAlign::Center,
            stroke_weight: StrokeWeight::Uniform(1.5),
            strokes: vec![Background::Solid { color: close_x_color, opacity: 1.0 }],
        },
        ..Default::default()
    };

    new_list.push(DisplayListEntry {
        bounds: Rect::new(w - 28.0, 4.0, 16.0, 24.0),
        absolute_bounds: Rect::new(w - 28.0, 4.0, 16.0, 24.0),
        appearance: DisplayListAppearance::Path {
            path: VectorPath::from(Vec::new()),
            stroke: stroke_path,
            style: close_x_style.into(),
        },
        name: Some("CSD_Close_X".into()),
        interactive: false,
    });

    // Push transform for content
    new_list.push(DisplayListEntry {
        bounds: Rect::new(0.0, 32.0, w, win_ctx.height as f32 - 32.0),
        absolute_bounds: Rect::new(0.0, 32.0, w, win_ctx.height as f32 - 32.0),
        appearance: DisplayListAppearance::PushTransform3D {
            transform: Transform::make_translate(0.0, 32.0, 0.0),
            level: 0,
        },
        name: Some("CSD_Push".into()),
        interactive: false,
    });

    for entry in display_list {
        new_list.push(entry.clone());
    }

    new_list.push(DisplayListEntry {
        bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
        absolute_bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
        appearance: DisplayListAppearance::PopTransform3D { level: 0 },
        name: Some("CSD_Pop".into()),
        interactive: false,
    });

    new_list
}

impl<FactoryType: RendererHelper + 'static> LooperImpl<FactoryType> {
    fn handle_message(&mut self, msg: LooperMessage) -> Result<(), Error> {
        match msg {
            LooperMessage::DisplayList(views) => {
                for v in views.views() {
                    if let Some(win_ctx) = self.windows.get_mut(&v.display_id) {
                        win_ctx.interaction_helper =
                            InteractionHelper::from_display_list(&v.display_list);
                    }
                    self.update_ext_scene_visibility(v);
                }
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
            }
            LooperMessage::DocumentAndDisplayList(doc, views, image_keys) => {
                for v in views.views() {
                    if let Some(win_ctx) = self.windows.get_mut(&v.display_id) {
                        // SAFETY: The window context exists and corresponds to a valid native
                        // window surface, fulfilling the contract for activating the graphics
                        // context on the current thread.
                        unsafe {
                            let _ = win_ctx.renderer.make_current();
                        }
                        let keys = image_keys.get(&v.display_id).cloned();
                        let _ = win_ctx.renderer.load_images(&doc, keys);
                        let _ = self.renderer_factory.load_deferred_fonts(&mut *win_ctx.renderer);
                        win_ctx.interaction_helper =
                            InteractionHelper::from_display_list(&v.display_list);
                    }
                    self.update_ext_scene_visibility(v);
                }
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
            }
            LooperMessage::DisplayListAndCamera(views) => {
                for v in views.views() {
                    if let Some(win_ctx) = self.windows.get_mut(&v.display_id) {
                        win_ctx.interaction_helper =
                            InteractionHelper::from_display_list(&v.display_list);
                    }
                    self.update_ext_scene_visibility(v);
                }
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
            }
            LooperMessage::RegisterExternalRenderer(displays, context_id, sender) => {
                let ext = ExternalRenderer {
                    displays,
                    context_id: context_id.clone(),
                    message_port: sender,
                };
                self.external_renderers.insert(context_id, ext);
            }
            LooperMessage::RegisterExternalScene(context_id, tag) => {
                self.external_scenes.push(ExternalScene {
                    context_id,
                    tag,
                    scene_visible: false,
                    width: 0,
                    height: 0,
                });
            }
            LooperMessage::Render(_ctx_id, image, _force) => {
                let arc_img: Arc<dyn external_image::ExternalImage> = image.into();
                for win_ctx in self.windows.values_mut() {
                    // SAFETY: The window context exists and corresponds to a valid native window
                    // surface, fulfilling the contract for activating the graphics context on the
                    // current thread.
                    unsafe {
                        let _ = win_ctx.renderer.make_current();
                    }
                    let _ = win_ctx.renderer.load_external_image(Arc::clone(&arc_img));
                }
            }
            LooperMessage::RequestRedraw(_target) => {}
            LooperMessage::UpdateDisplaySize(display_id, dpi, size) => {
                let _ = self.update_size(display_id, dpi, size.width as u32, size.height as u32);
            }
            LooperMessage::DispatchUserInputEvent(ev) => {
                if let Some(listener) = &mut self.event_handler {
                    let _ = listener.handle_event(ev);
                }
            }
            LooperMessage::Clear(display_ids) => {
                for id in display_ids {
                    if let Some(win_ctx) = self.windows.get_mut(&id) {
                        // SAFETY:
                        // 1. The looper runs entirely on a single thread, ensuring no other
                        //    thread is using this OpenGL context concurrently when calling
                        //    `make_current`.
                        // 2. We verify `make_current` succeeds (via `Ok(_)`) before calling
                        //    `clear`, ensuring the context is current on the calling thread
                        //    when clearing.
                        unsafe {
                            match win_ctx.renderer.make_current() {
                                Ok(_) => {
                                    if let Err(e) = win_ctx.renderer.clear() {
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
            }
            LooperMessage::ResourceManagerMessage(rm_msg) => {
                for win_ctx in self.windows.values_mut() {
                    win_ctx.renderer.handle_resource_manager_message(rm_msg.clone());
                }
            }
            LooperMessage::AddDisplay(opts, sender) => {
                let res = self.add_display(*opts);
                let _ = sender.send(res);
            }
            LooperMessage::Exit => {
                if let Some(last) = self.last_view_descriptors.take() {
                    let token = last.into_render_token();
                    (self.render_complete_callback)(token);
                }
            }
        }
        Ok(())
    }

    /// Updates the visibility and layout bounds of registered external scenes based
    /// on the display list.
    fn update_ext_scene_visibility(&mut self, view: &ViewDescriptor) {
        let external_images: HashMap<String, _> = (view.display_list.iter())
            .filter_map(|e| match &e.appearance {
                display_list::DisplayListAppearance::ExternalImage { tag, rect, .. } => {
                    Some((tag.to_string(), rect))
                }
                _ => None,
            })
            .collect();

        for scene in &mut self.external_scenes {
            if let Some(renderer) = self.external_renderers.get(&scene.context_id) {
                if renderer.displays.contains(&view.display_id) {
                    if let Some(rect) = external_images.get(&scene.tag) {
                        let width = rect.width.round() as u32;
                        let height = rect.height.round() as u32;
                        if !scene.scene_visible || scene.width != width || scene.height != height {
                            scene.scene_visible = true;
                            scene.width = width;
                            scene.height = height;
                            let _ =
                                renderer.message_port.send(ExternalRendererMessage::SceneVisible(
                                    scene.tag.to_string(),
                                    view.display_id,
                                    true,
                                    width,
                                    height,
                                ));
                        }
                    } else if scene.scene_visible {
                        scene.scene_visible = false;
                        let _ = renderer.message_port.send(ExternalRendererMessage::SceneVisible(
                            scene.tag.to_string(),
                            view.display_id,
                            false,
                            0,
                            0,
                        ));
                    }
                }
            }
        }
    }
}

/// A Looper implementation for Linux.
///
/// # Safety: See get_egl_display() for implementation safety notes.
unsafe impl<FactoryType: 'static + RendererHelper> Looper<FactoryType> for LooperImpl<FactoryType> {
    fn new<FrameCallbackType: Fn(RenderToken) + 'static>(
        options: LooperOptions,
        renderer_factory: FactoryType,
        on_frame_complete_callback: FrameCallbackType,
    ) -> Result<Self, Error> {
        let factory = Arc::new(DefaultHarGlContextFactory::new());
        let manager = HarGlContextManager::new(factory.clone());
        let mut looper = LooperImpl {
            options: options.clone(),
            renderer_factory,
            windows: HashMap::new(),
            gl_context_factory: factory,
            gl_context_manager: Rc::new(RefCell::new(manager)),
            event_handler: None,
            observer: None,
            fps_monitor: har_monitoring::fps_monitor::FpsMonitor::new("render"),
            external_renderers: HashMap::new(),
            external_scenes: Vec::new(),
            last_view_descriptors: None,
            render_complete_callback: Box::new(on_frame_complete_callback),
        };
        looper.add_display(options)?;
        Ok(looper)
    }

    fn tick(&mut self, looper_message: LooperMessage) -> Result<TickOutput, Error> {
        self.handle_message(looper_message)?;

        let mut all_events = Vec::new();
        for (display_id, win_ctx) in &mut self.windows {
            let events = win_ctx.backend.poll_events();
            for ev in events {
                all_events.push((*display_id, ev));
            }
        }

        for (display_id, ev) in all_events {
            match ev {
                PlatformEvent::CloseRequested => {
                    log::info!("Window close requested for {:?}", display_id);
                }
                PlatformEvent::Resized { width, height } => {
                    if let Some(win_ctx) = self.windows.get_mut(&display_id) {
                        win_ctx.width = width;
                        win_ctx.height = height;
                        // SAFETY: The native window has been successfully resized and its context
                        // made current on this thread, fulfilling the contract for setting the
                        // renderer viewport dimensions.
                        unsafe {
                            let _ = win_ctx.renderer.make_current();
                            win_ctx.renderer.set_size(
                                width,
                                height,
                                win_ctx.renderer.get_current_dpi(),
                            );
                        }
                    }
                    if let Some(listener) = &mut self.event_handler {
                        listener.handle_container_size_change(display_id, width, height);
                    }
                }
                PlatformEvent::UserInput(mut raw) => {
                    raw.display_id = display_id;
                    if let Some(listener) = &mut self.event_handler {
                        let node_ids = if let Some(win_ctx) = self.windows.get(&display_id) {
                            win_ctx
                                .interaction_helper
                                .find_nodes_for_event(raw.x as u64, raw.y as u64)
                        } else {
                            Vec::new()
                        };
                        UserInputDispatcher::dispatch_raw_user_input(node_ids, raw, listener);
                    }
                }
                PlatformEvent::Key(key) => {
                    if let Some(listener) = &mut self.event_handler {
                        let _ = listener.handle_event(UserInputEvent::KeyEvent(key));
                    }
                }
            }
        }

        let output = TickOutput::default();
        let mut token = self.fps_monitor.frame_start();
        token.render_started();

        for (display_id, win_ctx) in &mut self.windows {
            if let Some(vd) = &self.last_view_descriptors {
                if let Some(view) = vd.views().iter().find(|v| v.display_id == *display_id) {
                    for ext in self.external_renderers.values() {
                        let _ = ext.message_port.send(ExternalRendererMessage::RenderStart);
                    }

                    // SAFETY: The window context is current on the rendering thread and the display
                    // list contains valid layout nodes, fulfilling the contract to render the frame.
                    unsafe {
                        let _ = win_ctx.renderer.make_current();
                        let active = if let Some(wayland) =
                            win_ctx.backend.as_any().downcast_ref::<WaylandWindowBackend>()
                        {
                            wayland.is_csd_active()
                        } else {
                            false
                        };
                        if active {
                            let csd_list =
                                inject_csd_frame(win_ctx, *display_id, &view.display_list);
                            win_ctx.renderer.render(&csd_list);
                        } else {
                            win_ctx.renderer.render(&view.display_list);
                        }
                    }

                    for ext in self.external_renderers.values() {
                        let _ = ext.message_port.send(ExternalRendererMessage::SwapComplete);
                    }
                }
            }
        }

        token.render_finished();
        self.fps_monitor.complete_frame(token);

        Ok(output)
    }

    fn start(mut self, looper_rx: std::sync::mpsc::Receiver<LooperMessage>) -> Result<(), Error> {
        log::info!("Starting synchronous tick-friendly looper loop");
        let target_duration = std::time::Duration::from_millis(1000 / 60);

        loop {
            let frame_start = std::time::Instant::now();

            while let Ok(msg) = looper_rx.try_recv() {
                if let LooperMessage::Exit = msg {
                    log::info!("Exit received, stopping looper");
                    return Ok(());
                }
                let _ = self.handle_message(msg);
            }

            let mut all_events = Vec::new();
            for (display_id, win_ctx) in &mut self.windows {
                let events = win_ctx.backend.poll_events();
                for ev in events {
                    all_events.push((*display_id, ev));
                }
            }

            for (display_id, ev) in all_events {
                match ev {
                    PlatformEvent::CloseRequested => {
                        log::info!("Window close requested, exiting");
                        self.windows.clear();
                        return Ok(());
                    }
                    PlatformEvent::Resized { width, height } => {
                        if let Some(win_ctx) = self.windows.get_mut(&display_id) {
                            win_ctx.width = width;
                            win_ctx.height = height;
                            // SAFETY: The native window has been successfully resized and its
                            // context made current on this thread, fulfilling the contract for
                            // setting the renderer viewport dimensions.
                            unsafe {
                                let _ = win_ctx.renderer.make_current();
                                win_ctx.renderer.set_size(
                                    width,
                                    height,
                                    win_ctx.renderer.get_current_dpi(),
                                );
                            }
                        }
                        if let Some(listener) = &mut self.event_handler {
                            listener.handle_container_size_change(display_id, width, height);
                        }
                    }
                    PlatformEvent::UserInput(mut raw) => {
                        raw.display_id = display_id;
                        if let Some(listener) = &mut self.event_handler {
                            let node_ids = if let Some(win_ctx) = self.windows.get(&display_id) {
                                win_ctx
                                    .interaction_helper
                                    .find_nodes_for_event(raw.x as u64, raw.y as u64)
                            } else {
                                Vec::new()
                            };
                            UserInputDispatcher::dispatch_raw_user_input(node_ids, raw, listener);
                        }
                    }
                    PlatformEvent::Key(key) => {
                        if let Some(listener) = &mut self.event_handler {
                            let _ = listener.handle_event(UserInputEvent::KeyEvent(key));
                        }
                    }
                }
            }

            let mut token = self.fps_monitor.frame_start();
            token.render_started();

            for (display_id, win_ctx) in &mut self.windows {
                if let Some(vd) = &self.last_view_descriptors {
                    if let Some(view) = vd.views().iter().find(|v| v.display_id == *display_id) {
                        for ext in self.external_renderers.values() {
                            let _ = ext.message_port.send(ExternalRendererMessage::RenderStart);
                        }

                        // SAFETY: The window context is current on the rendering thread and the
                        // display list contains valid layout nodes, fulfilling the contract to render
                        // the frame.
                        unsafe {
                            let _ = win_ctx.renderer.make_current();
                            let active = if let Some(wayland) =
                                win_ctx.backend.as_any().downcast_ref::<WaylandWindowBackend>()
                            {
                                wayland.is_csd_active()
                            } else {
                                false
                            };
                            if active {
                                let csd_list =
                                    inject_csd_frame(win_ctx, *display_id, &view.display_list);
                                win_ctx.renderer.render(&csd_list);
                            } else {
                                win_ctx.renderer.render(&view.display_list);
                            }
                        }

                        for ext in self.external_renderers.values() {
                            let _ = ext.message_port.send(ExternalRendererMessage::SwapComplete);
                        }
                    }
                }
            }

            token.render_finished();
            self.fps_monitor.complete_frame(token);

            let elapsed = frame_start.elapsed();
            if elapsed < target_duration {
                std::thread::sleep(target_duration - elapsed);
            }
        }
    }

    fn update_size(
        &mut self,
        display_id: DisplayId,
        dpi: f32,
        width: u32,
        height: u32,
    ) -> Result<(), Error> {
        if let Some(win_ctx) = self.windows.get_mut(&display_id) {
            win_ctx.width = width;
            win_ctx.height = height;
            win_ctx.backend.resize(width, height);
            // SAFETY: The native window has been successfully resized and its context made current
            // on this thread, fulfilling the contract for setting the renderer viewport dimensions.
            unsafe {
                let _ = win_ctx.renderer.make_current();
                win_ctx.renderer.set_size(width, height, dpi);
            }
        }
        Ok(())
    }

    fn add_display(&mut self, mut options: LooperOptions) -> Result<(), Error> {
        let display_id = options.display_id.unwrap_or(DisplayId::new(0));
        if self.windows.contains_key(&display_id) {
            return Err(Error::Msg(format!("Display {:?} already exists", display_id)));
        }

        let title = format!("HAR Display #{}", display_id);

        let force_backend = options.display_params.get("backend").map(|s| s.to_lowercase());
        let use_wayland = match force_backend.as_deref() {
            Some("wayland") => true,
            Some("x11") => false,
            _ => std::env::var_os("WAYLAND_DISPLAY").is_some(),
        };

        let is_gnome = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|s| s.to_lowercase().contains("gnome") || s.to_lowercase().contains("ubuntu"))
            .unwrap_or(false);

        if use_wayland && is_gnome {
            options.height += 32;
        }

        let backend: Box<dyn WindowBackend> = if use_wayland {
            match WaylandWindowBackend::new(options.width, options.height, &title) {
                Ok(b) => Box::new(b),
                Err(e) => {
                    if force_backend.as_deref() == Some("wayland") {
                        return Err(Error::Msg(format!(
                            "Forced Wayland initialization failed: {:?}",
                            e
                        )));
                    }
                    log::warn!("Wayland initialization failed ({:?}), falling back to X11", e);
                    Box::new(X11WindowBackend::new(options.width, options.height, &title)?)
                }
            }
        } else {
            Box::new(X11WindowBackend::new(options.width, options.height, &title)?)
        };

        let win_ctx_id = HarWindowContextId {
            backend: backend.backend_type(),
            surface: HarGlSurface::new(backend.display_handle(), backend.window_handle()),
            width: options.width,
            height: options.height,
        };

        let context_id = HarGlContextId::Window(win_ctx_id);
        log::info!("Creating HAR Window context with id: {:?}", context_id);
        let impeller_gl_context = ImpellerGLContext {
            context_manager: self.gl_context_manager.clone(),
            context_id: context_id.clone(),
        };

        // SAFETY: The native window surface has been initialized successfully, fulfilling the
        // contract to make the context current on the initial display thread.
        unsafe {
            let _ = impeller_gl_context.make_current();
        }

        let mut renderer = Box::new(
            ImpellerRenderer::new(impeller_gl_context)
                .map_err(|e| Error::Msg(format!("ImpellerRenderer creation failed: {:?}", e)))?,
        );

        self.renderer_factory.initialize_renderer(&mut *renderer)?;

        // SAFETY: The context has just been made current on this thread and the renderer
        // successfully instantiated, fulfilling the contract to set the initial viewport size.
        unsafe {
            renderer.set_size(options.width, options.height, options.dpi);
        }

        if let Some(rotation_str) = options.display_params.get("display_rotation") {
            let rotation = match rotation_str.as_str() {
                "CW0" => DisplayRotation::CW0,
                "CW90" => DisplayRotation::CW90,
                "CW180" => DisplayRotation::CW180,
                "CW270" => DisplayRotation::CW270,
                _ => DisplayRotation::CW0,
            };
            renderer.set_display_rotation(rotation);
        }

        let win_ctx = WindowContext {
            backend,
            context_id,
            renderer,
            display_id,
            width: options.width,
            height: options.height,
            interaction_helper: Default::default(),
        };

        self.windows.insert(display_id, win_ctx);
        log::info!("Created window for display {:?}", display_id);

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

    // # Safety: The EGL Display associated with the display's context must be
    // valid, or context creation would have failed.
    fn get_egl_display(&self, display_id: &DisplayId) -> Option<HarGlDisplay> {
        if let Some(win_ctx) = self.windows.get(display_id) {
            if let Ok(context) =
                self.gl_context_manager.borrow_mut().get_context(&win_ctx.context_id)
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
