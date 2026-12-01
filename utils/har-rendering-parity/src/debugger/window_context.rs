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

use glutin::config::Config;
use glutin::config::ConfigTemplateBuilder;
use glutin::config::GlConfig;
use glutin::context::ContextApi;
use glutin::context::ContextAttributesBuilder;
use glutin::context::NotCurrentGlContext;
use glutin::context::PossiblyCurrentContext;
use glutin::display::GetGlDisplay;
use glutin::display::GlDisplay;
use glutin::surface::Surface;
use glutin::surface::WindowSurface;
use glutin_winit::DisplayBuilder;
use glutin_winit::GlWindow;
use har_platform_api::error::Error;
use winit::event_loop::EventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::Window;

/// Creates, and opens a new winit window, initializing GL contexts for it.
/// Returns context and surface for rendering to created window
pub fn create_window_with_gl(
    event_loop: &EventLoop<()>,
    width: u32,
    height: u32,
) -> Result<(Window, Surface<WindowSurface>, PossiblyCurrentContext), Error> {
    let window_attributes = Window::default_attributes()
        .with_inner_size(winit::dpi::PhysicalSize::new(width, height))
        .with_title("HAR Parity debugger");

    let display_builder = DisplayBuilder::new().with_window_attributes(Some(window_attributes));

    let (Some(window), gl_config) = display_builder
        .build(event_loop, ConfigTemplateBuilder::new(), choose_config)
        .map_err(|err| {
            Error::from(format!("Failed to set up winit/glutin window and display: {:?}", err))
        })?
    else {
        return Err(Error::from("Failed to set up winit/glutin window and display"));
    };

    let attrs = window
        .build_surface_attributes(<_>::default())
        .expect("Failed to build surface attributes");

    // SAFETY: The window creation and build_surface_attributes calls above succeeded,
    // so it's safe to use the RawWindowHandle in attrs to create a window surface.
    let gl_surface = unsafe {
        gl_config
            .display()
            .create_window_surface(&gl_config, &attrs)
            .map_err(|err| Error::from(format!("Failed to create window GL surface: {:?}", err)))?
    };

    // SAFETY: The window creation and build_surface_attributes calls above succeeded,
    // so it's safe to use the RawWindowHandle in attrs to create an OpenGL ES context.
    let not_current_context = unsafe {
        gl_config
            .display()
            .create_context(
                &gl_config,
                &ContextAttributesBuilder::new()
                    .with_context_api(ContextApi::Gles(None))
                    .build(window.window_handle().ok().map(|h| h.as_raw())),
            )
            .map_err(|err| Error::from(format!("Failed to create window GL context: {:?}", err)))?
    };
    let gl_context = not_current_context
        .make_current(&gl_surface)
        .map_err(|err| Error::from(format!("Failed to make GL context current: {:?}", err)))?;

    Ok((window, gl_surface, gl_context))
}

/// Find the config with the maximum number of samples in order to get the smoothest result.
fn choose_config(configs: Box<dyn Iterator<Item = Config> + '_>) -> Config {
    configs
        .reduce(|accum, config| {
            let transparency_check = config.supports_transparency().unwrap_or(false)
                & !accum.supports_transparency().unwrap_or(false);

            if transparency_check || config.num_samples() > accum.num_samples() {
                config
            } else {
                accum
            }
        })
        .expect("Error choosing config for GL initialization")
}
