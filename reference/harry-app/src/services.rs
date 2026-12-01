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

use customizations::render_customizations::NodeSizeOverride;
use customizations::{AnimationSpec, ImageContentData};
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::looper::{create_resource_manager_client, DisplayId, LooperMessage};
use har_types::resources::ResourceToken;
use harry::reducer::{Actions, DefaultReducer};
use harry::splash::InitialDocumentManager;
use harry_animation::animations::Animations;
use harry_animation::api::RepeatType;
use harry_animation::smooth_animation::{Easing, SmoothAnimation};
use harry_app_core::configuration::HarryAppOptions;
use harry_app_core::state::actions::{ContainerSize, CustomActions};
use harry_app_core::state::app_state::State;
use harry_app_core::state::side_effects::{CustomSideEffects, SideEffectsProcessor};
use harry_app_core::state::timer::DelayedActions;
use harry_app_core::ui::model::UiModel;
use harry_app_core::ui::presenter::UiModelPresenter;
use harry_app_i18n::localized_content_provider::HarryLocalizedContentProvider;
use harry_app_utils::document_loader::{
    LocalDiskFigmaLoader, ShutdownOnGenericErrorResponseHandler,
};
use harry_app_utils::layout_helper::HarLayoutHelperManager;
use harry_app_utils::resources::RendererManager;
use harry_control_api::server::ServiceToken;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{sleep, JoinHandle};
use std::time::{Duration, Instant};
use task_scheduler::TaskScheduler;

/// A trait for services that can be stopped.
pub trait RunningService: Send {
    /// Stops the service.
    fn stop(self: Box<Self>) -> Result<(), String>;
}

/// Initializes services on a background thread.
pub struct Services<
    PerformanceMonitor,
    PlatformAudioApiFactory,
    PlatformAudioDevice,
    PlatformFlushCompletionToken,
    PlatformPlaybackMetadata,
    MetadataProvider,
> where
    PerformanceMonitor: HarPerformanceMonitor + Clone + 'static,
    PlatformAudioApiFactory: AudioApiFactory<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
    >,
    PlatformAudioApiFactory: Send + Sync + 'static,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
{
    _performance_monitor: PerformanceMonitor,
    _pending_audio_manager: harry_app_core::state::side_effects::PendingAudioManager<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        MetadataProvider,
    >,
    pub reducer_thread_handle: JoinHandle<()>,
    pub splash_monitor_handle: JoinHandle<()>,
    pub side_effects_thread: Option<JoinHandle<()>>,
    #[allow(dead_code)]
    pub _display_init_thread_handle: Option<JoinHandle<()>>,
    pub service_thread_handles: Vec<JoinHandle<()>>,
    pub user_input_service: Option<Box<dyn RunningService>>,
    pub _rpc_server_token: Option<Box<dyn ServiceToken>>,
    _platform_audio_api_factory: PhantomData<PlatformAudioApiFactory>,
}

impl<
        PerformanceMonitor,
        PlatformAudioApiFactory,
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
    Services<
        PerformanceMonitor,
        PlatformAudioApiFactory,
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
where
    PerformanceMonitor: HarPerformanceMonitor + Clone + 'static,
    PlatformAudioApiFactory: AudioApiFactory<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
    >,
    PlatformAudioApiFactory: Send + Sync + 'static,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
{
    /// Starts initializing services on a background thread.
    pub fn initialize(
        options: HarryAppOptions,
        performance_monitor: PerformanceMonitor,
        (actions_tx, actions_rx): (
            Sender<Actions<CustomActions>>,
            Receiver<Actions<CustomActions>>,
        ),
        looper_tx: Sender<LooperMessage>,
        camera_resource_token: ResourceToken,
        adas_tx: Option<Sender<CustomSideEffects>>,
        test_log: harry_app_core::test_log::TestLog,
    ) -> JoinHandle<Self> {
        std::thread::spawn(move || {
            // Channel to receive any custom side effects
            let (side_effects_tx, side_effects_rx): (
                Sender<CustomSideEffects>,
                Receiver<CustomSideEffects>,
            ) = channel();

            let pending_audio_manager = Arc::new(RwLock::new(None));
            crate::initialize_audio::<
                PlatformAudioApiFactory,
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
                PerformanceMonitor,
                MetadataProvider,
            >(
                &options,
                performance_monitor.clone(),
                side_effects_tx.clone(),
                pending_audio_manager.clone(),
            );
            log::info!("Audio manager initialization complete.");

            let localized_content_provider = Arc::new(Mutex::new(
                HarryLocalizedContentProvider::new(&PathBuf::from(&options.locales_path))
                    .unwrap_or_else(|e| {
                        log::warn!("Cannot find locales: {:?}. Using default.", e);
                        HarryLocalizedContentProvider::default()
                    }),
            ));
            log::info!("Localized content provider initialization complete.");

            // Load the layout definition file (`data.json`) for `display-2`
            // (which maps to the unbundled IVI/DriverUI display).
            // This JSON file is generated during the Figma compile pipeline and
            // contains definitions of all static UI elements, layout node trees,
            // and components.
            //
            // The HAR backend loads this configuration to initialize its offline
            // state mapping, allowing the safety manager to dynamically query,
            // validate, and check interactive safety-critical components mapped
            // on the IVI VM display.
            let data_json_path =
                format!("{}/common/artifacts/display-2/data.json", options.res_base_dir);
            let mut static_ui_elements = Vec::new();
            if let Ok(file_content) = std::fs::read_to_string(&data_json_path) {
                if let Ok(data_json) = serde_json::from_str::<
                    harry_app_core::state::app_state::DataJson,
                >(&file_content)
                {
                    static_ui_elements = data_json.static_ui_elements;
                    log::info!(
                        "Loaded {} static UI elements from data.json",
                        static_ui_elements.len()
                    );
                } else {
                    log::warn!("Failed to parse data.json");
                }
            } else {
                log::warn!("Failed to read data.json at {}", data_json_path);
            }

            // Create initial app state
            let mut app_state = State::empty_state(
                DelayedActions::new(TaskScheduler::default(), actions_tx.clone()),
                test_log,
            );
            app_state.settings.debug_state.static_ui_elements = static_ui_elements;
            const DEFAULT_DPI: f32 = 160.0;
            for display in &options.displays {
                let scale_factor = display.dpi / DEFAULT_DPI;
                app_state.container_size.insert(
                    DisplayId::new(display.id),
                    ContainerSize {
                        width: (display.width as f32 / scale_factor) as u32,
                        height: (display.height as f32 / scale_factor) as u32,
                    },
                );
            }
            // Read the displayId-rootNode mappings from the config.
            let display_root_node_map = options
                .displays
                .iter()
                .map(|display| {
                    (
                        DisplayId::new(display.id),
                        display
                            .root_node_id
                            .as_ref()
                            .unwrap_or_else(|| {
                                panic!("No root node was set for display: {}", display.id);
                            })
                            .clone(),
                    )
                })
                .collect();

            let camera_preview_placeholder =
                ImageContentData::new_placeholder(camera_resource_token);
            let resource_manager_client = create_resource_manager_client(looper_tx.clone());

            let mut cluster_model = UiModel::new(
                display_root_node_map,
                side_effects_tx.clone(),
                localized_content_provider,
                None,
                camera_preview_placeholder,
            );

            for display in &options.displays {
                let scale_factor = display.dpi / DEFAULT_DPI;
                let scaled_width = display.width as f32 / scale_factor;
                let scaled_height = display.height as f32 / scale_factor;

                if display.root_node_id.as_deref() == Some("#HAR-stage")
                    || display.name.as_deref() == Some("cluster")
                {
                    cluster_model.resize_har_stage =
                        Some(NodeSizeOverride::new(Some(scaled_width), Some(scaled_height)));
                } else if display.root_node_id.as_deref() == Some("#HAR-stage-display-ivi")
                    || display.name.as_deref() == Some("main")
                {
                    cluster_model.ivi.stage.resize_ivi_stage =
                        Some(NodeSizeOverride::new(Some(scaled_width), Some(scaled_height)));
                }
            }
            log::info!("UI model initialization complete.");
            let display_ids: Vec<DisplayId> =
                options.displays.iter().map(|display| DisplayId::new(display.id)).collect();

            let mut layout_helper_manager =
                HarLayoutHelperManager::new().expect("Cannot initialize layout helper manager.");
            RendererManager::initialize_layout_helper(
                &mut layout_helper_manager,
                options.fonts_path.clone(),
            )
            .expect("Cannot initialize layout helper");
            log::info!("Layout helper initialization complete.");

            if let Err(e) = actions_tx.send(harry::reducer::Actions::CustomAction(
                harry_app_core::state::actions::CustomActions::CycleWelcomeAnimation,
            )) {
                log::warn!("Failed to send CycleWelcomeAnimation action: {:?}", e);
            }

            let reducer = DefaultReducer::new_with_budget_limits(
                app_state,
                cluster_model,
                side_effects_tx,
                display_ids,
                actions_tx.clone(),
                actions_rx,
                Some(AnimationSpec::new(
                    None,
                    Animations::Smooth(SmoothAnimation::new(
                        Duration::from_millis(600),
                        RepeatType::NoRepeat,
                        Easing::linear(),
                    )),
                )),
                Some(performance_monitor.clone()),
                Some(layout_helper_manager),
                harry::reducer::RenderBudgetConfig {
                    render_ahead_budget: options.render_ahead_budget,
                    render_budget_memory_kb: options.render_budget_memory_kb,
                    render_budget_madvise_threshold_kb: None,
                },
            );

            log::info!("Reducer initialization complete.");

            #[allow(unused_mut)]
            let mut service_thread_handles: Vec<std::thread::JoinHandle<()>> = Vec::new();

            #[allow(unused_mut)]
            let mut rpc_server_token: Option<Box<dyn ServiceToken>> = None;

            let enable_internal_simulation = options.enable_internal_simulation;
            if enable_internal_simulation {
                log::info!("Starting internal vehicle data simulation...");
                let sim_actions_tx = actions_tx.clone();
                let (sim_tx, sim_rx) = std::sync::mpsc::channel::<
                    harry_control_api::vehicle_data::PublishVehicleDataRequest,
                >();

                // Start the fake perception crate
                fake_perception::FakePerception::start(sim_tx.clone());

                // Start the ego simulation thread
                std::thread::spawn(move || {
                    use vehicle_data_scripts::script::{get_vehicle_state, ScriptID};

                    let start_time = std::time::Instant::now();
                    loop {
                        // Forward packets from fake-perception
                        while let Ok(req) = sim_rx.try_recv() {
                            let _ = sim_actions_tx.send(Actions::CustomAction(
                                CustomActions::ProcessVehicleDataUpdate(req),
                            ));
                        }

                        // Generate Ego State
                        let time = start_time.elapsed().as_secs_f32();
                        let state = get_vehicle_state(&ScriptID::VsDemo, time, true);

                        let requests =
                            vehicle_data_scripts::script::vehicle_state_to_publish_requests(&state);
                        for req in requests {
                            let _ = sim_actions_tx.send(Actions::CustomAction(
                                CustomActions::ProcessVehicleDataUpdate(req),
                            ));
                        }

                        std::thread::sleep(Duration::from_millis(50));
                    }
                });
            }

            // Initialize a vehicle data GRPC server for the current host (tonic for cargo builds
            // or grpcio for Android Soong builds).
            #[cfg(not(target_os = "android"))]
            {
                use harry_app_core::data_channel::ChannelAdapter;
                use harry_app_core::heartbeat_watchdog::HeartbeatWatchdog;
                use harry_control_api::server::DataService;
                let listen_addresses = options.rpc_server_addresses.clone();
                log::info!("Tonic GRPC Server starting for address(es): {listen_addresses:?}");

                let grpc = harry_tonic_server::TonicVehicleDataServer::new(listen_addresses)
                    .expect("Cannot create grpc server");

                // Start the server.
                rpc_server_token.replace(
                    grpc.start(HeartbeatWatchdog::new(ChannelAdapter::new(actions_tx.clone())))
                        .expect("Error starting the GRPC server"),
                );
                log::info!(
                    "Tonic GRPC Server started. Status: {:?}",
                    rpc_server_token.as_mut().map(|it| it.check_status())
                );
            }
            #[cfg(target_os = "android")]
            {
                use harry_app_core::data_channel::ChannelAdapter;
                use harry_app_core::heartbeat_watchdog::HeartbeatWatchdog;
                use harry_control_api::server::DataService;
                let listen_addresses = options.rpc_server_addresses.clone();
                log::info!("Lazy loading gRPC server for address(es): {listen_addresses:?}");

                let grpc = match harry_grpcio_server::HarGrpcioServer::new(listen_addresses) {
                    Ok(server) => server,
                    Err(err) => panic!("Error creating GRPC server shim: {err}"),
                };

                let adapter = ChannelAdapter::new(actions_tx.clone());
                let watchdog = HeartbeatWatchdog::new(adapter);
                match grpc.start(watchdog) {
                    Ok(token) => {
                        rpc_server_token.replace(token);
                        log::info!("GRPC Server plugin started successfully");
                    }
                    Err(e) => {
                        log::error!("Failed to start GRPC server plugin: {e}");
                    }
                }
            }

            #[cfg(target_os = "android")]
            {
                if let Err(e) = std::process::Command::new("setprop")
                    .arg("harplatform.grpc.started")
                    .arg("true")
                    .spawn()
                {
                    log::warn!("Failed to set harplatform.grpc.started: {}", e);
                }
            }

            #[cfg(any(not(target_os = "linux"), feature = "use-emulated-camera"))]
            {
                use crate::camera_data::CameraDataSource;
                use harry_app_core::configuration::CameraConfigFile;
                use harry_app_core::state::actions::CustomActions::ProcessFrameBufferAction;

                let camera_ids = CameraConfigFile::load_camera_config(&options).unwrap_or_default();
                match camera_ids.get("rear") {
                    Some(id) => {
                        let target_id = id.to_string();

                        // Create a camera data source that will handle data from the "rear" camera.
                        if let Ok(mut camera_datasource) = CameraDataSource::new(
                            &target_id,
                            resource_manager_client.clone(),
                            camera_resource_token,
                        ) {
                            // We use the `ProcessFrameBufferAction` enum as a function to
                            // convert frame buffers to actions.
                            if let Err(err) = camera_datasource.start(
                                reducer.action_tx(),
                                ProcessFrameBufferAction,
                                resource_manager_client.clone(),
                            ) {
                                log::warn!("Failed to start a camera, {:?}.", err);
                            }
                        } else {
                            log::warn!("Failed to initialize the camera data source.");
                        }
                    }
                    None => {
                        log::warn!("No camera assigned to rear; camera preview unavailable.");
                    }
                }
            }
            log::info!("DriverUI data source initialization complete.");

            #[cfg(all(target_os = "linux", not(feature = "use-emulated-camera")))]
            {
                use crate::camera_data::CameraDataSource;
                use har_platform_api::camera::{CameraExteriorSceneArea, CameraLocation};
                use harry_app_core::state::actions::CustomActions::ProcessFrameBufferAction;

                if let Ok(mut camera_datasource) = CameraDataSource::new_by_location(
                    CameraLocation::Exterior(CameraExteriorSceneArea::Rear),
                    resource_manager_client.clone(),
                    camera_resource_token,
                ) {
                    // We use the `ProcessFrameBufferAction` enum as a function to convert
                    // frame buffers to actions.
                    if let Err(err) = camera_datasource.start(
                        reducer.action_tx(),
                        ProcessFrameBufferAction,
                        resource_manager_client.clone(),
                    ) {
                        log::warn!("Failed to start a camera, {:?}.", err);
                    } else {
                        log::info!("Initialized the camera data source");
                    }
                } else {
                    log::warn!("Failed to initialize the camera data source.");
                }
            }

            let user_input_service = Self::create_user_input_service(&options, actions_tx.clone());

            let splash_manager = InitialDocumentManager::load_document_with_splash_screen(
                options.splash_document_id.clone(),
                options.document_id.clone(),
                ShutdownOnGenericErrorResponseHandler::new(
                    reducer.action_tx().clone(),
                    looper_tx.clone(),
                ),
                reducer.action_tx(),
                Some(Arc::new(performance_monitor.clone()) as Arc<dyn HarPerformanceMonitor>),
            )
            .expect("Failed to request document switch");

            let _splash_monitor_handle = splash_manager.complete_document_swap();

            log::info!("Splash manager initialization complete.");

            let side_effects_thread = {
                let mut displays = std::collections::HashMap::new();
                for display in &options.displays {
                    displays
                        .insert(display.id, display.qnx_window_name.clone().unwrap_or_default());
                }
                let side_effects_processor = SideEffectsProcessor::<
                    PlatformAudioDevice,
                    PlatformFlushCompletionToken,
                    PlatformPlaybackMetadata,
                    PerformanceMonitor,
                    MetadataProvider,
                >::new(
                    side_effects_rx,
                    pending_audio_manager.clone(),
                    adas_tx,
                    displays,
                    options.host_console.clone(),
                );
                Some(side_effects_processor.execute::<PlatformAudioApiFactory>())
            };
            log::info!("Side effects processor thread started.");

            // Reducer thread
            struct EmbeddedFigmaLoader {
                fallback: LocalDiskFigmaLoader,
            }

            use dc_bundle::design_compose_definition::{
                DesignComposeDefinition, DesignComposeDefinitionHeader,
            };
            use har_platform_api::error::Error;
            use harry::state::FigmaDocumentLoader;

            const DATA_DIR_POLLING_MS: u64 = 500;
            const DATA_DIR_TIMEOUT_MS: u64 = 10_000;

            impl FigmaDocumentLoader for EmbeddedFigmaLoader {
                fn load_document(
                    &self,
                    figma_doc_id: &str,
                ) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), Error>
                {
                    log::info!("Lazy loading document {} from /data...", figma_doc_id);
                    let start_time = Instant::now();
                    loop {
                        match self.fallback.load_document(figma_doc_id) {
                            Ok(res) => return Ok(res),
                            Err(e) => {
                                if start_time.elapsed().as_millis() as u64 > DATA_DIR_TIMEOUT_MS {
                                    panic!(
                                        "Timeout ({}ms) loading document {} from /data.",
                                        DATA_DIR_TIMEOUT_MS, figma_doc_id
                                    );
                                }
                                log::warn!(
                                    "Failed to load document {} from /data: {:?}. \
                                     Retrying in {}ms...",
                                    figma_doc_id,
                                    e,
                                    DATA_DIR_POLLING_MS
                                );
                                sleep(Duration::from_millis(DATA_DIR_POLLING_MS));
                            }
                        }
                    }
                }

                fn save_document(
                    &self,
                    _doc_id: &str,
                    header: &DesignComposeDefinitionHeader,
                    doc: &DesignComposeDefinition,
                ) -> Result<(), Error> {
                    self.fallback.save_document(_doc_id, header, doc)
                }
            }

            let fallback_loader =
                LocalDiskFigmaLoader::new(format!("{}/common/figma", options.res_base_dir));
            let document_loader = EmbeddedFigmaLoader { fallback: fallback_loader };

            let reducer_thread_handle =
                reducer.execute::<UiModelPresenter, _>(looper_tx.clone(), document_loader);
            log::info!("Reducer thread started. Background service initialization complete.");
            let display_init_thread_handle = {
                let all_displays = options.displays.clone();
                let looper_tx_clone = looper_tx.clone();
                let actions_tx_clone = actions_tx.clone();
                let performance_monitor_clone = performance_monitor.clone();
                let primary_doc_id =
                    options.splash_document_id.clone().unwrap_or(options.document_id.clone());

                Some(std::thread::spawn(move || {
                    const DRM_DEVICE_POLLING_INTERVAL_MS: u64 = 50;
                    const DRM_DEVICE_POLLING_TIMEOUT_MS: u64 = 10_000;

                    for (index, display_config) in all_displays.into_iter().enumerate() {
                        // Skip the primary display (index 0) because it is initialized
                        // synchronously in main.rs
                        if index == 0 {
                            continue;
                        }

                        let display_id =
                            har_platform_api::looper::DisplayId::new(display_config.id);
                        let path =
                            display_config.display_params.get("path").cloned().unwrap_or_default();

                        let looper_options = har_platform_api::looper::LooperOptions {
                            display_id: Some(display_id),
                            display_params: display_config.display_params.clone(),
                            width: display_config.width,
                            height: display_config.height,
                            dpi: display_config.dpi,
                            root_node_id: display_config.root_node_id.clone().unwrap_or_default(),
                            take_screenshots: false,
                            driverui_health_node_id: String::new(),
                        };

                        if let Err(e) =
                            performance_monitor_clone.wait_for_first_frame(&primary_doc_id)
                        {
                            log::warn!("Error waiting for primary display first frame: {:?}", e);
                        }

                        #[cfg(target_os = "android")]
                        {
                            log::info!(
                                "Waiting for display {:?} DRM node at {}...",
                                display_id,
                                path
                            );
                            let start_time = Instant::now();
                            let mut drm_ready = false;
                            while start_time.elapsed().as_millis() as u64
                                <= DRM_DEVICE_POLLING_TIMEOUT_MS
                            {
                                if std::path::Path::new(&path).exists()
                                    && std::fs::OpenOptions::new()
                                        .read(true)
                                        .write(true)
                                        .open(&path)
                                        .is_ok()
                                {
                                    drm_ready = true;
                                    break;
                                }
                                sleep(Duration::from_millis(DRM_DEVICE_POLLING_INTERVAL_MS));
                            }

                            if !drm_ready {
                                log::error!(
                                    "Timeout ({}ms) waiting for display {:?} DRM node at {}. \
                                     Exiting looper.",
                                    DRM_DEVICE_POLLING_TIMEOUT_MS,
                                    display_id,
                                    path
                                );
                                let _ = actions_tx_clone.send(Actions::CustomAction(
                                    CustomActions::DisplayError(format!(
                                        "Timeout waiting for DRM node at {}",
                                        path
                                    )),
                                ));
                                let _ = looper_tx_clone
                                    .send(har_platform_api::looper::LooperMessage::Exit);
                                continue;
                            }
                        }

                        let (response_sender, response_receiver) = std::sync::mpsc::channel();
                        if let Err(e) = looper_tx_clone.send(
                            har_platform_api::looper::LooperMessage::AddDisplay(
                                Box::new(looper_options),
                                response_sender,
                            ),
                        ) {
                            log::error!(
                                "Cannot send AddDisplay message for display: {:?}, error: {:?}",
                                display_id,
                                e
                            );
                            let _ =
                                looper_tx_clone.send(har_platform_api::looper::LooperMessage::Exit);
                            continue;
                        }

                        match response_receiver.recv() {
                            Ok(Ok(())) => {
                                log::info!("Successfully added display: {:?}", display_id);
                            }
                            Ok(Err(e)) => {
                                log::error!(
                                    "Failed to add display: {:?}, error: {:?}",
                                    display_id,
                                    e
                                );
                                let _ = actions_tx_clone.send(Actions::CustomAction(
                                    CustomActions::DisplayError(format!(
                                        "Failed to add display {:?}: {:?}",
                                        display_id, e
                                    )),
                                ));
                                let _ = looper_tx_clone
                                    .send(har_platform_api::looper::LooperMessage::Exit);
                            }
                            Err(e) => {
                                log::error!("Failed to receive response for AddDisplay: {:?}", e);
                                let _ = actions_tx_clone.send(Actions::CustomAction(
                                    CustomActions::DisplayError(format!(
                                        "Failed to receive response for AddDisplay {:?}",
                                        display_id
                                    )),
                                ));
                                let _ = looper_tx_clone
                                    .send(har_platform_api::looper::LooperMessage::Exit);
                            }
                        }
                    }
                }))
            };

            Self {
                _performance_monitor: performance_monitor,
                _pending_audio_manager: pending_audio_manager,
                reducer_thread_handle,
                splash_monitor_handle: _splash_monitor_handle,
                side_effects_thread,
                _display_init_thread_handle: display_init_thread_handle,
                service_thread_handles,
                user_input_service,
                _platform_audio_api_factory: Default::default(),
                _rpc_server_token: rpc_server_token,
            }
        })
    }

    /// Creates a user input service based on the enabled features.
    fn create_user_input_service(
        options: &HarryAppOptions,
        actions_tx: Sender<Actions<CustomActions>>,
    ) -> Option<Box<dyn RunningService>> {
        #[cfg(feature = "user-input-evdev")]
        {
            crate::evdev_service::create_user_input_service_evdev(options, actions_tx)
        }
        #[cfg(not(feature = "user-input-evdev"))]
        {
            let _ = options;
            let _ = actions_tx;
            None
        }
    }
}
