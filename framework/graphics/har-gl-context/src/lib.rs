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

//! This crate provides an abstraction for creating and managing OpenGL contexts.

mod direct_rendering;
mod egl;
mod framebuffer;
mod gl_loader;

/// Provides OpenGL ES contexts intended for use by an external rendering
/// engine.
pub mod external_render_context;
mod har_gl_context;
mod har_gl_context_factory;
mod har_gl_context_manager;
mod har_gl_error;
mod har_gl_metrics;
mod surfaceless_context;
mod to_gbm_format;
/// The master's side of Wayland zones: a Wayland server whose clients are shown in document
/// nodes.
#[cfg(feature = "wayland")]
pub mod wayland_bridge;
#[cfg(feature = "wayland")]
mod wayland_surface;
mod window_surface;

// TODO(b/543561793): Rename Display to EglDevice/EglConnection to align
// with modern APIs and avoid naming collisions with std::fmt::Display. Remove
// this type alias when done.
pub use egl::display::Display as DisplayConnection;
pub use gl_loader::gl_entry_point_loads;
pub use gl_loader::load_gl_entry_points;
pub use har_gl_context::HarGlContext;
pub use har_gl_context::HarGlContextId;
pub use har_gl_context_factory::DefaultHarGlContextFactory;
pub use har_gl_context_manager::HarGlContextManager;
pub use har_gl_error::*;
pub use surfaceless_context::*;
pub use window_surface::*;
#[cfg(feature = "wayland")]
pub use wayland_surface::*;

pub use direct_rendering::drm_card::DrmCard;
pub use direct_rendering::drm_card::GbmDevice;
pub use direct_rendering::drm_card::SharedGbmDevice;
pub use direct_rendering::kms::DisplayInfo;
pub use direct_rendering::set_scanout_listener;
pub use direct_rendering::MergedCommit;
pub use direct_rendering::ScanoutListener;
pub use direct_rendering::ScanoutPlane;

/// The DRM device a display is shown on when its parameters name none: the first card with
/// connectors, or "/dev/dri/card0" (`DrmCard::default_display_path`).
pub fn default_display_device() -> String {
    DrmCard::default_display_path()
}

/// Returns a list of all displays (connectors) and their available information
/// for the DRM device at the specified path (e.g., "/dev/dri/card0").
pub fn get_available_displays(
    device_path: &str,
) -> std::result::Result<Vec<DisplayInfo>, crate::har_gl_error::HarGlError> {
    let device = direct_rendering::drm_card::DrmCard::open(device_path)?;
    direct_rendering::kms::get_available_displays(&device)
}

use crate::egl::gl_extensions::EglExtApi;
use crate::egl::gl_extensions::GlExtApi;
use crate::egl::library_loading::load_egl_libraries;

use log::warn;

#[macro_use]
extern crate lazy_static;

lazy_static! {
    static ref EGL: khronos_egl::DynamicInstance<khronos_egl::EGL1_5> =
        // # Safety: This assumes that the libEGL.so library loaded via
        // lazy_static is valid (this depends on packaging and runtime
        // conditions, which we can't check here).
        unsafe { load_egl_libraries().expect("Unable to load EGL") };

    static ref EGLEXT: EglExtApi =
        EglExtApi::init().expect("Unable to create bindings for required EGL extensions");

    static ref GLEXT: GlExtApi =
        GlExtApi::init().expect("Unable to create bindings for required OpenGL extensions");
}

/// Gets the process address for given GL function (or null_ptr if not existing).
pub fn get_gl_proc_address(name: &str) -> *const std::ffi::c_void {
    match EGL.get_proc_address(name) {
        Some(address) => address as *const std::ffi::c_void,
        None => {
            warn!("Error loading gl function {}", name);
            std::ptr::null_mut()
        }
    }
}
