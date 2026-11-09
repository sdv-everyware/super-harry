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
use crate::audio::welcome_chime::play_welcome_chime;
use crate::events::AppUiEventListener;
use std::fmt::Debug;

use config_defaults::RESOURCE_PATH;
use har_platform_api::looper::DisplayId;
use har_platform_api::looper::Looper;
use har_platform_api::looper::LooperOptions;

use har_audio::metadata::metadata_provider::AudioMetadataProvider;
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_audio::AudioManager;
use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
use har_monitoring::har_performance_monitor::{HarPerformanceMonitor, Renderer};
use har_monitoring::monitoring::RendererPerformanceReport;
use har_monitoring::performance_logger::{
    AbstractPerformanceLogger, DefaultPerformanceLogger, PerformanceLogFormatter,
};
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::resource_manager::ResourceManager;
use har_types::resources::RawImageData;
use harry::reducer::Actions;
use harry_app_core::configuration::HarryAppOptions;
use harry_app_core::state::actions::CustomActions;
use harry_app_core::user_input::{keyboard_to_vehicle_data, touch_handler};
use harry_app_core::{audio, configuration};
use harry_app_platform_specific::har_platform::audio::v2::PlatformAudioApiFactory;
use harry_app_platform_specific::har_platform::audio::v2::PlatformAudioDevice;
use harry_app_platform_specific::har_platform::audio::v2::PlatformFlushCompletionToken;
use harry_app_platform_specific::har_platform::audio::v2::PlatformPlaybackMetadata;
use log::info;
use resources::RendererManager;
use services::Services;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

mod camera_data;
mod cmdline;
/// Application configuration defaults.
pub mod config_defaults;
#[cfg(feature = "user-input-evdev")]
mod evdev_service;
mod events;
#[cfg(feature = "ego-car")]
mod external_render_service;
mod resources;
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

fn main() {
    har_log::init_logger("harry-app");
    log::debug!("Starting.");
    // NOTE: Make sure performance monitor is instantiated as the first action, since this defines
    // the "app start" time, from which "first frame rendered" latency is measured.
    let performance_monitor =
        Arc::new(DefaultPerformanceMonitor::new().expect("Error creating performance monitor."));
    log::debug!("Initialized performance monitor.");
    let options =
        configuration::find_configuration(cmdline::get_config_file_path().as_str(), RESOURCE_PATH)
            .expect("Configuration not found.");

    // Channel to communicate with the looper
    let (looper_tx, looper_rx) = channel();

    // Create actions channel
    let (actions_tx, actions_rx) = channel();

    let mut resource_manager = ResourceManager::new();
    let camera_resource_token = resource_manager
        .add_resource(RawImageData::default())
        .expect("Cannot register camera resource");
    log::info!("Created resource token for camera: {camera_resource_token:?}");

    let initialization_thread = Services::initialize(
        options.clone(),
        performance_monitor.clone(),
        (actions_tx.clone(), actions_rx),
        looper_tx.clone(),
        camera_resource_token,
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
    let renderers = looper_options
        .iter()
        .map(|opt| Renderer::DisplayId(opt.display_id.unwrap().get_raw_id()))
        .collect();

    // Configure the looper for each display.
    let mut looper_options = looper_options.into_iter();
    log::debug!("Looper options initialization complete.");
    let first_options =
        looper_options.next().expect("At least one display needs to be configured.");

    #[cfg(feature = "ego-car")]
    let first_display_id = first_options.display_id.unwrap();

    let mut looper = harry_app_platform_specific::create_looper(
        first_options,
        RendererManager::new(resource_manager, config_defaults::FONTS_PATH.to_string()),
    )
    .expect("Cannot initialize renderer");
    // Add any additional configured displays.
    looper_options.for_each(|options| {
        let id = options.display_id;
        looper.add_display(options).unwrap_or_else(|_| panic!("Cannot add display: {:?}.", id));
        log::debug!("Initialized display: {:?}", id);
    });
    let event_listener = create_event_listener(actions_tx.clone());
    looper.set_ui_event_listener(event_listener).expect("Cannot set UI event listener.");
    log::debug!("Looper initialization complete.");
    #[cfg(feature = "ego-car")]
    {
        // This assumes if there are multiple displays, that they are all driven by the same EGL
        // Display. If not, then multiple external renderers will be required in order to render
        // images to more than one display. This is because EGLImage instances are only valid
        // between contexts using the same EGL Display.
        let display_ptr = looper.get_egl_display(&first_display_id);

        let adas_asset_path = options
            .adas_viz_path
            .clone()
            .unwrap_or_else(|| format!("{}/common/adas", config_defaults::RESOURCE_PATH));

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
    let splash_manager = services.splash_manager;
    let reducer_thread_handle = services.reducer_thread_handle;
    let side_effects_thread = services.side_effects_thread;
    let service_thread_handles = services.service_thread_handles;
    let evdev_service_option = services.user_input_service;

    let mut performance_logger: Arc<DefaultPerformanceLogger<HarryPerformanceLogFormatter>> =
        Arc::new(DefaultPerformanceLogger::new(
            performance_monitor.clone(),
            renderers,
            Arc::new(HarryPerformanceLogFormatter),
        ));
    performance_logger.start();

    let _document_swap_join_handle = splash_manager.complete_document_swap();
    log::debug!("Initialization complete. Starting rendering.");
    // Launch the looper.
    looper.start(looper_rx).expect("Cannot start UI thread");

    // The above call will never return, but if it does, we should wait for the running threads to finish.
    let mut handles = vec![reducer_thread_handle];
    if let Some(side_effects_handle) = side_effects_thread {
        handles.push(side_effects_handle);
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
    PlatformAudioApiFactory: AudioApiFactory<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>,
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync,
    PlatformFlushCompletionToken: Debug,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
>(
    options: &HarryAppOptions,
    performance_monitor: PerformanceMonitor,
) -> Option<
    Arc<
        AudioManager<
            PlatformAudioDevice,
            PlatformFlushCompletionToken,
            PlatformPlaybackMetadata,
            PerformanceMonitor,
            MetadataProvider,
        >,
    >,
> {
    let audio_manager = {
        let chimes = configuration::load_chime_config(options).expect("Cannot load chime config.");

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
            };
            if let Err(err) = play_welcome_chime(manager) {
                log::error!("Error playing welcome chime {:?}", err);
            };
        }
        audio_manager
    };
    audio_manager
}

fn create_event_listener(sender: Sender<Actions<CustomActions>>) -> AppUiEventListener {
    AppUiEventListener::new(
        sender,
        vec![
            Box::new(keyboard_to_vehicle_data::KeyboardToVehicleData::new()),
            Box::new(touch_handler::AppPointerInputHandler::default()),
        ],
    )
}
