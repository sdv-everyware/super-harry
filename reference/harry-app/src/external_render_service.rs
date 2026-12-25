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

use customizations::CustomizationProvider;
use gl::types::GLint;
use gl_helpers::gl_content::GLContent;
use har_adas_viz::renderer::AdasVizRenderer;
use har_gl_context::external_render_context::HarExternalRenderContext;
use har_gl_context::get_gl_proc_address;
use har_gl_context::HarGlError;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_monitoring::har_performance_monitor::Renderer;
use har_monitoring::latency_tokens::resolution_token::ResolveLatencyToken;
use har_platform_api::error::Error;
use har_platform_api::looper::DisplayId;
use har_platform_api::looper::ExternalRendererMessage;
use har_platform_api::looper::HarGlDisplay;
use har_platform_api::looper::LooperMessage;
use harry::reducer::Actions;
use harry_app_core::state::actions::CustomActions;
use harry_app_core::ui::customizers::EGO_CAR_SCENE;
use std::collections::HashMap;
use std::sync::mpsc::channel;
use std::sync::mpsc::Sender;
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

/// This is only example application code, so calls
/// to `glCheckError` are enabled even for release builds.
/// These are expensive, so in production it's best to disable them.
///
/// # Safety
///
/// A valid GL context must be current on the calling thread.
#[inline(always)]
pub unsafe fn gl_check_error() -> Result<(), Error> {
    // SAFETY: The caller of `gl_check_error` has ensured that a valid GL context
    // is current on the calling thread.
    let e = unsafe { gl::GetError() };
    if e != gl::NO_ERROR {
        log::error!("GL error: {:?}", e);
        Err(Error::Msg(format!("GL Error: {:?}", e)))
    } else {
        Ok(())
    }
}

const CONTEXT_ID: &str = "Ego Car Renderer";

struct Scene {
    tag: String,
    is_visible: HashMap<DisplayId, bool>,
    context_width: u32,
    context_height: u32,
    viewport_width: u32,
    viewport_height: u32,
    content: Box<har_adas_viz::renderer::AdasVizRenderer>,
    frame_token: Option<ResolveLatencyToken>,
}

impl Scene {
    pub fn add_to_context(&self, context: &mut HarExternalRenderContext) -> Result<(), HarGlError> {
        // SAFETY: This method is only called from the external render service thread, which
        // never makes any context other than the external render context current.
        unsafe { context.add_scene(self.tag.clone(), self.context_width, self.context_height) }
    }

    pub fn register_with_looper(&self, tx: &Sender<LooperMessage>) -> Result<(), Error> {
        let message =
            LooperMessage::RegisterExternalScene(CONTEXT_ID.to_string(), self.tag.clone());
        tx.send(message)?;
        Ok(())
    }

    pub fn set_frame_token(&mut self, token: Option<ResolveLatencyToken>) {
        self.frame_token = token;
    }

    pub fn take_frame_token(&mut self) -> Option<ResolveLatencyToken> {
        self.frame_token.take()
    }

    pub fn share_surface_with_renderer(
        &mut self,
        context: &mut HarExternalRenderContext,
        tx: &Sender<LooperMessage>,
    ) -> Result<(), Error> {
        // Get the render buffer in a form in which it can be shared between GL contexts.
        // and send it to the Looper.
        // It's up to the application renderer how it handles incoming images.
        if let Some(external_image) = context.present_surface(&self.tag) {
            log::trace!("sending external image to renderer loop.");
            // Target the external image to the context that rendered it. This
            // will direct the image to the correct display(s).
            tx.send(LooperMessage::Render(
                CONTEXT_ID.to_string(),
                Box::new(external_image),
                false,
            ))?;
        } else {
            log::debug!("Failed to fetch external image for presentation");
        };
        Ok(())
    }

    pub fn swap_buffers(&self, context: &mut HarExternalRenderContext) -> Result<(), Error> {
        let mut surface_retries = 0;

        // SAFETY: This method is only called from the external render service thread,
        // which never makes any context other than the external render context current.
        unsafe {
            context
                .check_for_returned_surfaces(&self.tag)
                .map_err(|e| Error::Msg(e.to_string()))?;

            while !context.rotate_surfaces(&self.tag).map_err(|e| Error::Msg(e.to_string()))? {
                log::trace!("Failed to get a render surface, waiting...");
                surface_retries += 1;

                // For about the duration of a frame at most (assuming 60fps).
                context
                    .wait_for_returned_surface(&self.tag, Duration::from_millis(16))
                    .map_err(|e| Error::Msg(e.to_string()))?;
            }
        }

        if surface_retries > 0 {
            log::debug!(
                "Retried {} times to get a surface for scene {}",
                surface_retries,
                self.tag,
            );
        }

        Ok(())
    }
}

impl Scene {
    fn set_visible(&mut self, display: &DisplayId, visible: bool) {
        self.is_visible.insert(*display, visible);
    }

    fn is_on_screen(&self) -> bool {
        self.is_visible.values().any(|visible| *visible)
    }
}

/// Follows a scene that came on a display or left it, and tells the reducer about the ego car: it
/// asks for the frames of the car's scene only while that is on the screen.
fn set_scene_visible(
    scenes: &mut [Scene],
    actions_tx: &Sender<Actions<CustomActions>>,
    tag: &str,
    display: &DisplayId,
    visible: bool,
    (width, height): (u32, u32),
) {
    log::info!("External renderer scene '{}' display: {}, visible: {}", tag, display, visible);

    // If the incoming visibility corresponds to the tag we run we must handle the surface
    // readiness for that context.
    for scene in scenes.iter_mut().filter(|scene| scene.tag == tag) {
        let was_on_screen = scene.is_on_screen();
        scene.set_visible(display, visible);
        if visible {
            scene.viewport_width = width;
            scene.viewport_height = height;
        }
        let on_screen = scene.is_on_screen();
        if tag == EGO_CAR_SCENE && on_screen != was_on_screen {
            let action = Actions::CustomAction(CustomActions::EgoCarOnScreen(on_screen));
            if let Err(e) = actions_tx.send(action) {
                log::error!("Failed to tell the reducer that the ego car is visible: {:?}", e);
            }
        }
    }
}

/// Start an offscreen rendering process with a dedicated GL context.
/// The results of each render will be passed to the Looper via LooperMessage::Render(x) messages,
/// that's why this render process needs a channel to send messages.
///
/// # Safety
///
/// If provided, the `display_ptr` must contain a valid EGLDisplay pointer.
pub unsafe fn start<PerformanceMonitor: 'static + HarPerformanceMonitor>(
    display_ptr: Option<HarGlDisplay>,
    looper_tx: Sender<LooperMessage>,
    performance_monitor: PerformanceMonitor,
    resource_path: String,
    external_scenes: Vec<harry_app_core::configuration::ExternalSceneConfig>,
    actions_tx: Sender<Actions<CustomActions>>,
    adas_rx: Option<
        std::sync::mpsc::Receiver<harry_app_core::state::side_effects::CustomSideEffects>,
    >,
) -> Result<JoinHandle<Result<(), Error>>, Error> {
    let offscreen_render_handle = thread::spawn(move || -> Result<(), Error> {
        log::trace!("External application render process started.");

        let mut offscreen_render_context = match display_ptr {
            Some(display_ptr) => {
                // SAFETY: The safety contract of `start` guarantees that `display_ptr` contains a valid EGLDisplay pointer.
                unsafe {
                    HarExternalRenderContext::init_from_display_ptr(
                        CONTEXT_ID.to_string(),
                        display_ptr.as_ptr(),
                    )
                }
            }
            None => HarExternalRenderContext::init(CONTEXT_ID.to_string(), None),
        }
        .map_err(|e| Error::Msg(format!("{:?}", e)))?;

        let resolver = |name: &str| -> *const std::ffi::c_void { get_gl_proc_address(name) };
        gl::load_with(resolver);

        let display_1_id = DisplayId::new(1);
        let display_2_id = DisplayId::new(2);

        let mut scenes = Vec::new();
        for config in external_scenes {
            scenes.push(Scene {
                tag: config.id,
                is_visible: HashMap::from_iter([(display_1_id, false), (display_2_id, false)]),
                content: Box::new(
                    // SAFETY: The asset resource path is guaranteed to be valid by the system environment setup.
                    unsafe { AdasVizRenderer::init(format!("{resource_path}/run/road_scene")) }
                        .map_err(|e| {
                            log::error!("Failed to create Adas Viz scene: {:?}", e);
                            Error::Msg(format!("GL Helpers Error: {:?}", e))
                        })?,
                ),
                context_width: config.width,
                context_height: config.height,
                viewport_width: config.width,
                viewport_height: config.height,
                frame_token: None,
            });
        }

        // Add the scenes to the external render context.
        for scene in &scenes {
            if let Err(e) = scene.add_to_context(&mut offscreen_render_context) {
                log::error!("Failed to add external scene '{}' to context: {:?}", scene.tag, e);
            }
        }

        // Register this service with the main loop on the display(s) that it will be servicing.
        // Note that this context can register for multiple displays, provided that it is able to
        // render to all displays in question and that EGLImages can be shared between them.
        let (sync_tx, sync_rx) = channel();
        let register_message = LooperMessage::RegisterExternalRenderer(
            vec![display_1_id, display_2_id],
            CONTEXT_ID.to_string(),
            sync_tx,
        );
        if let Err(e) = looper_tx.send(register_message) {
            log::error!("Failed to register external render service: {:?}", e);
        }

        // Register the scenes with the looper, so we can be notified when the scenes become
        // visible.
        for scene in &scenes {
            if let Err(e) = scene.register_with_looper(&looper_tx) {
                log::error!("Failed to register external scene '{}': {:?}", scene.tag, e);
            }
        }

        let (customizations_tx, customizations_rx) = channel::<Arc<dyn CustomizationProvider>>();
        if let Err(e) = actions_tx.send(Actions::RegisterExternalCustomizationReceiver(
            CONTEXT_ID.to_string(),
            customizations_tx,
        )) {
            log::error!("Failed to register external customizations receiver: {:?}", e);
            return Err(Error::Msg(format!(
                "Failed to register external customizations receiver: {:?}",
                e
            )));
        }

        let mut has_pending_render_start = false;
        'external_rendering_loop: loop {
            // Wait for RenderStart.
            if !has_pending_render_start {
                loop {
                    match sync_rx.recv() {
                        Ok(ExternalRendererMessage::RenderStart) => break,
                        Ok(ExternalRendererMessage::SceneVisible(
                            tag,
                            display,
                            visible,
                            width,
                            height,
                        )) => {
                            set_scene_visible(
                                &mut scenes,
                                &actions_tx,
                                &tag,
                                &display,
                                visible,
                                (width, height),
                            );
                        }
                        Err(e) => {
                            log::error!("Failed to receive sync message: {:?}", e);
                            break 'external_rendering_loop;
                        }
                        _ => {}
                    }
                }
            }
            has_pending_render_start = false;

            for scene in &mut scenes {
                let performance_token = performance_monitor
                    .rendering_token(&Renderer::ExternalContext(scene.tag.to_string()))
                    .ok();
                scene.set_frame_token(performance_token);
                scene.content.animate();

                if scene.is_on_screen() {
                    // SAFETY: The GL context associated with `offscreen_render_context`
                    // is always current on this thread.
                    let make_current_result =
                        unsafe { offscreen_render_context.make_scene_current(&scene.tag) };
                    if let Err(e) = make_current_result {
                        log::error!(
                            "Failed to make external scene '{}' current: {:?}",
                            scene.tag,
                            e
                        );
                    }

                    // SAFETY: The external renderer's context is perpetually current, and
                    // we just bound the surface for the correct scene, so it's safe to render.
                    unsafe {
                        gl::Viewport(
                            0,
                            0,
                            scene.viewport_width as GLint,
                            scene.viewport_height as GLint,
                        );
                        gl_check_error()?;

                        scene.content.render(scene.viewport_width, scene.viewport_height);
                        gl_check_error()?;

                        gl::Finish();
                        gl_check_error()?;
                    }

                    scene.swap_buffers(&mut offscreen_render_context)?;

                    if let Err(e) =
                        scene.share_surface_with_renderer(&mut offscreen_render_context, &looper_tx)
                    {
                        log::error!("Failed to send external image to renderer loop: {:?}", e);
                        break 'external_rendering_loop;
                    }
                }

                if let Some(token) = scene.take_frame_token() {
                    token.resolve();
                }
            }

            // Flush any pending sync messages, in case we fall behind the main renderer.
            loop {
                match sync_rx.try_recv() {
                    Ok(ExternalRendererMessage::SceneVisible(
                        tag,
                        display,
                        visible,
                        width,
                        height,
                    )) => {
                        set_scene_visible(
                            &mut scenes,
                            &actions_tx,
                            &tag,
                            &display,
                            visible,
                            (width, height),
                        );
                    }
                    Ok(ExternalRendererMessage::RenderStart) => {
                        has_pending_render_start = true;
                    }
                    Ok(_) => {
                        // Ignore all other sync messages.
                    }
                    Err(TryRecvError::Empty) => {
                        // No more messages, continue rendering.
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        // The looper has disconnected, stop rendering.
                        break 'external_rendering_loop;
                    }
                }
            }

            // Process any incoming customizations. We only care about the latest one, so we can
            // drain the channel.
            let mut latest_customizations = None;
            loop {
                match customizations_rx.try_recv() {
                    Ok(customizations) => {
                        latest_customizations = Some(customizations);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => break 'external_rendering_loop,
                }
            }
            if let Some(customizations) = latest_customizations {
                log::trace!("Received new customizations from reducer: {:?}", customizations);
                // Here is where the specific external renderer would apply the customizations.
            }

            if let Some(ref rx) = adas_rx {
                use harry_app_core::state::side_effects::CustomSideEffects;
                let mut latest_objects = None;
                let mut latest_splines = None;
                let mut latest_surfaces = None;
                let mut latest_system_state = None;
                let mut latest_parking_sensors = None;
                let mut latest_ego_state = None;
                loop {
                    match rx.try_recv() {
                        Ok(CustomSideEffects::UpdateAdasObjects(objects)) => {
                            latest_objects = Some(objects)
                        }
                        Ok(CustomSideEffects::UpdateAdasSplines(splines)) => {
                            latest_splines = Some(splines)
                        }
                        Ok(CustomSideEffects::UpdateAdasLaneSurfaces(surfaces)) => {
                            latest_surfaces = Some(surfaces)
                        }
                        Ok(CustomSideEffects::UpdateAdasSystemState(state)) => {
                            latest_system_state = Some(state)
                        }
                        Ok(CustomSideEffects::UpdateAdasParkingSensors(front, rear)) => {
                            latest_parking_sensors = Some((front, rear))
                        }
                        Ok(CustomSideEffects::UpdateEgoState(payload)) => {
                            latest_ego_state = Some(payload)
                        }
                        Ok(_) => {}
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => break 'external_rendering_loop,
                    }
                }
                if let Some(payload) = latest_ego_state {
                    log::trace!(
                        "Received latest EgoState: speed {}, gear {}",
                        payload.speed,
                        payload.gear
                    );
                    for scene in &mut scenes {
                        scene.content.update_ego_state(
                            payload.speed,
                            &payload.gear,
                            payload.open_doors,
                            payload.open_trunk,
                        );
                    }
                }
                if let Some(objects) = latest_objects {
                    log::trace!("Received latest AdasObjects: {} items", objects.len());
                    for scene in &mut scenes {
                        scene.content.update_adas_objects(objects.clone());
                    }
                }
                if let Some(splines) = latest_splines {
                    log::trace!("Received latest AdasSplines: {} items", splines.len());
                    for scene in &mut scenes {
                        scene.content.update_adas_splines(splines.clone());
                    }
                }
                if let Some(surfaces) = latest_surfaces {
                    log::trace!("Received latest AdasLaneSurfaces: {} items", surfaces.len());
                    for scene in &mut scenes {
                        scene.content.update_adas_surfaces(surfaces.clone());
                    }
                }
                if let Some(state) = latest_system_state {
                    log::trace!("Received latest AdasSystemState");
                    for scene in &mut scenes {
                        scene.content.update_adas_system_state(state.clone());
                    }
                }
                if let Some((front, rear)) = latest_parking_sensors {
                    log::trace!("Received latest AdasParkingSensors");
                    for scene in &mut scenes {
                        scene.content.update_adas_parking_sensors(front.clone(), rear.clone());
                    }
                }
            }
        }

        log::info!("Terminated rendering loop");

        Ok(())
    });
    Ok(offscreen_render_handle)
}
