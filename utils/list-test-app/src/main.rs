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

//! A simple test app to work with lists.

use crate::presenter::UiModelPresenter;
use crate::resource_loader::ResourceManager;
use crate::state::State;
use crate::ui_event_listener::UiListener;
use crate::ui_model::UiModel;
use config::Display;
use har_monitoring::har_performance_monitor::Renderer;
use har_monitoring::monitoring::RendererPerformanceReport;
use har_monitoring::performance_logger::{
    AbstractPerformanceLogger, DefaultPerformanceLogger, PerformanceLogFormatter,
};
use har_platform_api::looper::{DisplayId, Looper, LooperOptions};
use harry::reducer::{Actions, DefaultReducer, InputDispatcherCallback};
use std::fmt::Debug;

use customizations::AnimationSpec;
use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
use har_platform_api::commlib::api::DocumentSwitch;
use har_platform_api::commlib::responder::{ChannelResponder, ResponseMonitorThread};
use har_user_input_evdev::EvdevService;
use harry::state::StateAction;
use harry_animation::animations::Animations;
use harry_animation::api::RepeatType;
use harry_animation::smooth_animation::{Easing, SmoothAnimation};
use harry_app_utils::document_loader::{
    LocalDiskFigmaLoader, ShutdownOnGenericErrorResponseHandler,
};
use harry_app_utils::layout_helper::HarLayoutHelperManager;
use log::debug;
use log::info;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
#[cfg(feature = "harry-tracing")]
use {
    tracing::{event, span, trace, Level},
    tracing_subscriber::prelude::*,
};

mod actions;
mod config;
mod presenter;
mod priority_set;
mod resource_loader;
mod state;
mod ui_event_listener;
mod ui_model;

/// Formats performance logs for the list tester application.
struct AppPerformanceLogFormatter;

impl PerformanceLogFormatter for AppPerformanceLogFormatter {
    fn format_log(&self, renderer_id: &Renderer, report: &RendererPerformanceReport) -> String {
        format!(
            "ListTest perf renderer:{:?} \\n            actual fps: {}  \\\
            latency_95p_ms: {} \\\n            effective fps: {} \\\n            1% low: {}",
            renderer_id,
            report.actual_frames_per_second,
            report.approx_95_percentile_latency_millis,
            report.effective_frame_rate,
            report.effective_one_percent_low_frame_rate,
        )
    }
}

fn main() {
    har_log::init_logger("gui-playground-app");

    let performance_monitor = Arc::new(
        DefaultPerformanceMonitor::new(harry_test_log::TestHarnessLogger::new(false))
            .expect("Error creating performance monitor."),
    );

    let args = config::get_commandline_args();

    let displays = config::get_display_config();

    let (side_effects_tx, side_effects_rx) = channel();
    let _side_effects_thread_handle = thread::spawn(move || {
        for side_effect in side_effects_rx {
            debug!("Side effect received: {:?}", side_effect);
        }
    });

    let state = State::new();
    let display_root_node_map =
        displays.iter().map(|display| (display.id, display.root_node_id.clone())).collect();

    let ui_model = UiModel::new(display_root_node_map);
    let (actions_tx, actions_rx) = channel();
    // Enables animations
    let default_animation = AnimationSpec::new(
        None,
        Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(400),
            RepeatType::NoRepeat,
            Easing::ease_in(),
        )),
    );
    let reducer = init_reducer(
        &displays,
        state,
        ui_model,
        side_effects_tx,
        actions_tx.clone(),
        actions_rx,
        Some(default_animation),
        performance_monitor.clone(),
    );

    let actions = reducer.action_tx();

    let (looper_tx, looper_rx) = channel();
    #[cfg(feature = "harry-tracing")]
    let doc_loader_trace = span!(Level::TRACE, "document_loader").entered();
    let document_loader = LocalDiskFigmaLoader::new(args.data_path.clone());
    #[cfg(feature = "harry-tracing")]
    doc_loader_trace.exit();

    let renderers =
        displays.iter().map(|display| Renderer::DisplayId(display.id.get_raw_id())).collect();
    let mut looper = create_looper(&displays, actions_tx.clone());

    looper
        .set_ui_event_listener(UiListener::new(reducer.action_tx()))
        .expect("Cannot set the UI event listener");

    let reducer_tx = reducer.action_tx();

    let reducer_thread_handle =
        reducer.execute::<UiModelPresenter, _>(looper_tx.clone(), document_loader);

    let (responder, doc_load_response_rx) = ChannelResponder::create_with_receiver();
    actions
        .send(Actions::SwapDocument(
            DocumentSwitch { document_id: args.document_id.clone() },
            responder,
        ))
        .expect("Cannot send document load action");

    // Start monitoring the document loading process and exit the app if it failed.
    let _document_load_response_monitor = ResponseMonitorThread::new(
        doc_load_response_rx,
        ShutdownOnGenericErrorResponseHandler::new(reducer_tx.clone(), looper_tx),
    )
    .spawn();

    let callback = InputDispatcherCallback::new(actions_tx.clone());
    let evdev_services: Vec<_> = displays
        .iter()
        .map(|display| {
            let callback = callback.clone();
            EvdevService::new(display.id, display.input_devices.clone(), move |input| {
                callback.process_input(input)
            })
        })
        .collect();

    let mut performance_logger: Arc<DefaultPerformanceLogger<AppPerformanceLogFormatter>> =
        Arc::new(DefaultPerformanceLogger::new(
            performance_monitor.clone(),
            renderers,
            Arc::new(AppPerformanceLogFormatter),
        ));
    performance_logger.start();

    looper.start(looper_rx).expect("Cannot start UI thread");
    for evdev_service in evdev_services {
        if let Ok(evdev_service) = evdev_service {
            info!("Stopped evdev service.");
            evdev_service.stop();
        } else if let Err(err) = evdev_service {
            log::warn!("Failed to start evdev service: {}", err);
        }
    }
    reducer_thread_handle.join().expect("Error reported on the reducer thread.");
    if let Err(e) = performance_logger.cancel() {
        log::error!("Failed to cancel performance logger: {:?}", e);
    }
}

#[tracing::instrument(skip_all)]
fn create_looper<ActionType: 'static + Send>(
    displays: &[Display],
    actions_tx: Sender<Actions<ActionType>>,
) -> impl Looper<ResourceManager> {
    let looper_options: Vec<LooperOptions> = displays
        .iter()
        .map(|display| LooperOptions {
            display_id: Some(display.id),
            display_params: display.display_params.clone(),
            width: display.width,
            height: display.height,
            dpi: display.dpi,
            root_node_id: display.root_node_id.clone(),
            take_screenshots: false,
            driverui_health_node_id: String::new(),
        })
        .collect();
    let mut looper_options = looper_options.into_iter();
    let first_options =
        looper_options.next().expect("At least one display needs to be configured.");
    let mut looper = harry_app_platform_specific::create_looper(
        first_options,
        ResourceManager,
        harry::reducer::create_on_frame_complete_listener(actions_tx),
    )
    .expect("Cannot initialize renderer");
    // Add any additional configured displays.
    looper_options.for_each(|options| {
        let id = options.display_id;
        looper.add_display(options).unwrap_or_else(|_| panic!("Cannot add display: {:?}.", id));
    });
    looper
}

#[allow(clippy::too_many_arguments)]
#[tracing::instrument(skip_all)]
fn init_reducer<ActionType: 'static + Debug + Send + StateAction<State, ()>>(
    displays: &[Display],
    app_state: State,
    ui_model: UiModel,
    side_effects_tx: Sender<()>,
    tx: Sender<Actions<ActionType>>,
    rx: Receiver<Actions<ActionType>>,
    default_animation_spec: Option<AnimationSpec>,
    performance_monitor: Arc<DefaultPerformanceMonitor>,
) -> DefaultReducer<
    State,
    ActionType,
    UiModel,
    (),
    Arc<DefaultPerformanceMonitor>,
    HarLayoutHelperManager,
> {
    let display_ids: Vec<DisplayId> = displays.iter().map(|display| display.id).collect();
    let layout_helper_manager =
        HarLayoutHelperManager::new().expect("Failed to create layout helper");
    DefaultReducer::new(
        app_state,
        ui_model,
        side_effects_tx,
        display_ids,
        tx,
        rx,
        default_animation_spec,
        Some(performance_monitor),
        Some(layout_helper_manager),
        2, // render_ahead_budget
    )
}
