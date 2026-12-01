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

//! A reference application for the HAR (Harry) framework.
use crate::audio::initialization::initialize_audio_manager;
use crate::events::AppUiEventListener;
use harry_app_core::audio::dispatcher::AudioDispatcher;
use std::fmt::Debug;

use har_platform_api::looper::DisplayId;
use har_platform_api::looper::Looper;
use har_platform_api::looper::LooperOptions;

use har_audio::metadata::metadata_provider::AudioMetadataProvider;
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
use har_monitoring::har_performance_monitor::{HarPerformanceMonitor, Renderer};
use har_monitoring::monitoring::RendererPerformanceReport;
use har_monitoring::performance_logger::{
    AbstractPerformanceLogger, DefaultPerformanceLogger, PerformanceLogFormatter,
};
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::resource_manager::ResourceManager;
use har_types::resources::RawImageData;
use harry::reducer::Actions;
use harry_app_core::audio::assets::AppAudioAsset;
use harry_app_core::configuration::HarryAppOptions;
use harry_app_core::state::actions::CustomActions;
use harry_app_core::state::side_effects::CustomSideEffects;
use harry_app_core::test_log::TestLog;
use harry_app_core::user_input::{keyboard_to_vehicle_data, touch_handler};
use harry_app_core::{audio, configuration};
use harry_app_platform_specific::har_platform::audio::v2::PlatformAudioApiFactory;
use harry_app_platform_specific::har_platform::audio::v2::PlatformAudioDevice;
use harry_app_platform_specific::har_platform::audio::v2::PlatformFlushCompletionToken;
use harry_app_platform_specific::har_platform::audio::v2::PlatformPlaybackMetadata;
use harry_app_utils::resources::RendererManager;
use harry_test_log::TestHarnessLogger;
use log::info;

use services::Services;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod camera_data;
mod cmdline;
/// Application configuration defaults.
pub mod config_defaults;
#[cfg(feature = "user-input-evdev")]
mod evdev_service;
mod events;
mod external_render_service;
mod services;
mod vehicle_data;

/// Formats performance logs for the Harry application.
struct HarryPerformanceLogFormatter;

impl PerformanceLogFormatter for HarryPerformanceLogFormatter {
    fn format_log(&self, renderer_id: &Renderer, report: &RendererPerformanceReport) -> String {
        format!(
            "HAR perf renderer:{:?} actual fps: {}  latency_95p_ms: {} \
            effective fps: {}  1% low: {}",
            renderer_id,
            report.actual_frames_per_second,
            report.approx_95_percentile_latency_millis,
            report.effective_frame_rate,
            report.effective_one_percent_low_frame_rate,
        )
    }
}

const DRM_DEVICE_POLLING_INTERVAL_MS: u64 = 50;
const DRM_DEVICE_POLLING_TIMEOUT_MS: u64 = 10_000;

fn main() {
    #[cfg(target_os = "android")]
    let is_test_harness =
        rustutils::android::system_properties::read("ro.boot.sdv.harplatform.test_harness")
            .ok()
            .flatten()
            .is_some_and(|val| val == "1" || val == "true");
    #[cfg(not(target_os = "android"))]
    let is_test_harness = false;

    har_log::init_logger("harry-app");

    log::info!("Starting (Test Harness Mode: {}).", is_test_harness);

    // NOTE: Make sure performance monitor is instantiated as the first action, since this defines
    // the "app start" time, from which "first frame rendered" latency is measured.

    let test_harness_logger = TestHarnessLogger::new(is_test_harness);
    let performance_monitor = Arc::new(
        DefaultPerformanceMonitor::new(test_harness_logger)
            .expect("Error creating performance monitor."),
    );
    log::debug!("Initialized performance monitor.");
    let test_log = TestLog::new(is_test_harness);

    let cmd_options = <cmdline::HarryAppCmdLineOptions as clap::Parser>::parse();

    let options: harry_app_core::configuration::HarryAppOptions = {
        configuration::find_configuration(
            &cmd_options.config_file_path,
            cmd_options.res_base_dir.as_deref(),
        )
        .expect("Configuration not found.")
    };

    // Register display and document names with performance monitor
    for display in &options.displays {
        if let Some(name) = &display.name {
            performance_monitor.register_display_name(display.id, name.clone());
        }
    }
    if let Some(document_name) = &options.document_name {
        performance_monitor
            .register_document_name(options.document_id.clone(), document_name.clone());
    }
    if let Some(splash_doc) = &options.splash_document_id {
        if let Some(splash_document_name) = &options.splash_document_name {
            performance_monitor
                .register_document_name(splash_doc.clone(), splash_document_name.clone());
        }
    }

    // Channel to communicate with the looper
    let (looper_tx, looper_rx) = channel();

    // Create actions channel
    let (actions_tx, actions_rx) = channel();

    // Channels to forward ADAS data to the external renderer
    let (adas_tx, adas_rx) = channel::<CustomSideEffects>();

    let adas_channel = Some(adas_tx);

    let mut resource_manager = ResourceManager::new();
    let camera_resource_token = resource_manager
        .add_resource(RawImageData::default())
        .expect("Cannot register camera resource");
    log::info!("Created resource token for camera: {camera_resource_token:?}");

    let initialization_thread = Services::<_, PlatformAudioApiFactory, _, _, _, _>::initialize(
        options.clone(),
        performance_monitor.clone(),
        (actions_tx.clone(), actions_rx),
        looper_tx.clone(),
        camera_resource_token,
        adas_channel,
        test_log,
    );

    // UI Thread
    let displays = options.displays;

    let looper_options: Vec<LooperOptions> = displays
        .iter()
        .map(|display| LooperOptions {
            display_id: Some(DisplayId::new(display.id)),
            display_params: display.display_params.clone(),
            width: display.width,
            height: display.height,
            dpi: display.dpi,
            root_node_id: display.root_node_id.clone().unwrap_or_default(),
            take_screenshots: false,
            driverui_health_node_id: String::new(),
        })
        .collect();

    // Get list of renderer identifiers for performance logging.
    let mut renderers: Vec<Renderer> = looper_options
        .iter()
        .map(|opt| Renderer::DisplayId(opt.display_id.unwrap().get_raw_id()))
        .collect();

    if let Some(external_scenes) = &options.external_scenes {
        for scene in external_scenes {
            renderers.push(Renderer::ExternalContext(scene.id.clone()));
        }
    }

    // Configure the looper for each display.
    let mut looper_options = looper_options.into_iter();
    log::debug!("Looper options initialization complete.");
    let first_options =
        looper_options.next().expect("At least one display needs to be configured.");

    let first_path = first_options
        .display_params
        .get("path")
        .cloned()
        .expect("Missing DRM device path in configuration");

    let drm_path = std::path::Path::new(&first_path);
    let start_wait = Instant::now();
    while !drm_path.exists()
        || std::fs::OpenOptions::new().read(true).write(true).open(drm_path).is_err()
    {
        if start_wait.elapsed() > Duration::from_millis(DRM_DEVICE_POLLING_TIMEOUT_MS) {
            log::warn!("Timed out waiting for DRM device {:?}", drm_path);
            break;
        }
        std::thread::sleep(Duration::from_millis(DRM_DEVICE_POLLING_INTERVAL_MS));
    }

    let first_display_id = first_options.display_id.unwrap();

    let mut looper = harry_app_platform_specific::create_looper(
        first_options,
        RendererManager::new(resource_manager, options.fonts_path.clone()),
        harry::reducer::create_on_frame_complete_listener(actions_tx.clone()),
    )
    .expect("Cannot initialize renderer");
    let _primary_doc_id = options.splash_document_id.clone().unwrap_or(options.document_id.clone());
    let event_listener = create_event_listener(actions_tx.clone());
    looper.set_ui_event_listener(event_listener).expect("Cannot set UI event listener.");
    log::debug!("Looper initialization complete.");
    {
        // This assumes if there are multiple displays, that they are all driven by the same EGL
        // Display. If not, then multiple external renderers will be required in order to render
        // images to more than one display. This is because EGLImage instances are only valid
        // between contexts using the same EGL Display.
        let display_ptr = looper.get_egl_display(&first_display_id);

        let adas_asset_path = options
            .adas_viz_path
            .clone()
            .unwrap_or_else(|| format!("{}/common/adas", options.res_base_dir));

        // SAFETY: The display_ptr was fetched directly from the Looper via get_egl_display(),
        // which ensures that the display is valid.
        unsafe {
            let scenes = options.external_scenes.clone().filter(|scenes| !scenes.is_empty());

            if let Some(scenes) = scenes {
                let _ = external_render_service::start(
                    display_ptr,
                    looper_tx.clone(),
                    Arc::clone(&performance_monitor),
                    adas_asset_path,
                    scenes,
                    actions_tx.clone(),
                    Some(adas_rx),
                )
                .expect("Cannot start external render service");
            } else {
                log::info!(
                    "No external scenes found in config. \
                     Skipping external render service initialization."
                );
            }
        }
        log::debug!("Ego-car initialization complete");
    }
    log::debug!("Waiting for services to start.");
    // We can wait until this point for the background initialization thread to complete.
    // But here, we need the splash manager and everything else initialized.
    // This runs the initialization and display creation in parallel.
    let services: Services<
        Arc<DefaultPerformanceMonitor>,
        PlatformAudioApiFactory,
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        AudioMetadataProvider,
    > = initialization_thread.join().expect("Failed to initialize background services.");
    let _splash_monitor_handle = services.splash_monitor_handle;
    let reducer_thread_handle = services.reducer_thread_handle;
    let side_effects_thread = services.side_effects_thread;
    let display_init_thread_handle = services._display_init_thread_handle;
    let service_thread_handles = services.service_thread_handles;
    let evdev_service_option = services.user_input_service;

    let mut performance_logger: Arc<DefaultPerformanceLogger<HarryPerformanceLogFormatter>> =
        Arc::new(DefaultPerformanceLogger::new(
            performance_monitor.clone(),
            renderers,
            Arc::new(HarryPerformanceLogFormatter),
        ));
    performance_logger.start();

    log::debug!("Initialization complete. Starting rendering.");
    #[cfg(target_os = "android")]
    if let Err(e) = rustutils::android::system_properties::write("harplatform.grpc.started", "true")
    {
        log::error!("Failed to set harplatform.grpc.started: {:?}", e);
    }
    // Launch the looper.
    looper.start(looper_rx).expect("Cannot start UI thread");

    // The above call will never return, but if it does, we should wait for the
    // running threads to finish.
    let mut handles = vec![reducer_thread_handle];
    if let Some(side_effects_handle) = side_effects_thread {
        handles.push(side_effects_handle);
    }
    if let Some(display_init_handle) = display_init_thread_handle {
        handles.push(display_init_handle);
    }
    handles.into_iter().chain(service_thread_handles).for_each(|handle| {
        handle.join().unwrap();
    });

    if let Some(evdev_service) = evdev_service_option {
        let evdev_stop_result = evdev_service.stop();
        match evdev_stop_result {
            Ok(_) => info!("Stopped evdev service successfully."),
            Err(err) => info!("Stopped evdev service with errors {err:?}."),
        }
    }
    if let Err(e) = performance_logger.cancel() {
        log::error!("Failed to cancel performance logger: {:?}", e);
    }
}

fn initialize_audio<
    PlatformAudioApiFactory,
    PlatformAudioDevice,
    PlatformFlushCompletionToken,
    PlatformPlaybackMetadata,
    PerformanceMonitor,
    MetadataProvider,
>(
    options: &HarryAppOptions,
    performance_monitor: PerformanceMonitor,
    side_effects_tx: Sender<CustomSideEffects>,
    pending_audio_manager: harry_app_core::state::side_effects::PendingAudioManager<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        MetadataProvider,
    >,
) where
    PlatformAudioApiFactory: AudioApiFactory<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
    >,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
{
    let chimes_result = configuration::load_chime_config(options);
    if let Err(e) = chimes_result {
        log::warn!("Cannot load chime config: {:?}. Audio will be disabled.", e);
        return;
    }
    let chimes = chimes_result.unwrap();

    let dispatcher = AudioDispatcher::new(side_effects_tx.clone());
    let pending_audio = pending_audio_manager.clone();

    std::thread::spawn(move || {
        let audio_manager = match initialize_audio_manager::<
            PlatformAudioApiFactory,
            PlatformAudioDevice,
            PlatformFlushCompletionToken,
            PlatformPlaybackMetadata,
            PerformanceMonitor,
            MetadataProvider,
        >(chimes, Some(performance_monitor))
        {
            Ok(manager) => Some(Arc::new(manager)),
            Err(err) => {
                log::error!("Error instantiating audio manager {:?}", err);
                None
            }
        };

        if let Some(ref manager) = audio_manager {
            #[cfg(feature = "health-monitoring")]
            if let Err(err) = audio::health_reporting::start_audio_health_checker(
                Arc::clone(manager),
                std::time::Duration::from_secs(30),
            ) {
                log::error!("Error starting health monitoring thread {:?}", err);
            }

            let api_clone = Arc::clone(manager.api());
            if let Err(err) =
                audio::initialization::run_audio_initialization::<PlatformAudioApiFactory, _, _, _>(
                    &api_clone,
                )
            {
                log::warn!("Background volume setup warning: {:?}", err);
            }
            *pending_audio.write().expect(
                "Failed to acquire write lock on pending_audio_manager in background init",
            ) = Some(Arc::clone(manager));
            let _ = dispatcher.play_chime(AudioBus::Default, AppAudioAsset::WelcomeToHarry, None);
        }
    });
}

fn create_event_listener(sender: Sender<Actions<CustomActions>>) -> AppUiEventListener {
    let handler = touch_handler::AppPointerInputHandler::new(sender.clone());
    AppUiEventListener::new(
        sender,
        vec![Box::new(keyboard_to_vehicle_data::KeyboardToVehicleData::new()), Box::new(handler)],
    )
}
