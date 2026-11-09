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

use crate::config_defaults::DOCUMENTS_PATH;
use crate::resources::RendererManager;
use customizations::render_customizations::NodeSizeOverride;
use customizations::{AnimationSpec, ImageContentData};
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_audio::AudioManager;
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
use harry_app_core::heartbeat_watchdog::HeartbeatWatchdog;
use harry_app_core::state::actions::CustomActions;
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
use harry_control_api::server::ServiceToken;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use task_scheduler::TaskScheduler;

/// A trait for services that can be stopped.
pub trait RunningService: Send {
    /// Stops the service.
    fn stop(self: Box<Self>) -> Result<(), String>;
}

/// Initializes services on a background thread.
pub struct Services<
    PerformanceMonitor: HarPerformanceMonitor + Clone + 'static,
    PlatformAudioApiFactory: AudioApiFactory<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>
        + Send
        + Sync
        + 'static,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
> {
    _performance_monitor: PerformanceMonitor,
    _audio_manager: Option<
        Arc<
            AudioManager<
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
                PerformanceMonitor,
                MetadataProvider,
            >,
        >,
    >,
    pub reducer_thread_handle: JoinHandle<()>,
    pub splash_manager:
        InitialDocumentManager<CustomActions, ShutdownOnGenericErrorResponseHandler<CustomActions>>,
    pub side_effects_thread: Option<JoinHandle<()>>,
    pub service_thread_handles: Vec<JoinHandle<()>>,
    pub user_input_service: Option<Box<dyn RunningService>>,
    pub _rpc_server_token: Option<Box<dyn ServiceToken>>,
    _platform_audio_api_factory: PhantomData<PlatformAudioApiFactory>,
}

impl<
        PerformanceMonitor: HarPerformanceMonitor + Clone + 'static,
        PlatformAudioApiFactory: AudioApiFactory<
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
            > + Send
            + Sync
            + 'static,
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        PlatformFlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    >
    Services<
        PerformanceMonitor,
        PlatformAudioApiFactory,
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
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
    ) -> JoinHandle<Self> {
        std::thread::spawn(move || {
            let audio_manager: Option<
                Arc<
                    AudioManager<
                        PlatformAudioDevice,
                        PlatformFlushCompletionToken,
                        PlatformPlaybackMetadata,
                        PerformanceMonitor,
                        MetadataProvider,
                    >,
                >,
            > = crate::initialize_audio::<
                PlatformAudioApiFactory,
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
                PerformanceMonitor,
                MetadataProvider,
            >(&options, performance_monitor.clone());
            log::info!("Audio manager initialization complete.");

            let localized_content_provider = Arc::new(Mutex::new(
                HarryLocalizedContentProvider::new(&PathBuf::from(&options.locales_path))
                    .expect("Cannot find locales."),
            ));
            log::info!("Localized content provider initialization complete.");

            // Channel to receive any custom side effects
            let (side_effects_tx, side_effects_rx): (
                Sender<CustomSideEffects>,
                Receiver<CustomSideEffects>,
            ) = channel();

            // Create initial app state
            let app_state = State::empty_state(DelayedActions::new(
                TaskScheduler::default(),
                actions_tx.clone(),
            ));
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

            // Create the UI model. It will be updated before rendering.
            let ui_model = UiModel::new(
                display_root_node_map,
                side_effects_tx.clone(),
                localized_content_provider,
                Some(NodeSizeOverride::new(
                    Some(options.displays[0].width as _),
                    Some(options.displays[0].height as _),
                )),
                camera_preview_placeholder,
            );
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

            let reducer = DefaultReducer::new(
                app_state,
                ui_model,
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
            );

            log::info!("Reducer initialization complete.");

            // Needs to be mut to allow features to be enabled.
            #[allow(unused_mut)]
            let mut service_thread_handles: Vec<JoinHandle<()>> = Vec::new();

            let mut rpc_server_token: Option<Box<dyn ServiceToken>> = None;

            use harry_app_core::data_channel::ChannelAdapter;
            use harry_control_api::server::DataService;
            use harry_control_api::server::ServiceToken;
            let listen_addresses = options.rpc_server_addresses.clone();
            log::info!("GRPC Server starting for address(es): {listen_addresses:?}");
            // Instantiate a platform-specific implementation
            #[cfg(not(soong))]
            let grpc = harry_tonic_server::TonicVehicleDataServer::new(listen_addresses)
                .expect("Cannot create grpc server");
            #[cfg(soong)]
            let grpc = harry_grpcio_server::HarGrpcioServer::new(listen_addresses)
                .expect("Cannot create grpc server");

            // Start the server.
            rpc_server_token.replace(
                grpc.start(HeartbeatWatchdog::new(ChannelAdapter::new(actions_tx.clone())))
                    .expect("Error starting the GRPC server"),
            );
            log::info!(
                "GRPC Server started. Status: {:?}",
                rpc_server_token.as_mut().map(|it| it.check_status())
            );

            #[cfg(target_os = "android")]
            {
                if let Err(e) = std::process::Command::new("setprop")
                    .arg("vendor.harplatform.grpc.started")
                    .arg("true")
                    .spawn()
                {
                    log::warn!("Failed to set vendor.harplatform.grpc.started: {}", e);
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
                            // We use the `ProcessFrameBufferAction` enum as a function to convert frame
                            // buffers to actions.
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
                        log::warn!("No camera is assigned to the rear; a camera preview will not be available.");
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
                    // We use the `ProcessFrameBufferAction` enum as a function to convert frame buffers
                    // to actions.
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

            // Start loading the splash screen then the main document.
            let splash_manager = InitialDocumentManager::load_document_with_splash_screen(
                options.splash_document_id,
                options.document_id.clone(),
                ShutdownOnGenericErrorResponseHandler::new(
                    reducer.action_tx().clone(),
                    looper_tx.clone(),
                ),
                reducer.action_tx(),
            )
            .expect("Failed to request document switch");
            log::info!("Splash manager initialization complete.");

            let side_effects_thread = {
                let side_effects_processor =
                    SideEffectsProcessor::new(side_effects_rx, audio_manager.clone());
                Some(side_effects_processor.execute::<PlatformAudioApiFactory>())
            };
            log::info!("Side effects processor thread started.");

            // Reducer thread
            let document_loader = LocalDiskFigmaLoader::new(DOCUMENTS_PATH.to_string());

            let reducer_thread_handle =
                reducer.execute::<UiModelPresenter, _>(looper_tx.clone(), document_loader);
            log::info!("Reducer thread started. Background service initialization complete.");
            Self {
                _performance_monitor: performance_monitor,
                _audio_manager: audio_manager,
                reducer_thread_handle,
                splash_manager,
                side_effects_thread,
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
