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

//! Render Example
//!
//! This example provides a full interactive visualization using `winit` for windowing
//! and `surfman` for OpenGL context management.
//! It loads a 3D model, configures a camera, sets up rendering customizations,
//! and runs an event loop that continuously redraws the scene and handles user input.
#![allow(clippy::op_ref)]

use winit::event::{ElementState, Event, KeyboardInput, VirtualKeyCode, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};

use surfman::Connection;
use surfman::{declare_surfman, SurfaceAccess, SurfaceType};
use surfman::{ContextAttributeFlags, ContextAttributes, GLVersion};

use std::fs::File;
use std::io;
use std::time::Instant;

extern crate adas_renderer;
use adas_renderer::{
    model::Uniform, CameraSpec, MaterialCustomization, MaterialName, NodeCustomization,
    RenderCommand, Renderer,
};

declare_surfman!();

/// Entry point for the interactive render example.
///
/// Initializes a window, OpenGL context, and the ADAS renderer.
/// Enters a continuous event loop to update and draw the 3D scene.
fn main() {
    let start_time = Instant::now();
    let has_arg = |arg: &str| std::env::args().any(|a| &a == arg);
    let move_camera = !has_arg("--still");

    // Bring up OpenGL in a window
    let event_loop = EventLoop::new();

    let window = winit::window::WindowBuilder::new()
        .with_title("renderer")
        .with_inner_size(winit::dpi::LogicalSize::new(1366.0, 768.0))
        .build(&event_loop)
        .unwrap();

    let connection = Connection::from_winit_window(&window).unwrap();
    let native_widget = connection.create_native_widget_from_winit_window(&window).unwrap();
    let adapter = connection.create_hardware_adapter().unwrap();
    let mut device = connection.create_device(&adapter).unwrap();

    #[cfg(target_os = "macos")]
    let version = GLVersion::new(3, 3);
    #[cfg(not(target_os = "macos"))]
    let version = GLVersion::new(3, 0);

    let context_attributes = ContextAttributes {
        version,
        flags: ContextAttributeFlags::DEPTH | ContextAttributeFlags::STENCIL,
    };
    let context_descriptor = device.create_context_descriptor(&context_attributes).unwrap();

    let surface_type = SurfaceType::Widget { native_widget };
    let mut context = device.create_context(&context_descriptor, None).unwrap();
    let surface = device.create_surface(&context, SurfaceAccess::GPUOnly, surface_type).unwrap();
    device.bind_surface_to_context(&mut context, surface).unwrap();
    device.make_context_current(&context).unwrap();

    println!("Initialized OpenGL in {}ms", start_time.elapsed().as_millis());
    let start_time = Instant::now();

    let mut renderer = Renderer::new(
        |symbol| device.get_proc_address(&context, symbol),
        io::BufReader::new(File::open("resources/run/road_scene/field/ggx/specular.ktx2").unwrap()),
        io::BufReader::new(
            File::open("resources/run/road_scene/field/lambertian/diffuse.ktx2").unwrap(),
        ),
        io::BufReader::new(File::open("resources/run/road_scene/lut_ggx.bin").unwrap()),
    )
    .unwrap();

    println!("Created renderer in {}ms", start_time.elapsed().as_millis());
    let start_time = Instant::now();

    // If we load multiple models then shaders can be shared across them (but textures aren't shared between models).
    // Load the model.
    let model = renderer
        .load_model_collection(io::BufReader::new(
            File::open("resources/run/road_scene/visualization.modelcollection").unwrap(),
        ))
        .unwrap();

    println!("Loaded model in {}ms", start_time.elapsed().as_millis());

    let width = 1366;
    let height = 768;
    let render_start = Instant::now();
    let mut camera_spec = CameraSpec::new(width as f32 / height as f32);
    let car_bounds = model[0].bounding_box();
    camera_spec.fit_view_to_bounds(&car_bounds.min, &car_bounds.max);

    // Figure out the bounds to translate by when the keyboard is pressed.
    let dx = car_bounds.max[0] - car_bounds.min[0];
    let dy = car_bounds.max[2] - car_bounds.min[2];

    let mut mouse_down = false;
    let mut mouse_pos = (0.0, 0.0);
    let mut mouse_start = (0.0, 0.0);
    let mut last_frame = 0.0;

    let mut x = 0.0;
    let mut y = 0.0;
    let mut count = 1;

    // These customizations match the node names in the Jaguar CX-75 model
    // we have.
    let colors = [
        vec![MaterialCustomization {
            name: MaterialName::Specific("--none--"),
            uniforms: smallvec::smallvec![
                Uniform::BaseColorFactor([0.8, 0.8, 0.8, 1.0]),
                Uniform::MetallicFactor(1.0),
                Uniform::RoughnessFactor(0.0),
            ],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: smallvec::smallvec![
                Uniform::BaseColorFactor([0.8, 0.8, 0.8, 1.0]),
                Uniform::MetallicFactor(1.0),
                Uniform::RoughnessFactor(0.0),
            ],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Any,
            uniforms: smallvec::smallvec![
                Uniform::BaseColorFactor([0.1, 0.8, 0.2, 1.0]),
                Uniform::MetallicFactor(0.0),
                Uniform::RoughnessFactor(0.8),
            ],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: smallvec::smallvec![Uniform::BaseColorFactor([0.2, 0.1, 0.8, 1.0])],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: smallvec::smallvec![Uniform::BaseColorFactor([0.8, 0.1, 0.2, 1.0])],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: smallvec::smallvec![Uniform::BaseColorFactor([0.2, 0.8, 0.1, 1.0])],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: smallvec::smallvec![Uniform::BaseColorFactor([0.1, 0.2, 0.8, 1.0])],
        }],
    ];

    event_loop.run(move |event, _, control_flow| {
        if *control_flow == ControlFlow::Exit {
            return;
        }
        *control_flow = ControlFlow::Poll;
        match event {
            Event::LoopDestroyed => (),
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::Resized(size) => {
                    camera_spec.set_aspect_ratio(size.width as f32 / size.height as f32);
                    renderer.viewport(size.width, size.height);
                }
                WindowEvent::CloseRequested => {
                    // Cleanup -- no cleanup
                    device.destroy_context(&mut context).unwrap();
                    *control_flow = ControlFlow::Exit
                }
                WindowEvent::MouseInput { state, .. } => {
                    mouse_down = state == winit::event::ElementState::Pressed;
                    if mouse_down {
                        mouse_start = mouse_pos;
                    }
                }
                WindowEvent::CursorMoved {
                    position: winit::dpi::PhysicalPosition { x, y },
                    ..
                } => {
                    mouse_pos = (x, y);
                    if mouse_down {
                        camera_spec.rotate(
                            (y - mouse_start.1) as f32 / 5.0,
                            (x - mouse_start.0) as f32 / 5.0,
                        );
                        mouse_start = mouse_pos;
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let (_, wheel_dy) = match delta {
                        winit::event::MouseScrollDelta::LineDelta(ldx, ldy) => (ldx, ldy),
                        winit::event::MouseScrollDelta::PixelDelta(pos) => {
                            (pos.x as f32, pos.y as f32)
                        }
                    };
                    if wheel_dy > 0.0 {
                        camera_spec.zoom(-dx / 10.0);
                    } else {
                        camera_spec.zoom(dx / 10.0);
                    }
                }
                WindowEvent::KeyboardInput {
                    input:
                        KeyboardInput {
                            state: ElementState::Pressed, virtual_keycode: Some(key), ..
                        },
                    ..
                } => {
                    match key {
                        VirtualKeyCode::Up => y += dy / 5.0,
                        VirtualKeyCode::Down => y -= dy / 5.0,
                        VirtualKeyCode::Left => x += dx / 5.0,
                        VirtualKeyCode::Right => x -= dx / 5.0,
                        VirtualKeyCode::Period => count += 1,
                        VirtualKeyCode::Comma => count -= 1,
                        _ => (),
                    };
                }
                _ => (),
            },
            Event::RedrawRequested(_) => {
                let now = render_start.elapsed().as_secs_f32();

                if move_camera {
                    camera_spec.rotate(0.0, (now - last_frame) * 20.0);
                }
                last_frame = now;

                let camera = camera_spec.into_camera();

                let mut render_commands = Vec::new();
                render_commands.push(RenderCommand::Clear { r: 0.1, g: 0.1, b: 0.1, a: 1.0 });

                let angle = (now * 180.0) % 360.0; // 1 rotation every 2 seconds
                let tire_rotation = glam::Mat4::from_rotation_x(angle.to_radians());
                let back_rotation =
                    glam::Mat4::from_rotation_x((-(angle * 2.0) % 360.0).to_radians());
                let funny_rotation = glam::Mat4::from_rotation_y(angle.to_radians());
                let tire1_transform =
                    NodeCustomization::transform("tire_front_left", tire_rotation); // Front driver tire rotates
                let tire2_transform =
                    NodeCustomization::transform("tire_front_right", tire_rotation); // Front passenger tire rotates
                let tire3_transform = NodeCustomization::transform("tire_rear_left", back_rotation); // Rear driver tire rotates a bit faster
                let tire4_transform =
                    NodeCustomization::transform("tire_rear_right", funny_rotation); // Rear passenger tire rotates on the wrong axis!
                let tire_transforms =
                    vec![tire1_transform, tire2_transform, tire3_transform, tire4_transform];

                // Render all of the models contained in the file in a row;
                for i in 1..model.len() {
                    // Scale this model to have the same width (if it's centered) as the first model, and translate it
                    // so that it doesn't overlap.
                    let model_tx = glam::Mat4::from_translation(glam::Vec3::new(
                        -dx * (i + 1) as f32,
                        0.0,
                        0.0,
                    )) * glam::Mat4::from_scale(glam::Vec3::splat(
                        model[0].bounding_box().max[0] / model[i].bounding_box().max[0],
                    ));

                    render_commands.push(RenderCommand::Model {
                        model: &model[i],
                        transform: model_tx,
                        opacity: 0.2,
                        material: None,
                        node_customizations: None,
                    });
                }

                for i in 0..count {
                    render_commands.push(RenderCommand::Model {
                        model: &model[0],
                        transform: glam::Mat4::from_translation(glam::Vec3::new(
                            x + (i as f32) * dx,
                            0.0,
                            y,
                        )),
                        opacity: 1.0 - (i as f32 / count as f32),
                        material: Some(colors[i % colors.len()].clone().into()),
                        node_customizations: Some(tire_transforms.clone().into()),
                    });
                }

                renderer.draw(&camera, render_commands.as_slice());

                let mut surface =
                    device.unbind_surface_from_context(&mut context).unwrap().unwrap();
                #[allow(clippy::unnecessary_mut_passed)]
                device.present_surface(&mut context, &mut surface).unwrap();
                device.bind_surface_to_context(&mut context, surface).unwrap();
                window.request_redraw();
            }
            Event::MainEventsCleared => {}
            _ => (),
        }
    });
}
