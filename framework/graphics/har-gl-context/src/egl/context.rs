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

use crate::egl::display::find_config;
use crate::egl::display::Display;
use crate::har_gl_error::HarGlError;
use crate::EGL;

#[rustfmt::skip]
const EGL_CONTEXT_ATTRS: [khronos_egl::Int; 3] = [
    khronos_egl::CONTEXT_MAJOR_VERSION, 3,
    khronos_egl::NONE,
];

/// Creates an OpenGL ES context on the given display, with no native surface.
///
/// A framebuffer must be created manually using a Texture, Renderbuffer, and/or EGLImage in order
/// to render anything). Requires the EGL_KHR_surfaceless_context and GL_OES_surfaceless_context
/// extensions to be supported by the platform.
///
/// The provided display must be properly opened and initialized. Every context made with
/// this function on one display uses the display's one config (`Display::context_config`).
pub fn create_surfaceless_context(display: &Display) -> Result<khronos_egl::Context, HarGlError> {
    let egl_config = display.context_config()?;
    let egl_context = EGL
        .create_context(display.as_egl_display(), egl_config, None, &EGL_CONTEXT_ATTRS)
        .map_err(HarGlError::prefixed_with("Error creating OpenGL ES context"))?;

    Ok(egl_context)
}

/// Attributes for a framebuffer config that requires support for a Pbuffer surface, along with
/// 32 bit RGBA color and 24 bit depth buffers with OpenGL ES 3.x, including MSAA.
#[rustfmt::skip]
const EGL_PBUFFER_CONFIG_ATTRS_MSAA: [khronos_egl::Int; 21] = [
    khronos_egl::SURFACE_TYPE, khronos_egl::PBUFFER_BIT,
    khronos_egl::RENDERABLE_TYPE, khronos_egl::OPENGL_ES3_BIT,
    khronos_egl::RED_SIZE, 8,
    khronos_egl::GREEN_SIZE, 8,
    khronos_egl::BLUE_SIZE, 8,
    khronos_egl::ALPHA_SIZE, 8,
    khronos_egl::DEPTH_SIZE, 24,
    khronos_egl::STENCIL_SIZE, 8,
    khronos_egl::SAMPLE_BUFFERS, 1,
    khronos_egl::SAMPLES, 4,
    khronos_egl::NONE,
];

/// Attributes for a framebuffer config that requires support for a Pbuffer surface, along with
/// 32 bit RGBA color and 24 bit depth buffers with OpenGL ES 3.x, excluding MSAA.
#[rustfmt::skip]
const EGL_PBUFFER_CONFIG_ATTRS_NO_MSAA: [khronos_egl::Int; 17] = [
    khronos_egl::SURFACE_TYPE, khronos_egl::PBUFFER_BIT,
    khronos_egl::RENDERABLE_TYPE, khronos_egl::OPENGL_ES3_BIT,
    khronos_egl::RED_SIZE, 8,
    khronos_egl::GREEN_SIZE, 8,
    khronos_egl::BLUE_SIZE, 8,
    khronos_egl::ALPHA_SIZE, 8,
    khronos_egl::DEPTH_SIZE, 24,
    khronos_egl::STENCIL_SIZE, 8,
    khronos_egl::NONE,
];

/// Generates a set of Attributes for a Pbuffer surface of the given size.
fn make_pbuffer_surface_attrs(width: i32, height: i32) -> Vec<khronos_egl::Int> {
    #[rustfmt::skip]
    let options =vec![
        khronos_egl::WIDTH, width as khronos_egl::Int,
        khronos_egl::HEIGHT, height as khronos_egl::Int,
        khronos_egl::NONE,
    ];
    options
}

/// Creates an EGL pixel buffer (Pbuffer) surface of the specified size along with an OpenGL ES 3.x
/// context to render to it.
///
/// The provided display must be properly opened and initialized.
pub fn create_pbuffer_context(
    display: &Display,
    width: i32,
    height: i32,
) -> Result<(khronos_egl::Context, khronos_egl::Surface), HarGlError> {
    let egl_display = display.as_egl_display();
    let egl_config = find_config(display, &EGL_PBUFFER_CONFIG_ATTRS_MSAA)
        .or_else(|_| find_config(display, &EGL_PBUFFER_CONFIG_ATTRS_NO_MSAA))?;

    let surface = EGL.create_pbuffer_surface(
        egl_display,
        egl_config,
        make_pbuffer_surface_attrs(width, height).as_slice(),
    )?;
    let egl_context = EGL
        .create_context(display.as_egl_display(), egl_config, None, &EGL_CONTEXT_ATTRS)
        .map_err(HarGlError::prefixed_with("Error creating EGL Context"))?;

    Ok((egl_context, surface))
}
