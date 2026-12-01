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

//! An application to facilitate the development and testing of GUIs.

use crate::actions::{PlaygroundAction, PlaygroundEvents};
use crate::presenter::UiModelPresenter;
use crate::resource_loader::ResourceManager;
use crate::state::Gear;
use crate::state::{Scene, State};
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

use crate::images::{load_images, LoadedResource};

use customizations::AnimationSpec;
use customizations::ImageContentData;
use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
use har_platform_api::commlib::api::DocumentSwitch;
use har_platform_api::commlib::responder::{ChannelResponder, ResponseMonitorThread};
use har_platform_api::resource_manager::ResourceManager as ImpellerResourceManager;
use har_types::resources::RawImageData;
use har_user_input_evdev::EvdevService;
use harry_animation::animations::Animations;
use harry_animation::api::RepeatType;
use harry_animation::smooth_animation::{Easing, SmoothAnimation};
use harry_app_utils::document_loader::{
    LocalDiskFigmaLoader, ShutdownOnGenericErrorResponseHandler,
};
use harry_app_utils::layout_helper::HarLayoutHelperManager;
use log::debug;
use log::info;
use std::collections::HashMap;
use std::sync::mpsc::{self, channel, Receiver, Sender, TryRecvError};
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
mod images;
mod presenter;
mod resource_loader;
mod state;
mod ui_event_listener;
mod ui_model;

/// Formats performance logs for the GUI playground application.
struct PlaygroundPerformanceLogFormatter;

impl PerformanceLogFormatter for PlaygroundPerformanceLogFormatter {
    fn format_log(&self, renderer_id: &Renderer, report: &RendererPerformanceReport) -> String {
        format!(
            "Playground perf renderer:{:?} \\n            actual fps: {}  \\\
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
    #[cfg(feature = "harry-tracing")]
    harry_app_platform_specific::init_tracing().expect("Unable to initialize tracing");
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

    let state = State::default();
    let display_root_node_map =
        displays.iter().map(|display| (display.id, display.root_node_id.clone())).collect();

    let image_map_loaded = load_images(args.data_path.as_str()).expect("Failed to load images");
    let mut resource_manager = ImpellerResourceManager::new();
    let image_map = map_loaded_images(image_map_loaded, &mut resource_manager);

    let ui_model = UiModel::new(display_root_node_map, image_map);
    let (actions_tx, actions_rx) = channel();
    // Enables animations
    let default_animation = AnimationSpec::new(
        None,
        Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(600),
            RepeatType::NoRepeat,
            Easing::linear(),
        )),
    );
    let reducer_args = ReducerArgs {
        displays: &displays,
        app_state: state,
        ui_model,
        side_effects_tx,
        tx: actions_tx.clone(),
        rx: actions_rx,
        default_animation_spec: Some(default_animation),
        performance_monitor: performance_monitor.clone(),
    };
    let reducer = init_reducer(reducer_args);

    let actions = reducer.action_tx();

    let (looper_tx, looper_rx) = channel();
    #[cfg(feature = "harry-tracing")]
    let doc_loader_trace = span!(Level::TRACE, "document_loader").entered();
    let document_loader = LocalDiskFigmaLoader::new(args.data_path.clone());
    #[cfg(feature = "harry-tracing")]
    doc_loader_trace.exit();

    let renderers =
        displays.iter().map(|display| Renderer::DisplayId(display.id.get_raw_id())).collect();
    let mut looper = create_looper(&displays, resource_manager, actions_tx.clone());

    let (cancellation_tx, cancellation_rx) = mpsc::channel();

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
        .send(Actions::CustomAction(PlaygroundAction::StartScene(Scene::BeforeWelcome)))
        .expect("Cannot send initial welcome action");

    actions
        .send(Actions::CustomAction(PlaygroundAction::SwitchGear(Gear::P)))
        .expect("Cannot send initial gear action");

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

    let mut step = 0;

    let mut performance_logger: Arc<DefaultPerformanceLogger<PlaygroundPerformanceLogFormatter>> =
        Arc::new(DefaultPerformanceLogger::new(
            performance_monitor.clone(),
            renderers,
            Arc::new(PlaygroundPerformanceLogFormatter),
        ));
    performance_logger.start();

    let fake_actions = actions.clone();
    let _ = thread::spawn(move || {
        info!("Fake actions started.");
        loop {
            thread::sleep(Duration::from_secs(3));
            let msg = match step {
                0 => {
                    Some(Actions::CustomAction(PlaygroundAction::StartScene(Scene::BeforeWelcome)))
                }
                1 => Some(Actions::CustomAction(PlaygroundAction::StartScene(Scene::Closed))),
                2 => Some(Actions::CustomAction(PlaygroundAction::StartScene(Scene::Focus))),
                3 => Some(Actions::CustomAction(PlaygroundAction::StartScene(Scene::Open))),
                4 => Some(Actions::CustomAction(PlaygroundAction::SwitchGear(Gear::P))),
                5 => Some(Actions::CustomAction(PlaygroundAction::SwitchGear(Gear::R))),
                6 => Some(Actions::CustomAction(PlaygroundAction::SwitchGear(Gear::N))),
                7 => Some(Actions::CustomAction(PlaygroundAction::SwitchGear(Gear::D))),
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
    resource_manager: ImpellerResourceManager,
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
        ResourceManager::new(resource_manager),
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

struct ReducerArgs<'a> {
    displays: &'a [Display],
    app_state: State,
    ui_model: UiModel,
    side_effects_tx: Sender<PlaygroundEvents>,
    tx: Sender<Actions<PlaygroundAction>>,
    rx: Receiver<Actions<PlaygroundAction>>,
    default_animation_spec: Option<AnimationSpec>,
    performance_monitor: Arc<DefaultPerformanceMonitor>,
}

#[tracing::instrument(skip_all)]
fn init_reducer(
    args: ReducerArgs,
) -> DefaultReducer<
    State,
    PlaygroundAction,
    UiModel,
    PlaygroundEvents,
    Arc<DefaultPerformanceMonitor>,
    HarLayoutHelperManager,
> {
    let display_ids: Vec<DisplayId> = args.displays.iter().map(|display| display.id).collect();
    let layout_helper_manager =
        HarLayoutHelperManager::new().expect("Failed to create layout helper");
    DefaultReducer::new(
        args.app_state,
        args.ui_model,
        args.side_effects_tx,
        display_ids,
        args.tx,
        args.rx,
        args.default_animation_spec,
        Some(args.performance_monitor),
        Some(layout_helper_manager),
        2, // render_ahead_budget
    )
}

fn map_loaded_images(
    image_map_loaded: HashMap<String, LoadedResource>,
    resource_manager: &mut ImpellerResourceManager,
) -> HashMap<String, ImageContentData> {
    let mut image_map = HashMap::new();

    let (rasters, vectors): (Vec<_>, Vec<_>) = image_map_loaded
        .into_iter()
        .partition(|(_, resource)| matches!(resource, LoadedResource::Raster(_)));

    for (key, resource) in rasters {
        if let LoadedResource::Raster(img) = resource {
            if let Ok(token) = resource_manager.add_resource(RawImageData::new(
                img.as_bytes().to_vec(),
                img.width(),
                img.height(),
            )) {
                image_map.insert(key, ImageContentData::new(token, img.width(), img.height()));
            }
        }
    }

    for (key, resource) in vectors {
        if let LoadedResource::Vector(vector_image) = resource {
            // TODO(b/536029311): Casting to u32 here might lose precision for SVG assets
            // designed with fractional dimensions.
            let width = vector_image.width as u32;
            let height = vector_image.height as u32;
            if let Ok(token) = resource_manager.add_vector_resource(vector_image) {
                let content_data = ImageContentData::new(token, width, height);
                image_map.insert(key.clone(), content_data.clone());
                if let Some(stem) = key.strip_suffix(".svg") {
                    let png_key = format!("{}.png", stem);
                    if image_map.contains_key(&png_key) {
                        image_map.insert(png_key, content_data.clone());
                    }
                }
            }
        }
    }

    image_map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images::LoadedResource;
    use har_graphics_types::VectorImage;
    use std::collections::HashMap;

    #[test]
    fn test_map_loaded_images_svg_mapping_and_overwriting() {
        let mut resource_manager = ImpellerResourceManager::new();

        // 1. Create a dummy raster image (foo.png)
        let dummy_png = image::DynamicImage::ImageRgb8(image::RgbImage::new(10, 20));

        // 2. Create a dummy vector image (foo.svg)
        let dummy_svg = VectorImage { width: 30.0, height: 40.0, elements: vec![] };

        // 3. Put them into a loaded map
        let mut image_map_loaded = HashMap::new();
        image_map_loaded.insert("foo.png".to_string(), LoadedResource::Raster(dummy_png));
        image_map_loaded.insert("foo.svg".to_string(), LoadedResource::Vector(dummy_svg));

        // 4. Map them
        let image_map = map_loaded_images(image_map_loaded, &mut resource_manager);

        // 5. Verify results:
        // - "foo.svg" exists
        // - "foo.png" exists
        // - Both "foo.svg" and "foo.png" map to the SAME Vector resource token, NOT the raster one!
        // The width and height of both should be the vector's width and height (30 and 40).
        let svg_data = image_map.get("foo.svg").expect("foo.svg missing");
        let png_data = image_map.get("foo.png").expect("foo.png missing");

        assert_eq!(svg_data.width, 30);
        assert_eq!(svg_data.height, 40);
        assert_eq!(png_data.width, 30);
        assert_eq!(png_data.height, 40);

        assert_eq!(svg_data.id, png_data.id);

        // Ensure the token corresponds to a Vector resource in the resource manager
        let resource = resource_manager
            .get_resource(svg_data.id)
            .expect("Resource token not found in manager");
        assert!(matches!(resource, har_graphics_types::Resource::Vector(_)));
    }

    #[test]
    fn test_map_loaded_images_determinism() {
        // We will construct the inputs in all possible permutations of order
        // and verify that the output image_map is identical.

        let inputs = vec![
            (
                "foo.png".to_string(),
                LoadedResource::Raster(image::DynamicImage::ImageRgb8(image::RgbImage::new(
                    10, 20,
                ))),
            ),
            (
                "foo.svg".to_string(),
                LoadedResource::Vector(VectorImage { width: 30.0, height: 40.0, elements: vec![] }),
            ),
            (
                "bar.png".to_string(),
                LoadedResource::Raster(image::DynamicImage::ImageRgb8(image::RgbImage::new(
                    50, 60,
                ))),
            ),
        ];

        // Helper to generate all permutations of indices
        fn permute<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
            if items.is_empty() {
                return vec![vec![]];
            }
            let mut result = Vec::new();
            for i in 0..items.len() {
                let mut remaining = items.to_vec();
                let current = remaining.remove(i);
                for p in permute(&remaining) {
                    let mut perm = vec![current.clone()];
                    perm.extend(p);
                    result.push(perm);
                }
            }
            result
        }

        let permutations = permute(&inputs);
        assert_eq!(permutations.len(), 6);

        let mut expected_map: Option<HashMap<String, ImageContentData>> = None;

        for perm in permutations {
            let mut resource_manager = ImpellerResourceManager::new();
            let mut image_map_loaded = HashMap::new();
            for (key, resource) in perm {
                image_map_loaded.insert(key, resource);
            }

            let image_map = map_loaded_images(image_map_loaded, &mut resource_manager);

            // Verify basic expectations for each run
            assert!(image_map.contains_key("foo.png"));
            assert!(image_map.contains_key("foo.svg"));
            assert!(image_map.contains_key("bar.png"));

            let foo_svg = image_map.get("foo.svg").unwrap();
            let foo_png = image_map.get("foo.png").unwrap();
            let bar_png = image_map.get("bar.png").unwrap();

            // foo.png must be overwritten by foo.svg (width 30, height 40)
            assert_eq!(foo_svg.width, 30);
            assert_eq!(foo_svg.height, 40);
            assert_eq!(foo_png.width, 30);
            assert_eq!(foo_png.height, 40);
            assert_eq!(foo_svg.id, foo_png.id);

            // bar.png must remain raster (width 50, height 60)
            assert_eq!(bar_png.width, 50);
            assert_eq!(bar_png.height, 60);

            // Compare maps (we can't direct assert_eq the maps because tokens
            // are created in different ResourceManagers, but we can assert
            // their structure and relationship)
            if let Some(ref expected) = expected_map {
                // Ensure structure matches
                assert_eq!(image_map.len(), expected.len());
                for (k, val) in &image_map {
                    let exp_val = expected.get(k).unwrap();
                    assert_eq!(val.width, exp_val.width);
                    assert_eq!(val.height, exp_val.height);
                }

                // Ensure relative token identity matches
                let expected_foo_svg = expected.get("foo.svg").unwrap();
                let expected_foo_png = expected.get("foo.png").unwrap();
                let expected_bar_png = expected.get("bar.png").unwrap();

                assert_eq!(foo_svg.id == foo_png.id, expected_foo_svg.id == expected_foo_png.id);
                assert_ne!(foo_svg.id, bar_png.id);
                assert_ne!(expected_foo_svg.id, expected_bar_png.id);
            } else {
                expected_map = Some(image_map);
            }
        }
    }
}
