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

#![allow(missing_docs)]

pub mod compiler_configuration;
pub mod compiler_data;
pub mod config_defaults;
pub mod safety_configuration;

use crate::compiler_configuration::CompilerAppOptions;
use crate::compiler_configuration::DisplayConfig;
use crate::compiler_configuration::DEFAULT_DPI;
use crate::compiler_data::compiler_data::{
    CompilationOutputOptions, CompilerResult, DesignRoot, SafetyCriticalElement,
};
use crate::compiler_data::compiler_output::CompilerResultProcessor;
use crate::compiler_data::compiler_state::State;
use crate::presentation::Presenter;
use crate::safety_configuration::{SafetyConfiguration, SafetyDocumentConfiguration};
use compiler_data::compiler_model::UiModel;
use config_defaults::DOCUMENTS_PATH;
use customizations::render_customizations::RenderCustomizations;
use dc_bundle::background::background::{Image, ScaleMode};
use har_platform_api::commlib::api::{DocumentSwitch, DocumentUpdate};
use har_platform_api::error::Error;
use har_platform_api::looper::observer::SimpleRenderObserver;
use har_platform_api::looper::observer::{FrameMetadata, FrameViewData};
use har_platform_api::looper::Looper;
use har_platform_api::looper::LooperOptions;
use har_platform_api::looper::{DisplayId, LooperMessage};
use har_platform_api::resource_manager::ResourceManager;
use harry::presentation;
use harry::reducer::{Actions, DefaultReducer};
use harry::side_effects::SideEffects;
use harry::state::{FigmaDocumentLoader, StateAction};
use harry_app_utils::document_loader::LocalDiskFigmaLoader;
use harry_app_utils::document_loader::ShutdownOnGenericErrorResponseHandler;
use harry_app_utils::layout_helper::HarLayoutHelperManager;
use harry_app_utils::resources::RendererManager;
use image::ImageBuffer;
use image::{ImageFormat, Rgba};
use log::{info, trace};
use squoosh::drawable::bounds::Size as SquooshSize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::sync::mpsc::{self, channel, Receiver, Sender};
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

use dc_bundle::definition::NodeQuery;
use dc_bundle::design_compose_definition::DesignComposeDefinition;
use dc_bundle::view::view::RenderMethod;
use dc_bundle::view::view_data::{Container, View_data_type};
use dc_bundle::view::View;
use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
use har_platform_api::commlib::responder::{ChannelResponder, ResponseMonitorThread};
use harry::document::serialize_header_and_document;
use harry_app_core::configuration;
use harry_app_core::ui::presenter::UiModelPresenter;
use std::sync::Arc;

impl Presenter<State, UiModel> for UiModelPresenter {
    fn present(model: &mut UiModel, state: &State) {
        // Copy customizations to model from state
        model.customizations = state.customizations.clone();
        model.root = state.root.clone().unwrap();
    }
}

/// Actions that can be sent to the compiler.
#[derive(Debug)]
pub enum CompilerActions {
    /// Set the customizations to use.
    SetCustomizations(RenderCustomizations),
    /// Change the root node and set the customizations.
    ChangeRoot(String, RenderCustomizations),
}

impl StateAction<State, ()> for CompilerActions {
    fn apply(&self, state: &mut State, _side_effects: &mut Vec<SideEffects<()>>) {
        match &self {
            crate::CompilerActions::SetCustomizations(customizations) => {
                state.customizations = customizations.clone();
            }
            crate::CompilerActions::ChangeRoot(new_root, customizations) => {
                state.customizations = customizations.clone();
                state.root = Some(new_root.to_string());
            }
        }
    }
}

/// The core entry point of the Safety Design Compiler.
pub fn run_compiler(options: CompilerAppOptions) -> Result<(), Error> {
    let config_path = options.config_file_path.as_deref().unwrap_or("");
    if config_path.is_empty() {
        return Err(Error::Msg(
            "Safety config file path was not specified and no default was found.".to_string(),
        ));
    }

    let safety_config_json = File::open(config_path).map_err(|e| {
        Error::Msg(format!("Could not open safety config JSON file '{}': {}", config_path, e))
    })?;

    let displays = options.displays.clone();

    let display_lookup: HashMap<u32, DisplayConfig> =
        displays.iter().map(|display| (display.id, display.clone())).collect();
    let display_ids: Vec<DisplayId> =
        displays.iter().map(|display| DisplayId::new(display.id)).collect();

    let documents_path =
        options.documents_path.clone().unwrap_or_else(|| DOCUMENTS_PATH.to_string());
    let document_loader = LocalDiskFigmaLoader::new(documents_path);

    let safety_config: SafetyConfiguration =
        serde_json::from_reader(BufReader::new(safety_config_json)).map_err(|e| {
            Error::Msg(format!("Failed to parse safety config JSON file '{}': {}", config_path, e))
        })?;
    info!("Safety Config: {:#?}", safety_config);

    //Load figma doc and set PixelPerfect flag for telltales.
    let (figma_header, figma_doc) = match document_loader.load_document(&safety_config.document_id)
    {
        Ok((header, doc)) => (header, doc),
        Err(e) => {
            panic!("Could not load figma doc with error {:#?}", e);
        }
    };

    let mut updated_views = figma_doc.views.clone();

    // Recurse the copied node tree looking for the telltale names.
    // When a telltale is found, set the PixelPerfect flag, and override with a background image.
    fn search(view: &mut View, keys: HashSet<String>, _images: &HashMap<String, Vec<u8>>) {
        if let Some(view_data) = view.data.as_mut() {
            if let Some(View_data_type::Container(Container { children, .. })) =
                &mut view_data.view_data_type
            {
                for child in children {
                    if keys.contains(&child.name) {
                        child.render_method = RenderMethod::RENDER_METHOD_PIXEL_PERFECT.into();

                        let mut unscaled_image_background =
                            dc_bundle::background::Background::new();

                        let unscaled_image = Image {
                            key: child.name.clone(),
                            opacity: 1.0,
                            scale_mode: ScaleMode::SCALE_MODE_FILL.into(),
                            filters: vec![],
                            res_name: None,
                            ..Default::default()
                        };

                        unscaled_image_background.set_image(unscaled_image);

                        child
                            .style_mut()
                            .node_style_mut()
                            .backgrounds
                            .push(unscaled_image_background);

                        // Remove the vector paths for this node
                        if let Some(sub_view_data) = child.data.as_mut() {
                            if let Some(View_data_type::Container(Container { children, .. })) =
                                &mut sub_view_data.view_data_type
                            {
                                children.clear();
                            }
                        }
                    }
                    search(child, keys.clone(), _images);
                }
            }
        }
    }

    // metadata pulled from the serialized design doc
    let doc_info = (
        figma_header.name.to_string(),
        figma_header.dc_version.to_string(),
        figma_header.last_modified.to_string(),
    );

    // Create initial app state
    let mut app_state = State::empty_state();
    app_state.root = Some(safety_config.documents[0].root_node_id.clone());
    // Create the UI model. It will be updated before rendering.
    let ui_model = UiModel::new(safety_config.documents[0].root_node_id.clone());

    let mut layout_helper_manager = HarLayoutHelperManager::new()?;
    RendererManager::initialize_layout_helper(
        &mut layout_helper_manager,
        options.fonts_path.clone().unwrap_or_else(|| config_defaults::FONTS_PATH.to_string()),
    )?;

    // Create a block here to make sure there are no references to channels after it.
    let threads = {
        // Unused side effects channel.
        let (side_effects_tx, _): (Sender<()>, Receiver<()>) = channel();
        let (actions_tx, actions_rx) = channel();
        let reducer = DefaultReducer::new_with_budget_limits(
            app_state,
            ui_model,
            side_effects_tx.clone(),
            display_ids.clone(),
            actions_tx,
            actions_rx,
            // Default animations are disabled for compiler. (custom animation will still execute)
            // TODO: Implement support for animations in the compiler.
            /*animation_spec:*/
            None,
            None::<Arc<DefaultPerformanceMonitor>>,
            Some(layout_helper_manager),
            harry::reducer::RenderBudgetConfig {
                render_ahead_budget: configuration::DEFAULT_RENDER_AHEAD_BUDGET,
                render_budget_memory_kb: configuration::DEFAULT_RENDER_BUDGET_MEMORY_KB,
                render_budget_madvise_threshold_kb: None,
            },
        );

        // Swap to the initial document.
        // TODO: Document pre-caching can happen on a background thread which can then send this action
        // to switch to a document that is really quick to load on the reducer end.
        let (doc_load_responder, doc_load_response_rx) = ChannelResponder::create_with_receiver();
        reducer
            .action_tx()
            .send(Actions::<CompilerActions>::SwapDocument(
                DocumentSwitch { document_id: safety_config.document_id.clone() },
                doc_load_responder,
            ))
            .expect("Cannot send initial load document request.");

        // UI Thread
        log::warn!("Sending DPI {} to Looper", displays[0].dpi);

        let looper_options: Vec<LooperOptions> = displays
            .iter()
            .map(|display| LooperOptions {
                display_id: Some(DisplayId::new(display.id)),
                display_params: display.display_params.clone(),
                width: display.width,
                height: display.height,
                dpi: display.dpi,
                root_node_id: safety_config
                    .documents
                    .iter()
                    .find(|doc| doc.display_id == display.id)
                    .map(|doc| doc.root_node_id.clone())
                    .unwrap_or(String::new()),
                take_screenshots: true,
                driverui_health_node_id: safety_config
                    .driverui_health_node_id
                    .clone()
                    .unwrap_or_default(),
            })
            .collect();

        let mut looper_options_iter = looper_options.clone().into_iter();

        let first_options =
            looper_options_iter.next().expect("At least one display needs to be configured.");

        let mut looper = harry_app_platform_specific::create_looper(
            first_options,
            RendererManager::new(
                ResourceManager::new(),
                options
                    .fonts_path
                    .clone()
                    .unwrap_or_else(|| config_defaults::FONTS_PATH.to_string()),
            ),
            harry::reducer::create_on_frame_complete_listener(reducer.action_tx()),
        )
        .expect("Cannot initialize renderer");

        // Add any additional configured displays.
        looper_options_iter.clone().for_each(|options| {
            let id = options.display_id;
            looper.add_display(options).unwrap_or_else(|_| panic!("Cannot add display: {:?}.", id));
        });

        // Attach a debugger to the renderer.
        let (dtx, drx) = channel();
        let observer = SimpleRenderObserver::new(dtx);
        looper.set_observer(observer);

        // Channel to communicate with the looper
        let (looper_tx, looper_rx) = channel();

        // Execute a receiver thread that will save the images to the disk and a sender thread for sending state actions.
        let (compiler_result_tx, compiler_result_rx) = channel();

        let (shared_map_tx, shared_map_rx) = mpsc::channel();

        let (doc_saveload_responder, doc_saveload_response_rx) =
            ChannelResponder::create_with_receiver();

        let doc_saveload_tx = doc_saveload_responder.clone();
        let reducer_action_tx = reducer.action_tx().clone();

        let data_source_thread = send_source_data(
            reducer.action_tx(),
            drx,
            looper_tx.clone(),
            compiler_result_tx,
            safety_config.documents.clone(),
            looper_options,
            display_lookup,
            options.artifacts_output_dir,
            doc_info,
            shared_map_tx, // maps element name to unscaled image
            options.resources_path,
        );

        // Start a new thread that can wait for a channel to receive the unscaled images
        // Then the Figma doc may be saved.
        let figma_update_thread = thread::spawn(move || {
            let shared_map = shared_map_rx.recv().unwrap();

            let mut images = figma_doc.images.clone();

            // Save unscaled images to the Figma doc.
            // Take the original image map from the figma doc and add the new images to it
            // We'll just use the element names as image keys for simplicity's sake.
            for (k, v) in shared_map {
                images.insert(k, v);
            }

            let safety_config_copy = safety_config.clone();

            for document in safety_config_copy.documents {
                match updated_views.get_mut(&NodeQuery::name(document.root_node_id).encode()) {
                    Some(rootnode) => {
                        search(rootnode, document.states.values().cloned().collect(), &images);
                    }
                    None => {
                        panic!("Root node could not be found!");
                    }
                }
            }

            // The original doc cannot be modified so a new struct has to be created
            let updated_doc = DesignComposeDefinition {
                views: updated_views.clone(),
                images,
                component_sets: figma_doc.component_sets.clone(),
                variable_map: figma_doc.variable_map.clone(),
                ..Default::default()
            };

            let doc_update = DocumentUpdate {
                document_id: figma_header.id.clone(),
                bytes: serialize_header_and_document(&figma_header, &updated_doc)
                    .expect("Could not serialize document"),
            };

            // Save the doc after the compiler output has processed?

            let _ = reducer_action_tx
                .send(Actions::<CompilerActions>::SaveAndLoadDocument(doc_update, doc_saveload_tx));

            let _ = doc_saveload_response_rx.recv();
            info!("Figma document updated successfully on disk.");
            let _ = reducer_action_tx.send(Actions::Exit);
        });

        // Side effect processing thread for application-level side-effects (ex: saving custom states).
        let compiler_output_processor =
            CompilerResultProcessor::new(compiler_result_rx, reducer.action_tx());
        let compiler_output_thread = compiler_output_processor.execute();

        // Start monitoring the document loading processes and exit the app if it failed.
        let reducer_tx = reducer.action_tx();
        let _document_load_response_monitor = ResponseMonitorThread::new(
            doc_load_response_rx,
            ShutdownOnGenericErrorResponseHandler::new(reducer_tx, looper_tx.clone()),
        )
        .spawn();

        // Reducer thread
        let reducer_thread_handle =
            reducer.execute::<UiModelPresenter, _>(looper_tx, document_loader);
        let remaining_threads = vec![
            reducer_thread_handle,
            compiler_output_thread,
            data_source_thread,
            figma_update_thread,
        ];

        looper.start(looper_rx).expect("UI thread returned an error");
        info!("Looper finished");

        remaining_threads
    };

    info!("Waiting for background operations to complete.");

    threads.into_iter().for_each(|handle| {
        handle.join().unwrap();
    });

    info!("Safety Design Compiler task is complete!");

    Ok(())
}

/// Get frame metadata by async communication with the renderer
fn get_frame(
    target_display_id: DisplayId,
    customizations: RenderCustomizations,
    tx: &Sender<Actions<CompilerActions>>,
    rx: &Receiver<FrameMetadata>,
) -> Result<FrameMetadata, Error> {
    while rx.try_recv().is_ok() {}
    tx.send(Actions::CustomAction(crate::CompilerActions::SetCustomizations(customizations)))
        .expect("Failure to send action SetCustomizations.");
    thread::sleep(Duration::from_millis(100));

    loop {
        match rx.recv() {
            Ok(frame_metadata) if frame_metadata.display_id == target_display_id => {
                return Ok(frame_metadata);
            }
            Ok(stale_frame) => {
                trace!("Dropping unrequested frame for display: {:?}", stale_frame.display_id);
            }
            Err(e) => return Err(Error::Msg(e.to_string())),
        }
    }
}

// Change the root node of the doc and fetch a new frame.
fn get_node_frame(
    target_display_id: DisplayId,
    new_root: String,
    customizations: RenderCustomizations,
    tx: &Sender<Actions<CompilerActions>>,
    rx: &Receiver<FrameMetadata>,
) -> Result<FrameMetadata, Error> {
    while rx.try_recv().is_ok() {}
    tx.send(Actions::CustomAction(crate::CompilerActions::ChangeRoot(
        new_root.clone(),
        customizations,
    )))
    .expect("Failure to change root");
    thread::sleep(Duration::from_millis(200));

    loop {
        match rx.recv() {
            Ok(frame_metadata) if frame_metadata.display_id == target_display_id => {
                if let Some(dl) = &frame_metadata.display_list {
                    log::info!(
                        "get_node_frame debug: new_root='{}', dl_len={}, first_nodes={:?}",
                        new_root,
                        dl.len(),
                        dl.iter()
                            .take(5)
                            .map(|n| n.name.clone().unwrap_or_default())
                            .collect::<Vec<String>>()
                    );
                    let is_stale_fullscreen = !new_root.to_lowercase().contains("stage")
                        && dl.iter().any(|node| {
                            node.name
                                .as_ref()
                                .is_some_and(|name| name.to_lowercase().contains("stage"))
                        });
                    if !is_stale_fullscreen && get_view(dl, &new_root).is_ok() {
                        return Ok(frame_metadata);
                    } else {
                        trace!("Dropping stale frame missing requested root node: {}", new_root);
                    }
                }
            }
            Ok(stale_frame) => {
                trace!("Dropping unrequested frame for display: {:?}", stale_frame.display_id);
            }
            Err(e) => return Err(Error::Msg(e.to_string())),
        }
    }
}

/// Get a View element in a renderer displaylist
fn get_view(display_list: &[FrameViewData], element_path: &str) -> Result<FrameViewData, Error> {
    trace!(
        "get_view: searching element_path='{}' in display_list_len={}",
        element_path,
        display_list.len()
    );

    for node in display_list.iter() {
        if node.name.as_ref().is_some_and(|name_str| name_str == element_path) {
            return Ok(node.clone());
        }
    }
    Err(Error::Msg("Could not find node in display list.".to_string()))
}

#[allow(clippy::too_many_arguments)]
// This thread drives the renderer by updating Customizations through the state/model/presenter framework.
// It will then block and wait for the observer to return FrameMetadata, process that metadata and proceed to the next node.
// Upon completion, a CustomSideEffect will be created with the data and sent to save the data to disk.
fn send_source_data(
    tx: Sender<Actions<CompilerActions>>,
    rx: Receiver<FrameMetadata>,
    looper_tx: Sender<LooperMessage>,
    compiler_result_tx: Sender<CompilerResult>,
    safety_config: Vec<SafetyDocumentConfiguration>,
    options: Vec<LooperOptions>,
    displays: HashMap<u32, DisplayConfig>,
    artifacts_output_dir: Option<String>,
    figma_doc_metadata: (String, String, String),
    unscaled_images_tx: Sender<HashMap<String, Vec<u8>>>,
    _resources_path: String,
) -> JoinHandle<()> {
    info!("Starting source data thread");

    let mut unscaled_images = HashMap::new();

    let default_options = configuration::find_configuration(
        &config_defaults::default_config_path(),
        Some(&config_defaults::get_resource_path()),
    )
    .expect("Configuration not found.");

    thread::spawn(move || {
        thread::sleep(Duration::from_secs(1));

        // Loop through compiler logic for each display.

        for option in options {
            let display_target_id = option.display_id.unwrap();
            let display_target = display_target_id.get_raw_id() as usize;

            let Some(current_safety_config) =
                safety_config.iter().find(|cfg| cfg.display_id == display_target as u32)
            else {
                info!(
                    "No safety configuration found for display id {}, skipping telltale extraction.",
                    display_target
                );
                continue;
            };
            let Some(current_default_display) =
                default_options.displays.iter().find(|d| d.id == display_target as u32)
            else {
                info!("No default display config found for display id {}", display_target);
                continue;
            };

            // These comprise the compiler outputs
            // A list of safety critical element info+screenshots
            let mut safety_critical_elements = Vec::new();

            let doc_id =
                displays.get(&option.display_id.unwrap().get_raw_id()).unwrap().document_id.clone();

            let scale = option.dpi / DEFAULT_DPI;

            let scaled_width = option.width as f32 / scale;
            let scaled_height = option.height as f32 / scale;

            // Fetch driverui_health telltale coordinates
            // customizations should be empty, and root node should be root_node_id from the config.

            let _ = looper_tx.send(LooperMessage::UpdateDisplaySize(
                option.display_id.unwrap(),
                option.dpi,
                SquooshSize { width: scaled_width, height: scaled_height },
            ));

            let frame = get_node_frame(
                display_target_id,
                current_safety_config.root_node_id.clone(),
                RenderCustomizations::new(),
                &tx,
                &rx,
            )
            .expect("Failed to fetch root frame");
            let display_list = &frame.display_list.expect("No display list on frame metadata");
            let root_view = get_view(display_list, &current_safety_config.root_node_id).ok();
            let (root_offset_x, root_offset_y) =
                if let Some(v) = root_view { (v.bounds.x, v.bounds.y) } else { (0.0, 0.0) };
            let (h_x, h_y, width) = if option.driverui_health_node_id.is_empty() {
                (0, 0, 0)
            } else if let Ok(view) = get_view(display_list, &option.driverui_health_node_id) {
                (view.bounds.x as u32, view.bounds.y as u32, view.bounds.width as u32)
            } else {
                info!(
                    "Optional health node {} not found on display ID {}, skipping health bounds.",
                    &option.driverui_health_node_id, display_target
                );
                (0, 0, 0)
            };

            // Information about the design root
            let mut design_root = DesignRoot {
                x: 0,
                y: 0,
                display: display_target,
                width: scaled_width as usize,
                height: scaled_height as usize,
                screenshot_off: None,
                screenshot_on: None,
                document_id: doc_id.clone(),
                dpi: option.dpi.to_string(),
                opaque_pixels_only: displays[&(display_target as u32)].opaque_pixels_only,
                doc_name: figma_doc_metadata.0.clone(),
                doc_version: figma_doc_metadata.1.clone(),
                doc_last_modified: figma_doc_metadata.2.clone(),
                driverui_health_pixel_coords: vec![
                    (h_x as f32 * scale) as u32,
                    (h_y as f32 * scale) as u32,
                ],
                driverui_health_width: (width as f32 * scale) as usize,
            };
            // Additional options about where to write the compilation artifacts etc.
            let output_options = CompilationOutputOptions {
                artifacts_dir: format!(
                    "{}//display-{}",
                    artifacts_output_dir.clone().unwrap_or_default(),
                    display_target
                ),
            };

            let mut customizations_all_off = RenderCustomizations::new();
            for v in current_safety_config.states.values() {
                customizations_all_off.set_visibility(v, false);
            }

            // The first Frame metadata is not useful, so we make this call without doing anything with it.
            if cfg!(target_os = "android") {
                let _ = rx.recv().expect("Falure to RX first frame metadata.");
            }

            // Full screen screenshot with all safety critical elements off.
            {
                let customizations = customizations_all_off.clone();
                let frame = get_frame(display_target_id, customizations, &tx, &rx)
                    .expect("Failed to fetch 'all off' frame");
                let screenshot = frame.get_screenshot().expect("Failed to get all off screenshot.");
                design_root.screenshot_off = Some(screenshot);
            }

            // Full screen screenshot with all safety critical elements on.
            {
                let mut customizations = RenderCustomizations::new();
                for v in current_safety_config.states.values() {
                    customizations.set_visibility(v, true);
                }
                let frame = get_frame(display_target_id, customizations, &tx, &rx)
                    .expect("Failed to fetch 'all on' frame");
                let screenshot = frame.get_screenshot().expect("Failed to get all on screenshot.");
                design_root.screenshot_on = Some(screenshot);
            }

            let scaled_screenshot_all_off = design_root.screenshot_off.clone().unwrap();
            let mut unscaled_screenshot_all_off: Option<har_platform_api::graphics::Screenshot> =
                None;

            // For each safety critical element, add an entry to our compiler output.
            // this output should have a full screen screenshot with the element on (used for subsequent testing)
            // and a smaller screenshot with just the element itself.
            for element_path in current_safety_config.states.values() {
                // Used to extract the whole screenshot, or extract a telltale from the corner when it is set as root.
                fn get_image(
                    x: usize,
                    y: usize,
                    width: usize,
                    height: usize,
                    screenshot: har_platform_api::graphics::Screenshot,
                    screenshot_off: &har_platform_api::graphics::Screenshot,
                ) -> Vec<u8> {
                    let mut image = vec![0; width * height * 4];
                    let screenshot_width = screenshot.width;
                    for row in 0..height {
                        for column in 0..width {
                            let screenshot_offset =
                                ((x + column) + ((row + y) * screenshot_width)) * 4;
                            let image_offset = (column + row * width) * 4;

                            let r = screenshot.bytes[screenshot_offset];
                            let g = screenshot.bytes[screenshot_offset + 1];
                            let b = screenshot.bytes[screenshot_offset + 2];

                            let r_off = screenshot_off.bytes[screenshot_offset];
                            let g_off = screenshot_off.bytes[screenshot_offset + 1];
                            let b_off = screenshot_off.bytes[screenshot_offset + 2];

                            // Compute absolute color difference between ON and OFF frames
                            let diff = (r as i32 - r_off as i32).abs()
                                + (g as i32 - g_off as i32).abs()
                                + (b as i32 - b_off as i32).abs();

                            if diff > 10 {
                                // Pixel changed, keep the illuminated color with 255 alpha
                                image[image_offset] = r;
                                image[image_offset + 1] = g;
                                image[image_offset + 2] = b;
                                image[image_offset + 3] = 255;
                            } else {
                                // Pixel is part of the background layout, make it transparent
                                image[image_offset] = 0;
                                image[image_offset + 1] = 0;
                                image[image_offset + 2] = 0;
                                image[image_offset + 3] = 0;
                            }
                        }
                    }
                    image
                }

                // Extract a screenshot with this telltale as the only active safety critical element.
                // -Turn all other elements off and the specific telltale on
                let mut customizations = customizations_all_off.clone();
                customizations.set_visibility(element_path, true);

                // Fetch a frame with these customizations set (this fn will also reset the root node)
                let frame = get_node_frame(
                    display_target_id,
                    current_safety_config.root_node_id.clone(),
                    customizations.clone(),
                    &tx,
                    &rx,
                )
                .expect("Failed to fetch element frame");
                let screenshot = frame.get_screenshot().expect("Failed to get element screenshot.");

                // Get the view so the dimensions may be obtained.
                let scaled_view = get_view(
                    &frame.display_list.clone().expect("Could not get displaylist"),
                    element_path,
                )
                .expect("Could not find node");

                // coordinates and dimensions of a telltale at the location after scaling.
                let (x, y, width, height) = (
                    ((scaled_view.bounds.x - root_offset_x) * scale).floor() as usize,
                    ((scaled_view.bounds.y - root_offset_y) * scale).floor() as usize,
                    (scaled_view.bounds.width * scale).ceil() as usize,
                    (scaled_view.bounds.height * scale).ceil() as usize,
                );

                let scaled_image =
                    get_image(x, y, width, height, screenshot.clone(), &scaled_screenshot_all_off);

                let element = SafetyCriticalElement {
                    name: element_path.clone().replace("#", ""),
                    x,
                    y,
                    width,
                    height,
                    image: scaled_image,
                    screenshot,
                };

                safety_critical_elements.push(element);

                // Get an unscaled image for insertion into the Figma doc.
                // Set the DPI to the default temporarily.
                let _ = looper_tx.send(LooperMessage::UpdateDisplaySize(
                    option.display_id.unwrap(),
                    DEFAULT_DPI,
                    SquooshSize {
                        width: current_default_display.width as f32,
                        height: current_default_display.height as f32,
                    },
                ));

                if unscaled_screenshot_all_off.is_none() {
                    let frame_all_off =
                        get_frame(display_target_id, customizations_all_off.clone(), &tx, &rx)
                            .expect("Failed to get unscaled all off frame");
                    unscaled_screenshot_all_off = Some(
                        frame_all_off
                            .get_screenshot()
                            .expect("Failed to get unscaled all off screenshot"),
                    );
                }

                let node_frame = get_frame(display_target_id, customizations.clone(), &tx, &rx)
                    .expect("Failed to get unscaled fullscreen frame");

                let view = get_view(
                    &node_frame.display_list.clone().expect("No displaylist"),
                    element_path,
                )
                .expect("Couldn't find root element node");

                let node_screenshot =
                    node_frame.get_screenshot().expect("Failed to get node screenshot");

                let unscaled_image = get_image(
                    view.bounds.x as usize,
                    view.bounds.y as usize,
                    view.bounds.width as usize,
                    view.bounds.height as usize,
                    node_screenshot.clone(),
                    unscaled_screenshot_all_off.as_ref().unwrap(),
                );

                let image_buffer = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(
                    view.bounds.width as u32,
                    view.bounds.height as u32,
                    unscaled_image.clone(),
                )
                .expect("Could not create an image buffer");

                let mut png_bytes: Vec<u8> = Vec::new();

                let mut cursor = Cursor::new(&mut png_bytes);
                image_buffer
                    .write_to(&mut cursor, ImageFormat::Png)
                    .expect("Failed to encode the raw unscaled image");

                unscaled_images.insert(element_path.to_string(), png_bytes);

                let _ = looper_tx.send(LooperMessage::UpdateDisplaySize(
                    option.display_id.unwrap(),
                    option.dpi,
                    SquooshSize { width: scaled_width, height: scaled_height },
                ));
            }

            // Build the struct and send a CustomSideEffect to save to images and the output metadata.
            compiler_result_tx
                .send(CompilerResult { safety_critical_elements, design_root, output_options })
                .expect("Error sending CustomSideEffect");
        }

        let _ = unscaled_images_tx.send(unscaled_images);

        trace!("Data source complete.");
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use compiler_data::compiler_state::State;
    use har_platform_api::looper::observer::FrameViewData;
    use harry::state::StateAction;
    use squoosh::drawable::bounds::Rect;

    #[test]
    fn test_compiler_actions_set_customizations() {
        let mut state = State::empty_state();
        let mut customizations = RenderCustomizations::new();
        customizations.set_visibility("#node1", true);

        let action = CompilerActions::SetCustomizations(customizations.clone());
        action.apply(&mut state, &mut vec![]);

        // RenderCustomizations may not implement PartialEq, so we compare their debug strings.
        assert_eq!(format!("{:?}", state.customizations), format!("{:?}", customizations));
    }

    #[test]
    fn test_compiler_actions_change_root() {
        let mut state = State::empty_state();
        let new_root = "#new_root".to_string();
        let mut customizations = RenderCustomizations::new();
        customizations.set_visibility("#node2", false);

        let action = CompilerActions::ChangeRoot(new_root.clone(), customizations.clone());
        action.apply(&mut state, &mut vec![]);

        assert_eq!(state.root, Some(new_root));
        assert_eq!(format!("{:?}", state.customizations), format!("{:?}", customizations));
    }

    #[test]
    fn test_get_view_found() {
        let display_list = vec![
            FrameViewData {
                name: Some("node1".to_string()),
                bounds: Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            },
            FrameViewData {
                name: Some("#path/to/node2".to_string()),
                bounds: Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            },
        ];
        let result = get_view(&display_list, "#path/to/node2");
        assert!(result.is_ok());
        assert_eq!(result.unwrap().name, Some("#path/to/node2".to_string()));
    }

    #[test]
    fn test_get_view_not_found() {
        let display_list = vec![
            FrameViewData {
                name: Some("node1".to_string()),
                bounds: Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            },
            FrameViewData {
                name: Some("node2_child".to_string()),
                bounds: Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            },
        ];
        let result = get_view(&display_list, "node3");
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Error: \"Could not find node in display list.\""
        );
    }
}
