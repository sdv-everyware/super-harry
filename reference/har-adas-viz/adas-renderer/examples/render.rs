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

use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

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

/// Application state for the interactive render example.
struct RenderApp {
    /// Start time of the application.
    start_time: Instant,
    /// Whether the camera should automatically move/rotate.
    move_camera: bool,
    /// Active OpenGL and windowing state once resumed.
    state: Option<RenderState>,
}

/// Holds initialized window, OpenGL context, and renderer state.
struct RenderState {
    /// The winit window instance.
    window: winit::window::Window,
    /// The surfman display server connection.
    _connection: Connection,
    /// The surfman hardware graphics device.
    device: surfman::Device,
    /// The active OpenGL context.
    context: surfman::Context,
    /// The ADAS 3D scene renderer.
    renderer: Renderer,
    /// Loaded 3D vehicle models.
    model: Vec<adas_renderer::RenderModel>,
    /// Specification for camera perspective and view matrix.
    camera_spec: CameraSpec,
    /// Bounding box X span for keyboard translation.
    dx: f32,
    /// Bounding box Z span for keyboard translation.
    dy: f32,
    /// True if the mouse button is currently held down.
    mouse_down: bool,
    /// Current mouse cursor coordinates.
    mouse_pos: (f32, f32),
    /// Mouse coordinates at start of drag.
    mouse_start: (f32, f32),
    /// Timestamp of the last rendered frame.
    last_frame: f32,
    /// X offset of the rendered vehicle.
    x: f32,
    /// Y offset of the rendered vehicle.
    y: f32,
    /// Number of vehicle models being rendered.
    count: usize,
    /// Color customizations for rendered models.
    colors: [Vec<MaterialCustomization<'static>>; 7],
    /// Timestamp when rendering loop began.
    render_start: Instant,
}

impl ApplicationHandler for RenderApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }

        let window_attributes = winit::window::Window::default_attributes()
            .with_title("renderer")
            .with_inner_size(winit::dpi::LogicalSize::new(1366.0, 768.0));

        let window = event_loop.create_window(window_attributes).unwrap();

        use winit::raw_window_handle::HasDisplayHandle;
        let connection = Connection::from_display_handle(window.display_handle().unwrap()).unwrap();

        let raw_handle = window.window_handle().unwrap().as_raw();
        let wl_surface_ptr = match raw_handle {
            RawWindowHandle::Wayland(handle) => handle.surface.as_ptr(),
            RawWindowHandle::Xlib(handle) => handle.window as *mut std::ffi::c_void,
            RawWindowHandle::Xcb(handle) => handle.window.get() as *mut std::ffi::c_void,
            _ => panic!("Unsupported window handle"),
        };
        // SAFETY: The display surface pointer obtained from the raw window handle is valid and remains active for the lifetime of the window.
        let native_widget = unsafe {
            connection.create_native_widget_from_ptr(
                wl_surface_ptr,
                euclid::default::Size2D::new(1366, 768),
            )
        };

        let adapter = connection.create_hardware_adapter().unwrap();
        let device = connection.create_device(&adapter).unwrap();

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
        let surface =
            device.create_surface(&context, SurfaceAccess::GPUOnly, surface_type).unwrap();
        device.bind_surface_to_context(&mut context, surface).unwrap();
        device.make_context_current(&context).unwrap();

        println!("Initialized OpenGL in {}ms", self.start_time.elapsed().as_millis());
        let base_path =
            if std::path::Path::new("service/harry-prebuilt/data/assets/common/adas").exists() {
                std::path::Path::new("service/harry-prebuilt/data/assets/common/adas")
            } else {
                std::path::Path::new("../../../service/harry-prebuilt/data/assets/common/adas")
            };

        let start_time = Instant::now();
        let mut renderer = Renderer::new(
            |symbol| device.get_proc_address(&context, symbol),
            io::BufReader::new(
                File::open(base_path.join("run/road_scene/field/ggx/specular.ktx2")).unwrap(),
            ),
            io::BufReader::new(
                File::open(base_path.join("run/road_scene/field/lambertian/diffuse.ktx2")).unwrap(),
            ),
            io::BufReader::new(File::open(base_path.join("run/road_scene/lut_ggx.bin")).unwrap()),
        )
        .unwrap();

        println!("Created renderer in {}ms", start_time.elapsed().as_millis());
        let start_time = Instant::now();

        let model = renderer
            .load_model_collection(io::BufReader::new(
                File::open(base_path.join("run/road_scene/visualization.modelcollection")).unwrap(),
            ))
            .unwrap();

        println!("Loaded model in {}ms", start_time.elapsed().as_millis());

        let width = 1366;
        let height = 768;
        let render_start = Instant::now();
        let mut camera_spec = CameraSpec::new(width as f32 / height as f32);
        let car_bounds = model[0].bounding_box();
        camera_spec.fit_view_to_bounds(&car_bounds.min, &car_bounds.max);

        let dx = car_bounds.max[0] - car_bounds.min[0];
        let dy = car_bounds.max[2] - car_bounds.min[2];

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

        self.state = Some(RenderState {
            window,
            _connection: connection,
            device,
            context,
            renderer,
            model,
            camera_spec,
            dx,
            dy,
            mouse_down: false,
            mouse_pos: (0.0, 0.0),
            mouse_start: (0.0, 0.0),
            last_frame: 0.0,
            x: 0.0,
            y: 0.0,
            count: 1,
            colors,
            render_start,
        });
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Some(state) = &mut self.state else {
            return;
        };

        match event {
            WindowEvent::Resized(size) => {
                state.camera_spec.set_aspect_ratio(size.width as f32 / size.height as f32);
                state.renderer.viewport(size.width, size.height);
            }
            WindowEvent::CloseRequested => {
                state.device.destroy_context(&mut state.context).unwrap();
                event_loop.exit();
            }
            WindowEvent::MouseInput { state: button_state, .. } => {
                state.mouse_down = button_state == ElementState::Pressed;
                if state.mouse_down {
                    state.mouse_start = state.mouse_pos;
                }
            }
            WindowEvent::CursorMoved {
                position: winit::dpi::PhysicalPosition { x, y }, ..
            } => {
                state.mouse_pos = (x as f32, y as f32);
                if state.mouse_down {
                    state.camera_spec.rotate(
                        (y as f32 - state.mouse_start.1) / 5.0,
                        (x as f32 - state.mouse_start.0) / 5.0,
                    );
                    state.mouse_start = state.mouse_pos;
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (_, wheel_dy) = match delta {
                    winit::event::MouseScrollDelta::LineDelta(ldx, ldy) => (ldx, ldy),
                    winit::event::MouseScrollDelta::PixelDelta(pos) => (pos.x as f32, pos.y as f32),
                };
                if wheel_dy > 0.0 {
                    state.camera_spec.zoom(-state.dx / 10.0);
                } else {
                    state.camera_spec.zoom(state.dx / 10.0);
                }
            }
            WindowEvent::KeyboardInput { event: key_event, .. } => {
                if key_event.state == ElementState::Pressed {
                    match key_event.physical_key {
                        PhysicalKey::Code(KeyCode::ArrowUp) => state.y += state.dy / 5.0,
                        PhysicalKey::Code(KeyCode::ArrowDown) => state.y -= state.dy / 5.0,
                        PhysicalKey::Code(KeyCode::ArrowLeft) => state.x += state.dx / 5.0,
                        PhysicalKey::Code(KeyCode::ArrowRight) => state.x -= state.dx / 5.0,
                        PhysicalKey::Code(KeyCode::Period) => state.count += 1,
                        PhysicalKey::Code(KeyCode::Comma) => state.count -= 1,
                        _ => (),
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = state.render_start.elapsed().as_secs_f32();

                if self.move_camera {
                    state.camera_spec.rotate(0.0, (now - state.last_frame) * 20.0);
                }
                state.last_frame = now;

                let camera = state.camera_spec.into_camera();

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
                for i in 1..state.model.len() {
                    let model_tx = glam::Mat4::from_translation(glam::Vec3::new(
                        -state.dx * (i + 1) as f32,
                        0.0,
                        0.0,
                    )) * glam::Mat4::from_scale(glam::Vec3::splat(
                        state.model[0].bounding_box().max[0] / state.model[i].bounding_box().max[0],
                    ));

                    render_commands.push(RenderCommand::Model {
                        model: &state.model[i],
                        transform: model_tx,
                        opacity: 0.2,
                        material: None,
                        node_customizations: None,
                    });
                }

                for i in 0..state.count {
                    render_commands.push(RenderCommand::Model {
                        model: &state.model[0],
                        transform: glam::Mat4::from_translation(glam::Vec3::new(
                            state.x + (i as f32) * state.dx,
                            0.0,
                            state.y,
                        )),
                        opacity: 1.0 - (i as f32 / state.count as f32),
                        material: Some(state.colors[i % state.colors.len()].clone().into()),
                        node_customizations: Some(tire_transforms.clone().into()),
                    });
                }

                state.renderer.draw(&camera, render_commands.as_slice());

                let mut surface =
                    state.device.unbind_surface_from_context(&mut state.context).unwrap().unwrap();
                #[allow(clippy::unnecessary_mut_passed)]
                state.device.present_surface(&mut state.context, &mut surface).unwrap();
                state.device.bind_surface_to_context(&mut state.context, surface).unwrap();
                state.window.request_redraw();
            }
            _ => (),
        }
    }
}

/// Entry point for the interactive render example.
///
/// Initializes a window, OpenGL context, and the ADAS renderer.
/// Enters a continuous event loop to update and draw the 3D scene.
fn main() {
    let start_time = Instant::now();
    let has_arg = |arg: &str| std::env::args().any(|a| &a == arg);
    let move_camera = !has_arg("--still");

    let event_loop = EventLoop::new().unwrap();
    let mut app = RenderApp { start_time, move_camera, state: None };

    event_loop.run_app(&mut app).unwrap();
}
