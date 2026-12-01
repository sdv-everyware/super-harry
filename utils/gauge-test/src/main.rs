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

//! A simple gauge test app.

use crate::actions::{TestAction, TestEvent};
use crate::presenter::UiModelPresenter;
use crate::resource_loader::ResourceManager;
use crate::state::State;
use crate::ui_event_listener::UiListener;
use crate::ui_model::UiModel;
use config::Display;
use har_platform_api::looper::{DisplayId, Looper, LooperOptions};
use harry::reducer::{Actions, DefaultReducer};

use customizations::AnimationSpec;
use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
use har_platform_api::commlib::api::DocumentSwitch;
use har_platform_api::commlib::responder::{ChannelResponder, ResponseMonitorThread};
use harry_animation::animations::Animations;
use harry_animation::api::RepeatType;
use harry_animation::smooth_animation::{Easing, SmoothAnimation};
use harry_app_utils::document_loader::{
    LocalDiskFigmaLoader, ShutdownOnGenericErrorResponseHandler,
};
use harry_app_utils::layout_helper::HarLayoutHelperManager;
use log::debug;
use log::info;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

mod actions;
mod config;
mod presenter;
mod resource_loader;
mod state;
mod ui_event_listener;
mod ui_model;

fn main() {
    har_log::init_logger("gui-playground-app");

    let args = config::get_commandline_args();

    let displays = config::get_display_config(&args);

    let (side_effects_tx, side_effects_rx) = channel();
    let _side_effects_thread_handle = thread::spawn(move || {
        for side_effect in side_effects_rx {
            debug!("Side effect received: {:?}", side_effect);
        }
    });

    let state = State::default();
    let display_root_node_map =
        displays.iter().map(|display| (display.id, display.root_node_id.clone())).collect();

    let ui_model = UiModel::new(display_root_node_map);
    let (actions_tx, actions_rx) = channel();
    // Enables animations
    let default_animation = AnimationSpec::new(
        None,
        Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(300),
            RepeatType::NoRepeat,
            Easing::linear(),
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
    );

    let actions = reducer.action_tx();

    let (looper_tx, looper_rx) = channel();
    let document_loader = LocalDiskFigmaLoader::new(args.data_path.clone());

    let mut looper = create_looper(displays, actions_tx.clone());

    let (cancellation_tx, cancellation_rx) = channel();

    looper
        .set_ui_event_listener(UiListener::new(reducer.action_tx(), cancellation_tx))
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

    actions
        .send(Actions::CustomAction(TestAction::SetMeterValue(0.0)))
        .expect("Cannot set initial meter value");

    // Start monitoring the document loading process and exit the app if it failed.
    let _document_load_response_monitor = ResponseMonitorThread::new(
        doc_load_response_rx,
        ShutdownOnGenericErrorResponseHandler::new(reducer_tx, looper_tx),
    )
    .spawn();

    let mut step = 0;

    let fake_actions = actions.clone();
    let _ = thread::spawn(move || {
        info!("Fake actions started.");
        loop {
            thread::sleep(Duration::from_secs(3));
            let msg = match step {
                0 => Some(Actions::CustomAction(TestAction::SetMeterValue(0.0))),
                1 => Some(Actions::CustomAction(TestAction::SetMeterValue(15.0))),
                2 => Some(Actions::CustomAction(TestAction::SetMeterValue(30.0))),
                3 => Some(Actions::CustomAction(TestAction::SetMeterValue(45.0))),
                4 => Some(Actions::CustomAction(TestAction::SetMeterValue(60.0))),
                5 => Some(Actions::CustomAction(TestAction::SetMeterValue(75.0))),
                6 => Some(Actions::CustomAction(TestAction::SetMeterValue(90.0))),
                7 => Some(Actions::CustomAction(TestAction::SetMeterValue(100.0))),
                _ => None,
            };

            if let Some(msg) = msg {
                info!("Sending demo action: {:?}", msg);
                if fake_actions.send(msg).is_err() {
                    info!("Error sending demo action");
                    return;
                }
            } else {
                info!("No message");
            }
            step = (step + 1) % 8;
            let msg = cancellation_rx.try_recv();
            match msg {
                Ok(()) | Err(TryRecvError::Disconnected) => {
                    info!("Canceled");
                    return;
                }
                Err(TryRecvError::Empty) => {
                    info!("cancellation_rx: {:?}", msg);
                }
            }
        }
    });

    looper.start(looper_rx).expect("Cannot start UI thread");

    reducer_thread_handle.join().expect("Error reported on the reducer thread.");
}

fn create_looper<ActionType: 'static + Send>(
    displays: Vec<Display>,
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
            root_node_id: String::new(),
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

fn init_reducer(
    displays: &[Display],
    app_state: State,
    ui_model: UiModel,
    side_effects_tx: Sender<TestEvent>,
    tx: Sender<Actions<TestAction>>,
    rx: Receiver<Actions<TestAction>>,
    default_animation_spec: Option<AnimationSpec>,
) -> DefaultReducer<
    State,
    TestAction,
    UiModel,
    TestEvent,
    Arc<DefaultPerformanceMonitor>,
    HarLayoutHelperManager,
> {
    let display_ids: Vec<DisplayId> = displays.iter().map(|display| display.id).collect();
    let mut layout_helper_manager =
        HarLayoutHelperManager::new().expect("Failed to create layout helper");
    resource_loader::ResourceManager::initialize_layout_helper(&mut layout_helper_manager).unwrap();
    DefaultReducer::new(
        app_state,
        ui_model,
        side_effects_tx,
        display_ids,
        tx,
        rx,
        default_animation_spec,
        None,
        Some(layout_helper_manager),
        2, // render_ahead_budget
    )
}
