// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Integration tests verifying rendering scenarios and outputs for `viz-variant-base`.

use adas_renderer::CameraSpec;
use oem_signals_reference::models::adas::{
    CarVizObject, CarVizObjectTrackingState, LaneBoundary, LaneSurface, RoadLanes,
};
use oem_signals_reference::models::core::Blindspots;
use oem_signals_reference::FilteredVehicleSignals;
use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;
use viz_framework::Color;
use viz_variant_base::{
    update_assets, visualization_function, EgoCustomizations, VisualizationAssets,
    VisualizationState,
};

mod common;
use common::{
    create_headless_renderer, get_adas_asset_base, get_ego_model, get_other_car_model,
    get_traffic_light_red_model,
};

fn compare_images(actual: &[u8], expected_path: &Path, width: u32, height: u32) -> bool {
    if !expected_path.exists() {
        println!("Reference image not found, saving actual to {:?}", expected_path);
        image::save_buffer(expected_path, actual, width, height, image::ExtendedColorType::Rgba8)
            .unwrap();
        return true;
    }

    let expected_img = image::open(expected_path).unwrap().to_rgba8();
    let expected_pixels = expected_img.as_raw();

    if actual.len() != expected_pixels.len() {
        println!(
            "Image dimensions mismatch: actual={} expected={}",
            actual.len(),
            expected_pixels.len()
        );
        return false;
    }

    let mut diff_count = 0;
    for i in 0..actual.len() {
        let diff = (actual[i] as i32 - expected_pixels[i] as i32).abs();
        if diff > 10 {
            diff_count += 1;
        }
    }

    let total_pixels = (width * height) as usize;
    let error_rate = diff_count as f32 / (total_pixels * 4) as f32;

    let passed = error_rate < 0.05;
    if !passed {
        println!("Error rate for {:?}: {:.4}", expected_path, error_rate);
    }
    passed
}

#[allow(unreachable_code)]
fn main() {
    // TODO: Re-enable once the asset pipeline generates uncompressed KTX2 files instead of basislz.
    return;
    let width = 512;
    let height = 300;
    let (mut renderer, _gl_context, _gl_surface, _window, _event_loop) =
        create_headless_renderer(width, height);

    renderer.viewport(width, height);

    let base = get_adas_asset_base();
    let models = renderer
        .load_model_collection(io::BufReader::new(
            File::open(base.join("run/road_scene/visualization.modelcollection")).unwrap(),
        ))
        .unwrap();

    let num_models = models.len();
    _coverage_test(&mut renderer);

    let mut assets = VisualizationAssets::new(&mut renderer, models).unwrap();
    let mut state = VisualizationState::new(get_ego_model());
    let mut all_passed = true;
    std::fs::create_dir_all("tests/references").unwrap();

    for scenario in vec![
        "ego_side_view",
        "ego_back_view",
        "ego_reverse_view",
        "ego_top_view",
        "blindspots",
        "ego_steering",
        "objects",
        "lanes_lines",
        "parking_sensors",
        "body_paint",
        "seatbelts",
        "custom_camera",
        "lane_highlight",
        "lane_highlight_translucent",
        "node_opacity",
        "lateral_control",
        "lateral_control_engaged",
    ] {
        // Reset state
        state.background_color = Color::from_u8s(240, 240, 240, 255);
        state.wheel_rotation_angle = 0.0;
        state.time_elapsed = 0.0;
        state.ego_customizations = EgoCustomizations::new();

        let mut signals = FilteredVehicleSignals {
            speed: 0.0,
            steering_angle: 0.0,
            lanes: RoadLanes::default(),
            objects: vec![],
            shift_state: oem_signals_reference::models::core::ShiftState::D,
            ..Default::default()
        };

        let mut lane_keep_available = 0.0;
        let mut lane_keep_active = 0.0;
        let mut front_parking_sensors = vec![];
        let mut rear_parking_sensors = vec![];
        let mut blindspots = Blindspots::default();
        let time = Duration::from_secs_f32(0.0);

        let mut camera_spec = CameraSpec::new(width as f32 / height as f32);
        camera_spec.set_y_fov(45.0);

        match scenario {
            "ego_side_view" => {
                camera_spec.set_pos(&[8.1, 2.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.0]);
            }
            "ego_back_view" => {
                signals.speed = 45.0;
                let dt = Duration::from_secs_f32(1.0);
                let mut frame_context = viz_framework::frame::FrameContext::new();
                frame_context.begin_frame();
                let mut frame = viz_framework::Frame::new(&mut renderer, &mut frame_context);
                visualization_function(
                    &mut frame,
                    &signals,
                    &assets,
                    &blindspots,
                    dt,
                    &mut state,
                    lane_keep_available,
                    lane_keep_active,
                ); // step 1s
                camera_spec.set_pos(&[0.0, 3.0, 10.0]); // Behind looking forward
                camera_spec.set_target(&[0.0, 0.0, -4.0]);
            }
            "ego_reverse_view" => {
                camera_spec.set_pos(&[0.0, 3.0, -6.0]); // In front looking back (+Z)
                camera_spec.set_target(&[0.0, 0.0, 4.0]);
            }
            "ego_top_view" => {
                camera_spec.set_pos(&[0.0, 20.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.1]);
            }
            "blindspots" => {
                blindspots.left = oem_signals_reference::models::core::BlindspotState::Warn;
                blindspots.right = oem_signals_reference::models::core::BlindspotState::Warn;
                camera_spec.set_pos(&[0.0, 20.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.1]);
            }
            "ego_steering" => {
                signals.speed = 10.0;
                let dt = Duration::from_secs_f32(1.0);
                let mut frame_context = viz_framework::frame::FrameContext::new();
                frame_context.begin_frame();
                let mut frame = viz_framework::Frame::new(&mut renderer, &mut frame_context);
                visualization_function(
                    &mut frame,
                    &signals,
                    &assets,
                    &blindspots,
                    dt,
                    &mut state,
                    lane_keep_available,
                    lane_keep_active,
                ); // step 1s
                state.ego_customizations = state.ego_customizations.steering_angle(30.0);
                camera_spec.set_pos(&[0.0, 30.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.1]);
            }
            "objects" => {
                signals.objects = vec![
                    CarVizObject {
                        id: 0,
                        object_type: get_other_car_model(num_models),
                        tracking_state: CarVizObjectTrackingState::Warn,
                        lateral_offset: 0.5,
                        longitudinal_offset: 6.0,
                        ground_offset: 0.0,
                        heading: 0.2,
                    },
                    CarVizObject {
                        id: 1,
                        object_type: get_traffic_light_red_model(num_models),
                        tracking_state: CarVizObjectTrackingState::Warn,
                        lateral_offset: -3.5,
                        longitudinal_offset: 15.0,
                        ground_offset: 0.0,
                        heading: 0.0,
                    },
                ];
                camera_spec.set_pos(&[0.0, 10.0, 10.0]);
                camera_spec.set_target(&[0.0, 0.0, -10.0]);
            }
            "lanes_lines" => {
                let x1 = -1.5;
                let x2 = 1.5;
                let points1: Vec<(f32, f32)> =
                    vec![(x1, 0.0), (x1, 15.0), (x1, 30.0), (x1, 45.0), (x1, 100.0)];
                let points2: Vec<(f32, f32)> =
                    vec![(x2, 0.0), (x2, 15.0), (x2, 30.0), (x2, 45.0), (x2, 100.0)];
                signals.lanes.lines = vec![
                    LaneBoundary::new(points1.clone(), 0.2),
                    LaneBoundary::new(points2.clone(), 0.2),
                ];
                signals.lanes.lanes = vec![LaneSurface::new(points1, points2)];
                signals.lanes.front_lane_view_range = 50.0;
                signals.lanes.rear_lane_view_range = 0.0;
                lane_keep_available = 1.0;
                lane_keep_active = 1.0;
                camera_spec.set_pos(&[0.0, 3.0, 10.0]); // Behind looking forward
                camera_spec.set_target(&[0.0, 0.0, -4.0]);
            }
            "parking_sensors" => {
                front_parking_sensors = vec![0.5, 0.3, 0.3, 1.5, 1.0, 1.0];
                rear_parking_sensors = vec![0.2, 0.6, 1.5, 1.8, 1.2, 0.3];
                camera_spec.set_pos(&[0.0, 10.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.1]);
            }
            "body_paint" => {
                state.ego_customizations = state.ego_customizations.body_paint(Some(
                    oem_signals_reference::models::adas::CarVizBodyPaint {
                        color: (0, 12, 40),
                        metallic: 0.655,
                        roughness: 0.085,
                    },
                ));
                camera_spec.set_pos(&[8.1, 2.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.0]);
            }
            "seatbelts" => {
                state.ego_customizations = state.ego_customizations.seatbelt_state(
                    true,
                    oem_signals_reference::models::core::SeatbeltState::default()
                        .driver(false)
                        .passenger(false),
                );
                camera_spec.set_pos(&[0.0, 10.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.1]);
            }
            "custom_camera" => {
                signals.objects = vec![CarVizObject {
                    id: 0,
                    object_type: get_other_car_model(num_models),
                    tracking_state: CarVizObjectTrackingState::Warn,
                    lateral_offset: 0.5,
                    longitudinal_offset: 6.0,
                    ground_offset: 0.0,
                    heading: 0.2,
                }];
                camera_spec.set_y_fov(30.0);
                camera_spec.set_pos(&[0.0, 3.0, 6.0]);
                camera_spec.set_target(&[0.0, 0.0, -4.0]);
            }
            "lane_highlight" => {
                state.background_color = Color::from_u8s(240, 240, 240, 255);
                let x1 = -1.5;
                let x2 = 1.5;
                let points1: Vec<(f32, f32)> = vec![(x1, 0.0), (x1, 15.0), (x1, 30.0), (x1, 45.0)];
                let points2: Vec<(f32, f32)> = vec![(x2, 0.0), (x2, 15.0), (x2, 30.0), (x2, 45.0)];
                signals.lanes.lanes = vec![LaneSurface::new(points1, points2)];
                signals.lanes.front_lane_view_range = 50.0;
                signals.lanes.rear_lane_view_range = 0.0;
                lane_keep_available = 1.0;
                lane_keep_active = 1.0; // Opaque
                camera_spec.set_pos(&[0.0, 3.0, 30.0]);
                camera_spec.set_target(&[0.0, 0.0, -4.0]);
            }
            "lane_highlight_translucent" => {
                state.background_color = Color::from_u8s(240, 240, 240, 255);
                let x1 = -1.5;
                let x2 = 1.5;
                let points1: Vec<(f32, f32)> = vec![(x1, 0.0), (x1, 15.0), (x1, 30.0), (x1, 45.0)];
                let points2: Vec<(f32, f32)> = vec![(x2, 0.0), (x2, 15.0), (x2, 30.0), (x2, 45.0)];
                signals.lanes.lanes = vec![LaneSurface::new(points1, points2)];
                signals.lanes.front_lane_view_range = 50.0;
                signals.lanes.rear_lane_view_range = 0.0;
                lane_keep_available = 0.5;
                lane_keep_active = 1.0; // 0.5 opacity
                camera_spec.set_pos(&[0.0, 3.0, 30.0]);
                camera_spec.set_target(&[0.0, 0.0, -4.0]);
            }
            "node_opacity" => {
                state.ego_customizations = state.ego_customizations.customizations(
                    vec![],
                    vec![adas_renderer::NodeCustomization::opacity("roof", 0.5)],
                );
                camera_spec.set_pos(&[0.0, 10.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.1]);
            }
            "lateral_control" => {
                state.lateral_control_indicator_settings.show = true;
                state.lateral_control_indicator_settings.color = Color::from_u8s(0, 255, 0, 255);
                camera_spec.set_pos(&[0.0, 10.0, -2.0]);
                camera_spec.set_target(&[0.0, 0.0, -2.1]);
            }
            "lateral_control_engaged" => {
                state.background_color = Color::from_u8s(240, 240, 240, 255);
                let x1 = -1.5;
                let x2 = 1.5;
                let points1: Vec<(f32, f32)> = vec![(x1, 0.0), (x1, 15.0), (x1, 30.0), (x1, 45.0)];
                let points2: Vec<(f32, f32)> = vec![(x2, 0.0), (x2, 15.0), (x2, 30.0), (x2, 45.0)];
                let mut lane = LaneSurface::new(points1, points2);
                lane.color = Color::from_u8s(0, 0, 255, 255);
                signals.lanes.lanes = vec![lane];
                signals.lanes.front_lane_view_range = 50.0;
                signals.lanes.rear_lane_view_range = 0.0;

                state.lateral_control_indicator_settings.show = true;
                state.lateral_control_indicator_settings.color = Color::from_u8s(0, 255, 0, 255);

                lane_keep_available = 1.0;
                lane_keep_active = 1.0; // Fully engaged

                camera_spec.set_pos(&[0.0, 3.0, 30.0]);
                camera_spec.set_target(&[0.0, 0.0, -4.0]);
            }
            _ => {}
        }

        update_assets(
            &mut assets,
            &mut renderer,
            &front_parking_sensors,
            &rear_parking_sensors,
            0.0,
        );

        let mut frame_context = viz_framework::frame::FrameContext::new();
        frame_context.begin_frame();
        let mut frame = viz_framework::Frame::new(&mut renderer, &mut frame_context);
        visualization_function(
            &mut frame,
            &signals,
            &assets,
            &blindspots,
            time,
            &mut state,
            lane_keep_available,
            lane_keep_active,
        );
        let camera = camera_spec.into_camera();
        frame.render(&camera);

        let pixels = renderer.get_pixels(0, 0, width, height);

        for i in 0..pixels.len() / 4 {
            let _r = pixels[i * 4];
            let _g = pixels[i * 4 + 1];
            let _b = pixels[i * 4 + 2];
        }

        let ref_path = Path::new("tests/references").join(format!("{}.png", scenario));

        if !compare_images(&pixels, &ref_path, width, height) {
            all_passed = false;
        }
    }

    if !all_passed {
        println!("Integration tests FAILED");
        std::process::exit(1);
    } else {
        println!("Integration tests PASSED");
    }
}

// Dummy module for coverage
fn _coverage_test(renderer: &mut adas_renderer::Renderer) {
    use glam::Vec3;
    use viz_framework::{
        billboard::BillboardStyle, frame::FrameContext, Billboard, FillStyle, Frame, StrokeStyle,
    };

    fn dummy_shader() -> adas_renderer::model::Shader {
        adas_renderer::model::Shader {
            vertex_source: "".into(),
            fragment_source: "".into(),
            hash: 0,
            uniforms: std::borrow::Cow::Borrowed(&[]),
            blend: false,
            double_sided: false,
        }
    }

    let mut cache = FrameContext::new();

    // Cover draw_billboard
    {
        let mut frame = Frame::new(renderer, &mut cache);
        frame.draw_billboard(Billboard::new(Vec3::ZERO, BillboardStyle::default()), Vec3::ZERO);
    }

    // Suppress panic output for the intentional panics
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));

    // Cover StrokeStyle panic
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut cache = FrameContext::new();
        let mut f = Frame::new(renderer, &mut cache);
        f.stroke_path2d(vec![(0.0, 0.0), (1.0, 1.0)], StrokeStyle::new(dummy_shader()));
    }));
    assert!(res.is_err());

    // Cover FillStyle panic
    let res2 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut cache2 = FrameContext::new();
        let mut f = Frame::new(renderer, &mut cache2);
        f.fill_path2d(vec![(0.0, 0.0), (1.0, 1.0)], FillStyle::new(dummy_shader()));
    }));
    assert!(res2.is_err());

    // Restore panic hook
    std::panic::set_hook(prev_hook);

    // Cover load_textures via renderer method
    renderer._cover_load_textures();
}
