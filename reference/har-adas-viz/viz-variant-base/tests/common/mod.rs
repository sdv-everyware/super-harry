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

use std::fs::File;
use std::io;
use std::path::Path;

use adas_renderer::Renderer;
use glutin::context::{ContextAttributesBuilder, GlProfile};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use glutin::surface::SurfaceAttributesBuilder;
use glutin_winit::{DisplayBuilder, GlWindow};
use winit::event_loop::EventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::Window;

use oem_signals_reference::models::adas::CarVizObjectType;

/// Resolves the base asset path for ADAS rendering assets across different test runners (Soong vs Cargo).
pub fn get_adas_asset_base() -> &'static Path {
    if Path::new("service/harry-prebuilt/data/assets/common/adas").exists() {
        Path::new("service/harry-prebuilt/data/assets/common/adas")
    } else {
        Path::new("../../../service/harry-prebuilt/data/assets/common/adas")
    }
}

pub fn create_headless_renderer(
    width: u32,
    height: u32,
) -> (
    Renderer,
    glutin::context::PossiblyCurrentContext,
    glutin::surface::Surface<glutin::surface::WindowSurface>,
    winit::window::Window,
    EventLoop<()>,
) {
    let event_loop = EventLoop::new().unwrap();
    let window_attributes = Window::default_attributes()
        .with_visible(false)
        .with_inner_size(winit::dpi::LogicalSize::new(width as f32, height as f32));

    let template = glutin::config::ConfigTemplateBuilder::new();
    let display_builder = DisplayBuilder::new().with_window_attributes(Some(window_attributes));

    let (window, gl_config) = display_builder
        .build(&event_loop, template, |configs| {
            configs
                .reduce(
                    |accum, config| {
                        if config.num_samples() > accum.num_samples() {
                            config
                        } else {
                            accum
                        }
                    },
                )
                .unwrap()
        })
        .unwrap();

    let window = window.unwrap();
    let raw_window_handle = window.window_handle().ok().map(|h| h.as_raw());

    let context_attributes = ContextAttributesBuilder::new()
        .with_context_api(glutin::context::ContextApi::OpenGl(Some(glutin::context::Version::new(
            3, 3,
        ))))
        .with_profile(GlProfile::Core)
        .build(raw_window_handle);

    // SAFETY: Creating a context from a valid display and raw window handle is safe.
    let not_current_gl_context = unsafe {
        gl_config
            .display()
            .create_context(&gl_config, &context_attributes)
            .expect("failed to create context")
    };

    let attrs = window
        .build_surface_attributes(SurfaceAttributesBuilder::default())
        .expect("Failed to build surface attributes");

    // SAFETY: The window from which the raw window handle is obtained outlives the created
    // surface, as they are both owned by this function's scope.
    let gl_surface =
        unsafe { gl_config.display().create_window_surface(&gl_config, &attrs).unwrap() };

    let gl_context = not_current_gl_context.make_current(&gl_surface).unwrap();

    let base = get_adas_asset_base();

    let renderer = Renderer::new(
        |symbol| {
            let addr = std::ffi::CString::new(symbol).unwrap();
            gl_config.display().get_proc_address(&addr)
        },
        io::BufReader::new(
            File::open(base.join("run/road_scene/field/ggx/specular.ktx2"))
                .expect("Failed to open specular.ktx2"),
        ),
        io::BufReader::new(
            File::open(base.join("run/road_scene/field/lambertian/diffuse.ktx2"))
                .expect("Failed to open diffuse.ktx2"),
        ),
        io::BufReader::new(
            File::open(base.join("run/road_scene/lut_ggx.bin"))
                .expect("Failed to open lut_ggx.bin"),
        ),
    )
    .unwrap();

    (renderer, gl_context, gl_surface, window, event_loop)
}

pub fn get_ego_model() -> CarVizObjectType {
    CarVizObjectType {
        index: 0,
        width: 2.2,
        height: 1.5,
        length: 4.5,
        material_customizations: None,
        node_customizations: None,
        opacity: 1.0,
    }
}

#[allow(dead_code)]
pub fn get_other_car_model(num_models: usize) -> CarVizObjectType {
    CarVizObjectType {
        index: 1 % num_models,
        width: 2.13,
        height: 1.5,
        length: 4.5,
        material_customizations: None,
        node_customizations: None,
        opacity: 1.0,
    }
}

#[allow(dead_code)]
pub fn get_traffic_light_red_model(num_models: usize) -> CarVizObjectType {
    let index = if num_models > 24 { 24 } else { 0 };
    CarVizObjectType {
        index,
        width: 0.4,
        height: 1.0,
        length: 0.4,
        material_customizations: None,
        node_customizations: None,
        opacity: 1.0,
    }
}
