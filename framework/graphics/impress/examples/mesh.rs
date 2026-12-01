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

//! Custom mesh rendering demonstration example for the Impress graphics engine.

use impress::{
    normal_to_tangent, Float3, LightType, Mesh, MeshData, Node, VERTEX_ATTRIBUTE_COLOR,
    VERTEX_ATTRIBUTE_POSITION, VERTEX_ATTRIBUTE_TANGENTS, VERTEX_ATTRIBUTE_UV0,
    VERTEX_ATTRIBUTE_UV1,
};
use winit::event::{Event, WindowEvent};

#[path = "common/mod.rs"]
mod common;

/// Vertex structure matching FFI layout: Position + Tangents + Color + UV0 + UV1
#[repr(C)]
#[derive(Copy, Clone)]
struct Vertex {
    position: [f32; 3],
    tangents: [f32; 4],
    color: [f32; 4],
    uv0: [f32; 2],
    uv1: [f32; 2],
}

// SAFETY: Vertex is repr(C) and contains only primitive arrays which are Zeroable.
unsafe impl bytemuck::Zeroable for Vertex {}

// SAFETY: Vertex contains only primitives and contains no uninitialized padding bytes
// or internal pointers.
unsafe impl bytemuck::Pod for Vertex {}

fn get_tangent_quat(normal: [f32; 3]) -> [f32; 4] {
    let normal_f3 = Float3 { x: normal[0], y: normal[1], z: normal[2] };
    let q = normal_to_tangent(normal_f3);
    [q.x, q.y, q.z, q.w]
}

#[allow(clippy::too_many_arguments)]
fn push_solid_line(
    x: f32,
    half_w: f32,
    y: f32,
    max_z: f32,
    min_z: f32,
    normal: [f32; 3],
    color: [f32; 4],
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    v_count: &mut u32,
) {
    let tangents = get_tangent_quat(normal);
    vertices.push(Vertex {
        position: [x - half_w, y, min_z],
        tangents,
        color,
        uv0: [0.0, 0.0],
        uv1: [0.0, 0.0],
    });
    vertices.push(Vertex {
        position: [x + half_w, y, min_z],
        tangents,
        color,
        uv0: [0.0, 0.0],
        uv1: [0.0, 0.0],
    });
    vertices.push(Vertex {
        position: [x + half_w, y, max_z],
        tangents,
        color,
        uv0: [0.0, 0.0],
        uv1: [0.0, 0.0],
    });
    vertices.push(Vertex {
        position: [x - half_w, y, max_z],
        tangents,
        color,
        uv0: [0.0, 0.0],
        uv1: [0.0, 0.0],
    });

    indices.push(*v_count);
    indices.push(*v_count + 1);
    indices.push(*v_count + 2);
    indices.push(*v_count);
    indices.push(*v_count + 2);
    indices.push(*v_count + 3);

    *v_count += 4;
}

#[allow(clippy::too_many_arguments)]
fn push_dashed_line(
    x: f32,
    half_w: f32,
    y: f32,
    max_z: f32,
    min_z: f32,
    offset: f32,
    normal: [f32; 3],
    color: [f32; 4],
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    v_count: &mut u32,
) {
    let dash_len = 1.5;
    let gap_len = 2.0;
    let cycle = dash_len + gap_len;
    let tangents = get_tangent_quat(normal);
    for i in -3..15 {
        let z_start = -(i as f32) * cycle + offset;
        let z_end = z_start - dash_len;

        let z1 = z_start.clamp(max_z, min_z);
        let z2 = z_end.clamp(max_z, min_z);

        vertices.push(Vertex {
            position: [x - half_w, y, z1],
            tangents,
            color,
            uv0: [0.0, 0.0],
            uv1: [0.0, 0.0],
        });
        vertices.push(Vertex {
            position: [x + half_w, y, z1],
            tangents,
            color,
            uv0: [0.0, 0.0],
            uv1: [0.0, 0.0],
        });
        vertices.push(Vertex {
            position: [x + half_w, y, z2],
            tangents,
            color,
            uv0: [0.0, 0.0],
            uv1: [0.0, 0.0],
        });
        vertices.push(Vertex {
            position: [x - half_w, y, z2],
            tangents,
            color,
            uv0: [0.0, 0.0],
            uv1: [0.0, 0.0],
        });

        indices.push(*v_count);
        indices.push(*v_count + 1);
        indices.push(*v_count + 2);
        indices.push(*v_count);
        indices.push(*v_count + 2);
        indices.push(*v_count + 3);

        *v_count += 4;
    }
}

/// Returns a collection of vertices and indices representing road lines: (vertices, indices).
fn get_dashed_lanes_mesh(offset: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut v_count = 0;

    let y = 0.01;
    let half_w = 0.06;
    let max_z = -30.0;
    let min_z = 10.0;
    let normal = [0.0, 1.0, 0.0];
    let white = [1.0, 1.0, 1.0, 1.0];
    let yellow = [1.0, 1.0, 0.0, 1.0];

    // 1. Far Left Shoulder (Solid)
    push_solid_line(
        -4.5,
        half_w,
        y,
        max_z,
        min_z,
        normal,
        yellow,
        &mut vertices,
        &mut indices,
        &mut v_count,
    );
    // 2. Left Dash Lane (Dashed)
    push_dashed_line(
        -1.5,
        half_w,
        y,
        max_z,
        min_z,
        offset,
        normal,
        white,
        &mut vertices,
        &mut indices,
        &mut v_count,
    );
    // 3. Right Dash Lane (Dashed)
    push_dashed_line(
        1.5,
        half_w,
        y,
        max_z,
        min_z,
        offset,
        normal,
        white,
        &mut vertices,
        &mut indices,
        &mut v_count,
    );
    // 4. Far Right Shoulder (Solid)
    push_solid_line(
        4.5,
        half_w,
        y,
        max_z,
        min_z,
        normal,
        yellow,
        &mut vertices,
        &mut indices,
        &mut v_count,
    );

    (vertices, indices)
}

struct ExampleState {
    mesh_data: MeshData,
    mesh: Mesh,
    _road_node: Node,
    _light_node: Node,
}

fn main() {
    let start_time = std::time::Instant::now();
    let mut lanes_state: Option<ExampleState> = None;

    common::run_example("Impress Custom Mesh Preview", |event, app, _window_target| {
        match event {
            Event::Resumed if lanes_state.is_none() => {
                // Configure camera (driver seat POV)
                if let Some(camera_node) = app.view.get_camera_node() {
                    camera_node.set_local_position(Float3 { x: 0.0, y: 1.25, z: 0.5 });
                    camera_node.set_local_rotation(impress::glam_to_quat(
                        glam::Quat::from_rotation_x(-8.0f32.to_radians()),
                    ));
                }

                // Add a directional light so we can see the mesh shading clearly
                let light_node = app.view.create_node().expect("Failed to create light node");
                let light = light_node
                    .add_light(LightType::IMPRESS_LIGHT_DIRECTIONAL)
                    .expect("Failed to create light component");
                light.set_color(Float3 { x: 1.0, y: 1.0, z: 1.0 });
                light.set_intensity(300.0);

                // Rotate the light 60 degrees down (around X axis) to point forward-down.
                light_node.set_local_rotation(impress::glam_to_quat(glam::Quat::from_rotation_x(
                    60.0f32.to_radians(),
                )));

                // Generate initial dashed lanes mesh
                let (vertices, indices) = get_dashed_lanes_mesh(0.0);

                // Create MeshData staging buffers on CPU (with 64-byte stride)
                let flags = VERTEX_ATTRIBUTE_POSITION
                    | VERTEX_ATTRIBUTE_TANGENTS
                    | VERTEX_ATTRIBUTE_COLOR
                    | VERTEX_ATTRIBUTE_UV0
                    | VERTEX_ATTRIBUTE_UV1;
                let mesh_data =
                    MeshData::new(&app.view, vertices.len() as i32, indices.len() as i32, flags)
                        .expect("Failed to create CPU mesh data staging buffer");

                // Upload vertices & indices
                mesh_data.update_vertices(0, 0, &vertices);
                mesh_data.update_indices(0, &indices);

                // Create GPU Mesh from CPU MeshData
                let mesh = Mesh::new(&app.view, &mesh_data).expect("Failed to upload mesh to GPU");

                // Create Node and attach MeshRenderer component to draw it
                let road_node = app.view.create_node().expect("Failed to create road node");
                let renderer = road_node
                    .add_mesh_renderer(1)
                    .expect("Failed to attach mesh renderer component");
                renderer.set_mesh(&mesh, 0);

                // Load the unlit road lines material spec asynchronously
                use impress::material::{LightingModel, Spec};
                let spec = Spec {
                    lighting_model: LightingModel::IMPRESS_GLTF_MATERIAL_LIGHTING_MODEL_UNLIT,
                    ..Default::default()
                };

                if let Some(future) = app.view.load_gltf_material(spec) {
                    future.keep_alive_by_node(&road_node);
                    future.then(&app.view, move |result, _view| {
                        if let Ok(mat) = result {
                            if let Some(renderer) = road_node.get_mesh_renderer() {
                                renderer.set_material(&mat, 0);
                            }
                        } else {
                            eprintln!("Failed to load material: {:?}", result.err());
                        }
                    });
                }

                lanes_state = Some(ExampleState {
                    mesh_data,
                    mesh,
                    _road_node: road_node,
                    _light_node: light_node,
                });
            }
            Event::WindowEvent { event: WindowEvent::RedrawRequested, .. } => {
                if let Some(ref mut s) = lanes_state {
                    let elapsed = start_time.elapsed().as_secs_f32();
                    // Speed = 20 m/s. Cycle = 3.5m
                    let speed = 20.0;
                    let cycle = 3.5;
                    let offset = (elapsed * speed) % cycle;

                    let (vertices, indices) = get_dashed_lanes_mesh(offset);

                    s.mesh_data.update_vertices(0, 0, &vertices);
                    s.mesh_data.update_indices(0, &indices);
                    s.mesh.update(&s.mesh_data);

                    let now_ns = start_time.elapsed().as_nanos() as u64;
                    app.view.render_next_frame(now_ns.saturating_sub(16_666_666), now_ns);
                    app.window.request_redraw();
                }
            }
            Event::LoopExiting => {
                lanes_state = None;
            }
            _ => {}
        }
    });
}
