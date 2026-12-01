/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! Visual demonstration example for the Impress graphics engine.

use impress::{Float3, LightType, Node};
use impress_rs_bindgen as ffi;
use winit::event::{Event, WindowEvent};

#[path = "common/mod.rs"]
mod common;

struct ExampleState {
    anchor_node: Node,
    _light_node: Node,
}

fn main() {
    let start_time = std::time::Instant::now();
    let mut state: Option<ExampleState> = None;

    common::run_example("Visual Impress Example (GLX / FL1)", move |event, app, _window_target| {
        match event {
            Event::Resumed if state.is_none() => {
                // Configure camera viewpoint and projection
                if let Some(camera_node) = app.view.get_camera_node() {
                    camera_node.set_local_position(Float3 { x: 0.0, y: 2.0, z: 6.0 });
                    camera_node.set_local_rotation(impress::glam_to_quat(
                        glam::Quat::from_rotation_x(-18.4f32.to_radians()),
                    ));
                }

                // Load a 3D model and light to render something visible
                let anchor_node = app.view.create_node().expect("Failed to create anchor node");
                let light_node = app.view.create_node().expect("Failed to create light node");

                // Set up directional light source pointing forward-down the Z axis
                {
                    let light_comp = light_node
                        .add_light(LightType::IMPRESS_LIGHT_DIRECTIONAL)
                        .expect("Failed to add light component");
                    light_comp.set_color(Float3 { x: 1.0, y: 1.0, z: 1.0 });
                    light_comp.set_intensity(300.0);

                    // Rotate the light 60 degrees down (around X axis) to point forward-down.
                    light_node.set_local_rotation(impress::glam_to_quat(
                        glam::Quat::from_rotation_x(60.0f32.to_radians()),
                    ));
                }

                // Load and apply Image Based Lighting (IBL) environment
                let ibl_path = get_asset_url("examples/assets/ulmer_muenster_ibl.zip");
                if let Some(ibl_future) = app.view.load_image_based_lighting(&ibl_path) {
                    ibl_future.keep_alive_by_node(&anchor_node);
                    ibl_future.then(&app.view, move |result, view| match result {
                        Ok(ibl) => view.set_image_based_lighting(&ibl),
                        Err(err) => eprintln!("Failed to load IBL: {err}"),
                    });
                }

                // Load the sample ego-car model
                let model_path = get_asset_url(
                    "service/harry-prebuilt/data/assets/common/adas/build/road_scene/google_car/google_car.glb",
                );
                if let Some(future) = app.view.load_model(&model_path) {
                    future.keep_alive_by_node(&anchor_node);
                    future.then(&app.view, move |result, _view| {
                        if let Ok(model_node) = result {
                            model_node.set_parent(&anchor_node);
                            model_node.set_local_position(Float3 { x: 0.0, y: 0.0, z: 0.0 });
                            model_node.set_local_scale(Float3 { x: 1.0, y: 1.0, z: 1.0 });

                            if let Some(renderer) = model_node.get_gltf_renderer() {
                                let materials = renderer.get_materials_by_name();
                                if let Some(body_paint) = materials.get("body_paint") {
                                    body_paint.set_parameter_float4(
                                        "baseColorFactor",
                                        ffi::ImpressFloat4 { x: 1.0, y: 0.0, z: 0.0, w: 1.0 },
                                    );
                                }
                                if let Some(tire) = materials.get("Tire") {
                                    tire.set_parameter_float4(
                                        "baseColorFactor",
                                        ffi::ImpressFloat4 { x: 0.05, y: 0.05, z: 0.05, w: 1.0 },
                                    );
                                }
                            }
                        } else if let Err(err) = result {
                            eprintln!("Failed to load model: {err}");
                        }
                    });
                }

                state = Some(ExampleState { anchor_node, _light_node: light_node });
            }
            Event::WindowEvent { event: WindowEvent::RedrawRequested, .. } => {
                let Some(ref mut s) = state else {
                    return;
                };

                // Slowly rotate the car model around the Y axis
                let elapsed = start_time.elapsed().as_secs_f32();
                let angle = elapsed * 0.1745;
                s.anchor_node
                    .set_local_rotation(impress::glam_to_quat(glam::Quat::from_rotation_y(angle)));

                let now_ns = start_time.elapsed().as_nanos() as u64;
                app.view.render_next_frame(now_ns.saturating_sub(16_666_666), now_ns);
                app.window.request_redraw();
            }
            Event::LoopExiting => {
                state = None;
            }
            _ => {}
        }
    });
}

/// Resolves a relative path to an absolute file:// URL by checking typical running locations.
///
/// The `relative_path` should be specified relative to either the workspace root or the crate root.
/// The helper will search for the file relative to the CWD, using predefined directory offsets.
fn get_asset_url(relative_path: &str) -> String {
    let candidates = [
        // Direct path (works if CWD is the origin directory of the relative path)
        std::path::PathBuf::from(relative_path),
        // Workspace root to crate offset (CWD is workspace root, path is crate-relative)
        std::path::Path::new("framework/graphics/impress").join(relative_path),
        // Crate root to workspace offset (CWD is crate root, path is workspace-relative)
        std::path::Path::new("../../..").join(relative_path),
    ];

    for path in &candidates {
        if path.exists() {
            if let Ok(abs_path) = path.canonicalize() {
                return format!("file://{}", abs_path.to_string_lossy());
            }
        }
    }

    // Fallback: If not found, return the relative path with file:// scheme
    // so the loader fails with a standard resource error.
    format!("file://{}", relative_path)
}
