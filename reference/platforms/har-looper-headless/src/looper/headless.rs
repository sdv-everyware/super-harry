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

#[cfg(not(feature = "headless"))]
compile_error!("This is implementation is for the headless feature only.");

use display_list::DisplayList;
use display_list::DisplayListAppearance;
use external_image::ExternalImage;
use har_gl_context::DefaultHarGlContextFactory;
use har_gl_context::HarGlContextId;
use har_gl_context::HarGlContextManager;
use har_platform_api::error::Error;
use har_platform_api::graphics::DisplayRotation;
use har_platform_api::graphics::GlContextFactory;
use har_platform_api::graphics::HarSurfacelessContextId;
use har_platform_api::graphics::{GLContext, GLContextError};
use har_platform_api::graphics::{Renderer, TakeScreenshot};
use har_platform_api::looper::observer::{RenderObserver, SimpleRenderObserver};
use har_platform_api::looper::{
    load_resources_from_doc, DisplayId, ExternalRenderer, ExternalRendererMessage, ExternalScene,
    HarGlDisplay, Looper, LooperMessage, LooperOptions, RenderToken, RendererHelper, Screenshot,
    TickOutput, UiEventListener, ViewDescriptor, ViewDescriptors,
};
use impeller_renderer::ImpellerRenderer;
use log::{error, info, warn};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

const DEFAULT_DPI: f32 = 160.0;

fn parse_display_rotation(s: &str) -> Result<DisplayRotation, Error> {
    match s {
        "CW0" => Ok(DisplayRotation::CW0),
        "CW90" => Ok(DisplayRotation::CW90),
        "CW180" => Ok(DisplayRotation::CW180),
        "CW270" => Ok(DisplayRotation::CW270),
        _ => Err(Error::Msg(format!("Invalid DisplayRotation: {}", s))),
    }
}

struct ImpellerGLContext {
    context_manager: Rc<RefCell<HarGlContextManager>>,
    context_id: har_gl_context::HarGlContextId,
}

// Impeller needs a GLContext trait implementation.
// SAFETY: See individual method documentation for implementation safety notes.
unsafe impl GLContext for ImpellerGLContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL
    // library function, or null.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        har_gl_context::get_gl_proc_address(name)
    }

    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        let mut manager = self.context_manager.borrow_mut();
        let context = manager.get_context(&self.context_id).map_err(|err| {
            GLContextError::Other(format!("Failed to find context for make_current {:?}", err))
        })?;
        // SAFETY: The context is guaranteed to be valid because it is successfully
        // retrieved from the context_manager and the caller ensures that the
        // context is not already current on another thread.
        unsafe { context.make_current() }.map_err(|err| {
            GLContextError::Other(format!("Unable to make GL context current {:?}", err))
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
        // SAFETY: The context manager guarantees that the context is valid,
        // and the caller ensures that it is current on the thread.
        unsafe { context.swap_buffers() }
    }

    // SAFETY: The EGL Display associated with the display's context must be
    // valid, or context creation would have failed.
    fn get_egl_display(&self) -> Option<HarGlDisplay> {
        match self.context_manager.borrow_mut().get_context(&self.context_id) {
            Ok(context) => context.get_egl_display(),
            Err(_) => None,
        }
    }
}

/// A looper implementation for headless Android.
pub struct LooperImpl<FactoryType: RendererHelper> {
    display_contexts: HashMap<DisplayId, DisplayContext>,
    renderer_factory: FactoryType,
    event_handler: Option<Box<dyn UiEventListener>>,
    gl_context_factory: Arc<DefaultHarGlContextFactory>,
    gl_context_manager: Rc<RefCell<HarGlContextManager>>,
    /// Optional observer for render events.
    pub observer: Option<SimpleRenderObserver>,
    external_context_to_display_ids: HashMap<String, Vec<DisplayId>>,
    last_view_descriptors: Option<ViewDescriptors>,
    render_complete_callback: Box<dyn Fn(RenderToken) + 'static>,
}

// DisplayContext only enforces the Renderer trait.
// Only the headless looper needs to take screenshots, so
// We define a combined trait so we may use TakeScreenshot impl
// Without adding the screenshot methods to the Renderer trait.
trait ScreenshotRenderer: Renderer + TakeScreenshot {}
impl<T: Renderer + TakeScreenshot> ScreenshotRenderer for T {}

struct DisplayContext {
    display_id: DisplayId,
    renderer: Box<dyn ScreenshotRenderer>,
    context_id: HarGlContextId,
    /// Map of external renderers registered with this display by context id.
    external_renderers: HashMap<String, ExternalRenderer>,

    /// List of externally rendered scenes registered with this display.
    external_scenes: Vec<ExternalScene>,
}

impl DisplayContext {
    /// Present rendered frame
    ///
    /// # Safety
    ///
    /// The OpenGL context associated with this DisplayContext must be made current
    /// on the calling thread before this function is invoked.
    pub(crate) unsafe fn render(
        &mut self,
        display_id: DisplayId,
        display_list: &DisplayList,
        observer: &Option<SimpleRenderObserver>,
    ) {
        // SAFETY: The safety contract of this function guarantees that the renderer's
        // context is current on this thread.
        unsafe {
            let _ = &mut (*self.renderer).render(display_list);
        }

        if let Some(out) = &observer {
            let data =
                SimpleRenderObserver::extract_data(display_id, &mut *self.renderer, display_list);
            let _ = out.sender().send(data);
        }
    }

    /// # Safety
    ///
    /// The caller must ensure that no other thread attempts to access this `DisplayContext`'s
    /// underlying OpenGL context while it is being made current and used on the calling
    /// thread. OpenGL contexts have thread affinity.
    pub(crate) unsafe fn make_current(&mut self) -> Result<(), Error> {
        // SAFETY: Context is guaranteed to be valid.
        unsafe { (*self.renderer).make_current() }
    }

    fn update_ext_scene_visibility(&mut self, view: &ViewDescriptor) {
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
            if let Some(renderer) = self.external_renderers.get(&scene.context_id) {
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
                                scene.tag.to_string(),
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
                            scene.tag.to_string(),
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
}

#[allow(clippy::arc_with_non_send_sync)]
// A looper implementation for headless Android.
//
// SAFETY: This is not Send or Sync, and is only intended to be used in a single-threaded
// context.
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
            last_view_descriptors: None,
            render_complete_callback: Box::new(on_frame_complete_callback),
        };
        looper.add_display(options)?;

        Ok(looper)
    }

    // Run the looper synchronously for a single loop.
    fn tick(&mut self, looper_message: LooperMessage) -> Result<TickOutput, Error> {
        match looper_message {
            LooperMessage::Render(context_id, external_image, _force_redraw) => {
                // Get the list of displays that may be affected by this render. We can figure
                // this out based on which displays the image's render context registered for.
                let Some(display_ids) = self.external_context_to_display_ids.get(&context_id)
                else {
                    log::error!(
                        "Failed render external image '{}', external context '{}' not registered",
                        external_image.tag(),
                        &context_id
                    );
                    return Ok(TickOutput { screenshots: None });
                };

                // Put the external image in a reference counter and distribute it to the
                // renderers on each registered display.
                let external_image: Arc<dyn ExternalImage> = external_image.into();
                for id in display_ids {
                    let Some(display_context) = self.display_contexts.get_mut(id) else {
                        log::error!(
                            "Failed render external image '{}', display '{}' not found",
                            external_image.tag(),
                            &context_id
                        );
                        return Ok(TickOutput { screenshots: None });
                    };
                    if let Err(e) =
                        (*display_context.renderer).load_external_image(external_image.clone())
                    {
                        error!("Impeller failure to load external image: via error: {:?}", e);
                    }
                }
                Ok(TickOutput { screenshots: None })
            }
            LooperMessage::RequestRedraw(_target) => Ok(TickOutput { screenshots: None }),
            LooperMessage::RegisterExternalRenderer(displays, context_id, sender) => {
                // Register the new external render context on each display in the displays
                // list.
                for display_id in &displays {
                    if let Some(display_context) = self.display_contexts.get_mut(display_id) {
                        log::info!("Registering external renderer '{}'", context_id);
                        let renderer = ExternalRenderer {
                            displays: displays.clone(),
                            context_id: context_id.clone(),
                            message_port: sender.clone(),
                        };
                        display_context.external_renderers.insert(context_id.clone(), renderer);
                    }
                }

                // Remember which displays this context registered for.
                self.external_context_to_display_ids.insert(context_id, displays.clone());
                Ok(TickOutput { screenshots: None })
            }
            LooperMessage::RegisterExternalScene(context_id, tag) => {
                // Get the list of displays that this scene's context has registered for.
                let Some(display_ids) = self.external_context_to_display_ids.get(&context_id)
                else {
                    log::error!(
                                            "Failed to register external scene '{}', external context '{}' not registered",
                                            tag,
                                            &context_id
                                        );
                    return Ok(TickOutput { screenshots: None });
                };

                // Register the new scene on each display.
                for id in display_ids {
                    let Some(display_context) = self.display_contexts.get_mut(id) else {
                        log::error!(
                                                    "Failed to register external scene '{}' on display {} context not found",
                                                    tag,
                                                    id
                                                );
                        continue;
                    };
                    log::info!("Registering external scene '{}' on display {:?}", tag, id);
                    let scene = ExternalScene {
                        context_id: context_id.clone(),
                        scene_visible: false,
                        tag: tag.clone(),
                        width: 0,
                        height: 0,
                    };
                    display_context.external_scenes.push(scene);
                }
                Ok(TickOutput { screenshots: None })
            }
            LooperMessage::Clear(display_ids) => {
                for id in display_ids {
                    if let Some(display_context) = self.display_contexts.get_mut(&id) {
                        // SAFETY:
                        // 1. The looper runs entirely on a single thread, ensuring no other
                        //    thread is using this OpenGL context concurrently when calling
                        //    `make_current`.
                        // 2. We verify `make_current` succeeds (via `?`) before calling
                        //    `clear`, ensuring the context is current on the calling thread
                        //    when clearing.
                        unsafe {
                            display_context.make_current()?;
                            display_context.renderer.clear()?;
                        }
                    }
                }
                if let Some(last) = self.last_view_descriptors.take() {
                    let token = last.into_render_token();
                    (self.render_complete_callback)(token);
                }
                Ok(TickOutput { screenshots: None })
            }
            LooperMessage::ResourceManagerMessage(message) => {
                log::trace!("Received ResourceManagerMessage {:?}", message);
                for window_context in self.display_contexts.values_mut() {
                    window_context.renderer.handle_resource_manager_message(message.clone());
                }
                Ok(TickOutput { screenshots: None })
            }
            LooperMessage::UpdateDisplaySize(display_id, dpi, size) => {
                if let Err(err) =
                    self.update_size(display_id, dpi, size.width as u32, size.height as u32)
                {
                    warn!(
                        "Failed to update size of display={:?}, dpi: {:?}, size: {:?}: Err: {:?}",
                        display_id, dpi, size, err
                    );
                }
                Ok(TickOutput { screenshots: None })
            }
            _ => {
                let new_image_available =
                    matches!(looper_message, LooperMessage::DisplayListAndCamera { .. });
                let (view_descriptors, doc, image_keys) = match looper_message {
                    LooperMessage::DocumentAndDisplayList(doc, dl, image_keys) => {
                        (Some(dl), Some(doc), Some(image_keys))
                    }
                    LooperMessage::DisplayListAndCamera(dl) => (Some(dl), None, None),
                    LooperMessage::DisplayList(dl) => (Some(dl), None, None),
                    _ => {
                        let (dl, doc) = looper_message.extract_view_descriptor();
                        (dl, doc, None)
                    }
                };
                let mut tick_output = TickOutput::default();

                if let Some(views) = view_descriptors {
                    let render_result = (|| -> Result<(), Error> {
                        for view_descriptor in views.views() {
                            let display_context =
                                self.display_contexts.get_mut(&view_descriptor.display_id);
                            if let Some(display_context) = display_context {
                                if doc.is_some() || new_image_available {
                                    // SAFETY: This context is private and only used by the
                                    // looper thread, so it's safe to make its GL context
                                    // current.
                                    unsafe {
                                        display_context.make_current()?;
                                    }

                                    if let (Some(doc), Some(image_keys)) =
                                        (doc.as_ref(), image_keys.as_ref())
                                    {
                                        let keys =
                                            image_keys.get(&view_descriptor.display_id).cloned();
                                        self.renderer_factory
                                            .clear_fonts(&mut *display_context.renderer)?;
                                        display_context
                                            .renderer
                                            .load_images(doc, keys)
                                            .expect("Cannot load images from the document");
                                        if let Err(e) = self
                                            .renderer_factory
                                            .load_deferred_fonts(&mut *display_context.renderer)
                                        {
                                            log::error!("Failed to load deferred fonts: {:?}", e);
                                        }
                                    } else if let Some(ref doc) = doc {
                                        log::info!("Got new document, but image_key missing!");
                                        self.renderer_factory
                                            .clear_fonts(&mut *display_context.renderer)?;
                                        load_resources_from_doc(
                                            &mut *display_context.renderer,
                                            doc,
                                        )
                                        .expect("Cannot load images from the document.");
                                        if let Err(e) = self
                                            .renderer_factory
                                            .load_deferred_fonts(&mut *display_context.renderer)
                                        {
                                            log::error!("Failed to load deferred fonts: {:?}", e);
                                        }
                                    }

                                    // See if we need to load an updated image into the renderer.
                                    if new_image_available {
                                        // SAFETY: We just make the context current above,
                                        // so it's safe to load images.
                                        unsafe {
                                            display_context.renderer.load_additional_images(
                                                &view_descriptor.display_list,
                                            )?;
                                        }
                                    }
                                }

                                // Update visibility of external renderers based on the
                                // contents of the new display list.
                                display_context.update_ext_scene_visibility(view_descriptor);

                                for renderer in display_context.external_renderers.values() {
                                    renderer
                                        .message_port
                                        .send(ExternalRendererMessage::RenderStart)
                                        .expect("Failed to send message to external renderer");
                                }

                                // SAFETY: Rendering requires the GL context to be current. We have
                                // made the context current earlier in this same code block, on the
                                // same thread, and have not yielded control. Therefore, the
                                // context is guaranteed to be current here.
                                unsafe {
                                    // Render the display list
                                    display_context.render(
                                        view_descriptor.display_id,
                                        &view_descriptor.display_list,
                                        &self.observer,
                                    );
                                }

                                for renderer in display_context.external_renderers.values() {
                                    renderer
                                        .message_port
                                        .send(ExternalRendererMessage::SwapComplete)
                                        .expect("Failed to send message to external renderer");
                                }

                                // This will only be exercised if screenshots are enabled for the
                                // looper. This is only the case for
                                // headless, tooling and debug code.
                                if let Ok(screenshot) = display_context.renderer.screenshot() {
                                    tick_output.add_screenshot(Screenshot {
                                        display_id: view_descriptor.display_id,
                                        width: screenshot.width as u32,
                                        height: screenshot.height as u32,
                                        data: screenshot.bytes,
                                    });
                                }
                            }
                        }
                        Ok(())
                    })();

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
                Ok(tick_output)
            }
        }
    }

    fn start(mut self, looper_rx: Receiver<LooperMessage>) -> Result<(), Error> {
        // Only render the last received frame in case of a backpressure.
        for looper_message in looper_rx {
            if let LooperMessage::Exit = looper_message {
                info!("Exit request received. Stopping the looper.");
                if let Some(last) = self.last_view_descriptors.take() {
                    let token = last.into_render_token();
                    (self.render_complete_callback)(token);
                }
                return Ok(());
            }
            if let LooperMessage::AddDisplay(options, response_sender) = looper_message {
                info!("AddDisplay request received. Initializing new display.");
                let result = self.add_display(*options);
                if let Err(ref e) = result {
                    log::error!("Failed to add display: {:?}", e);
                }
                let _ = response_sender.send(result);
                continue;
            }
            let _ = self.tick(looper_message)?;
        }

        Ok(())
    }

    // Update the dimensions and DPI of the renderer
    fn update_size(
        &mut self,
        display_id: DisplayId,
        dpi: f32,
        width: u32,
        height: u32,
    ) -> Result<(), Error> {
        if let Some(display_context) = self.display_contexts.get_mut(&display_id) {
            // SAFETY: This context is private and only used by the looper thread,
            // so it's safe to make its GL context current. We need to make it current
            // in order to update the size of the rendering surface.
            unsafe {
                display_context.make_current()?;
                display_context.renderer.set_size(width, height, dpi);
            }
        }
        Ok(())
    }

    fn add_display(&mut self, options: LooperOptions) -> Result<(), Error> {
        let display_id = options.display_id.expect("Display id is not specified");

        let dpi = options.dpi;
        let scale = dpi / DEFAULT_DPI;

        let width = options.width;
        let height = options.height;

        let scaled_width = (width as f32 * scale) as u32;
        let scaled_height = (height as f32 * scale) as u32;

        let context_id = HarGlContextId::Surfaceless(HarSurfacelessContextId {
            unique_id: Some(display_id.to_string()),
            width: scaled_width,
            height: scaled_height,
        });

        // Eagerly initialize the context.
        self.gl_context_manager
            .borrow_mut()
            .get_context(&context_id)
            .map_err(|e| Error::Msg(format!("Error getting GL context: {:?}", e)))?;

        let impeller_gl_context = ImpellerGLContext {
            context_manager: self.gl_context_manager.clone(),
            context_id: context_id.clone(),
        };

        let renderer: Box<ImpellerRenderer> = Box::new(
            ImpellerRenderer::new(impeller_gl_context)
                .map_err(|e| Error::Msg(format!("ImpellerRenderer creation failed: {:?}", e)))?,
        );

        // Add the created display to our list FIRST, so subsequent failures will
        // clean up the context correctly.
        let display_context = DisplayContext {
            display_id,
            renderer,
            context_id,
            external_renderers: HashMap::new(),
            external_scenes: vec![],
        };

        info!(
            "Created display #{} for display requested id: {}",
            display_id,
            options
                .display_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| { "no-display-id".to_string() })
        );

        // Error if this display ID already exists.
        if self.display_contexts.contains_key(&display_id) {
            return Err(Error::Msg(format!("Display ID {} already exists.", display_id)));
        }
        self.display_contexts.insert(display_id, display_context);

        let display_context = self
            .display_contexts
            .get_mut(&display_id)
            .expect("Failed to fetch newly created display context.");
        let renderer = &mut *display_context.renderer;

        // Now that we've added the display to our lookup, we can initialize the renderer.
        self.renderer_factory.initialize_renderer(renderer)?;

        // SAFETY: The renderer context was just created and is current, so
        // it's safe to set the size of the rendering surface.
        unsafe {
            renderer.set_size(width, height, dpi);
        }

        if let Some(rotation) = options.display_params.get("display_rotation") {
            let rotation = parse_display_rotation(rotation)?;
            renderer.set_display_rotation(rotation);
        }
        renderer.set_screenshots(options.take_screenshots);

        Ok(())
    }

    fn set_ui_event_listener<EventHandlerType: 'static + UiEventListener>(
        &mut self,
        event_handler: EventHandlerType,
    ) -> Result<(), Error> {
        self.event_handler = Some(Box::new(event_handler));
        warn!("Headless looper does not support all user input events.");
        Ok(())
    }

    fn set_observer(&mut self, observer: SimpleRenderObserver) {
        self.observer = Some(observer);
    }

    // SAFETY: The EGL Display associated with the display's context must be
    // valid, or context creation would have failed.
    fn get_egl_display(&self, display_id: &DisplayId) -> Option<HarGlDisplay> {
        if let Some(context) = self.display_contexts.get(display_id) {
            if let Ok(gl_context) =
                self.gl_context_manager.borrow_mut().get_context(&context.context_id)
            {
                return gl_context.get_egl_display();
            }
        }
        None
    }

    fn get_context_factory(&self) -> Option<Arc<dyn GlContextFactory>> {
        Some(self.gl_context_factory.clone())
    }
}

/// Track an open gl version
#[derive(Clone, Copy)]
pub struct GLVersion {
    /// Major version.
    pub major: u8,
    /// Minor version.
    pub minor: u8,
}

/// Enum to notify application code of current OpenGL API
/// This is primarily to prevent internal crates from leaking
/// their own implementations into application code.
#[derive(Clone, Copy)]
pub enum GLApi {
    /// The OpenGL API.
    OpenGL {
        /// The version of the OpenGL API.
        version: GLVersion,
    },
    /// The OpenGL ES API.
    OpenGLES {
        /// The version of the OpenGL ES API.
        version: GLVersion,
    },
}

// &https://gitlab.com/vehicle.software/rcomp/-/blob/master/crates/vsw-toolkit/src/toolkit/platform.rs
impl GLApi {
    /// Current supported OpenGL API with version
    pub const GL: GLApi = GLApi::OpenGL { version: GLVersion { major: 3, minor: 3 } };
    /// Current supported OpenGLES API with version
    pub const GLES: GLApi = GLApi::OpenGLES { version: GLVersion { major: 3, minor: 0 } };
    /// Convenience function to unpack the supported opengl api version.
    /// This only really obviates having to introduce similar match statements
    /// throughout code.
    pub fn unpack_api_version(api: &GLApi) -> (u8, u8) {
        match api {
            GLApi::OpenGL { version } => (version.major, version.minor),
            GLApi::OpenGLES { version } => (version.major, version.minor),
        }
    }

    /// Convenience function to unpack only the gl major, minor versions.
    pub fn get_gl_version() -> (u8, u8) {
        GLApi::unpack_api_version(&GLApi::GL)
    }

    /// Convenience function to unpack only the gles major, minor versions.
    pub fn get_gles_version() -> (u8, u8) {
        GLApi::unpack_api_version(&GLApi::GLES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time;
    // A helper function for test setup
    pub fn instantiate_looper<T>(helper: T) -> Result<LooperImpl<T>, Error>
    where
        T: RendererHelper + 'static,
    {
        let options = LooperOptions {
            display_id: Some(DisplayId::new(0)),
            display_params: HashMap::new(),
            width: 1920u32,
            height: 720u32,
            dpi: 160.0,
            root_node_id: "#root".to_string(),
            take_screenshots: false,
            driverui_health_node_id: "#android/encoded-data".to_string(),
        };
        println!("instantiate_looper: calling LooperImpl::new()");
        LooperImpl::new(options, helper, |_| {})
    }
    // TODO: b/322809671 - Update CI docker to run tests.
    #[ignore]
    #[test]
    fn looper_instantiation() {
        // the renderer helper generally loads resources at startup.
        // Here we just say "ok".
        struct RendererHelperImpl {}
        impl RendererHelper for RendererHelperImpl {
            fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
                Ok(())
            }
        }
        assert!(instantiate_looper(RendererHelperImpl {}).is_ok());
        // window buildup and teardown can be slow, so I'm waiting here as a precaution.
        thread::sleep(time::Duration::from_secs(2));
    }

    #[test]
    fn looper_initialization_error() {
        struct RendererHelperError {}
        impl RendererHelper for RendererHelperError {
            fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
                Err(Error::Msg(
                    "The looper failed initialization due to a helper (asset load) error.".into(),
                ))
            }
        }
        println!("looper_initialization_error test: instantiating looper..");
        assert!(instantiate_looper(RendererHelperError {}).is_err());
        thread::sleep(time::Duration::from_secs(1));
    }

    #[test]
    fn looper_multidisplay_add_display() {
        struct RendererHelperImpl {}
        impl RendererHelper for RendererHelperImpl {
            fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
                Ok(())
            }
        }

        let mut looper =
            instantiate_looper(RendererHelperImpl {}).expect("Failed to instantiate looper.");

        // Let's make our and the window's life easy.
        thread::sleep(time::Duration::from_secs(1));
        // Add another display
        let display_1_options = LooperOptions {
            display_id: Some(DisplayId::new(1)),
            display_params: HashMap::new(),
            width: 720u32,
            height: 480u32,
            dpi: 160.0,
            root_node_id: "#root1".to_string(),
            take_screenshots: false,
            driverui_health_node_id: "#android/encoded-data".to_string(),
        };
        assert!(looper.add_display(display_1_options).is_ok());
        thread::sleep(time::Duration::from_secs(2));
    }

    #[test]
    fn looper_multidisplay_conflicting_display_ids() {
        struct RendererHelperImpl {}
        impl RendererHelper for RendererHelperImpl {
            fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
                Ok(())
            }
        }
        let mut looper =
            instantiate_looper(RendererHelperImpl {}).expect("Failed to instantiate looper.");
        // Let's make our and the window's life easy.
        thread::sleep(time::Duration::from_secs(1));
        // Add another display
        let display_1_options = LooperOptions {
            display_id: Some(DisplayId::new(0)),
            display_params: HashMap::new(),
            width: 720u32,
            height: 480u32,
            dpi: 160.0,
            root_node_id: "#root1".to_string(),
            take_screenshots: false,
            driverui_health_node_id: "#android/encoded-data".to_string(),
        };

        // this should fail.
        assert!(looper.add_display(display_1_options).is_err());
    }

    #[test]
    fn run_loop() {
        struct RendererHelperImpl {}
        impl RendererHelper for RendererHelperImpl {
            fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
                Ok(())
            }
        }
        let looper =
            instantiate_looper(RendererHelperImpl {}).expect("Failed to instantiate looper.");
        let (looper_tx, looper_rx) = channel();
        let _ = thread::spawn(move || {
            // Move in the looper_tx so that it will go out of scope when this thread dies.
            let _looper_tx = looper_tx.to_owned();
            // Wait 4 seconds and then allow the `looper_tx` to go out of scope.

            for isecond in 0..4 {
                thread::sleep(time::Duration::from_secs(1));
                println!("Looper running second {} of 4", isecond);
            }
            println!("Looper tx channel going out of scope. This will cause the looper to exit.");
        });

        // This call will block forever, until the above `looper_tx` goes out of scope.
        let result = looper.start(looper_rx);
        assert!(result.is_ok());
        println!("Looper exited without error.");
    }
}
