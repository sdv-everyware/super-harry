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

use crate::egl::display::Display;
use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;
use crate::EGL;
use std::sync::Arc;

/// Attributes for a framebuffer config that doesn't care what kind of surface will be created,
/// only that it supports 32 bit RGBA color, 24 bit depth buffers, with OpenGL ES 3.x.
#[rustfmt::skip]
const EGL_CONFIG_ATTRS: [khronos_egl::Int; 17] = [
    khronos_egl::SURFACE_TYPE, khronos_egl::DONT_CARE,
    khronos_egl::RENDERABLE_TYPE, khronos_egl::OPENGL_ES3_BIT,
    khronos_egl::RED_SIZE, 8,
    khronos_egl::GREEN_SIZE, 8,
    khronos_egl::BLUE_SIZE, 8,
    khronos_egl::ALPHA_SIZE, 8,
    khronos_egl::DEPTH_SIZE, 24,
    khronos_egl::STENCIL_SIZE, 8,
    khronos_egl::NONE,
];

#[rustfmt::skip]
const EGL_CONTEXT_ATTRS: [khronos_egl::Int; 3] = [
    khronos_egl::CONTEXT_MAJOR_VERSION, 3,
    khronos_egl::NONE,
];

/// The EGL extension that lets a context be current without a surface.
const SURFACELESS_CONTEXT_EXTENSION: &str = "EGL_KHR_surfaceless_context";

/// Finds the first framebuffer configuration with the highest number of samples.
fn find_msaa_config(
    display: &Display,
    config_attrs: &[khronos_egl::Int],
) -> Result<khronos_egl::Config, HarGlError> {
    let egl_display = display.as_egl_display();
    let config_count = EGL.matching_config_count(egl_display, config_attrs)?;
    log::debug!("Found {} available framebuffer configs", config_count);
    if config_count == 0 {
        return Err(HarGlError::new(
            ErrorKind::Egl,
            "Error choosing fb config: no config matching attributes",
        ));
    }

    let mut candidate_configs = Vec::with_capacity(config_count);
    EGL.choose_config(egl_display, config_attrs, &mut candidate_configs)?;

    // Select the first config with the maximum number of samples.
    let (config, _) = candidate_configs
        .iter()
        .map(|config| {
            let samples = EGL
                .get_config_attrib(egl_display, *config, khronos_egl::SAMPLES)
                .unwrap_or_else(|_| {
                    log::warn!("Failed to get number of samples from config");
                    0
                });
            (config, samples)
        })
        .reduce(|(best_config, best_samples), (current_config, current_samples)| {
            if current_samples > best_samples {
                (current_config, current_samples)
            } else {
                (best_config, best_samples)
            }
        })
        .unwrap();

    log::debug!(
        "Found framebuffer config:\n    \
        SURFACE_TYPE:    {}\n    \
        RENDERABLE_TYPE: {}\n    \
        RED_SIZE:        {}\n    \
        GREEN_SIZE:      {}\n    \
        BLUE_SIZE:       {}\n    \
        ALPHA_SIZE:      {}\n    \
        DEPTH_SIZE:      {}\n    \
        STENCIL_SIZE:    {}\n    \
        SAMPLE_BUFFERS:  {}\n    \
        SAMPLES:         {}\n",
        EGL.get_config_attrib(egl_display, *config, khronos_egl::SURFACE_TYPE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::RENDERABLE_TYPE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::RED_SIZE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::GREEN_SIZE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::BLUE_SIZE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::ALPHA_SIZE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::DEPTH_SIZE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::STENCIL_SIZE)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::SAMPLE_BUFFERS)?,
        EGL.get_config_attrib(egl_display, *config, khronos_egl::SAMPLES)?,
    );
    Ok(*config)
}

/// Creates an OpenGL ES context on the given display, with no native surface.
///
/// A framebuffer must be created manually using a Texture, Renderbuffer, and/or EGLImage in order
/// to render anything). Requires the EGL_KHR_surfaceless_context and GL_OES_surfaceless_context
/// extensions to be supported by the platform.
///
/// The provided display must be properly opened and initialized.
pub fn create_surfaceless_context(display: &Display) -> Result<khronos_egl::Context, HarGlError> {
    let egl_display = display.as_egl_display();
    let egl_config = find_msaa_config(display, &EGL_CONFIG_ATTRS)?;

    let egl_context = EGL
        .create_context(egl_display, egl_config, None, &EGL_CONTEXT_ATTRS)
        .map_err(HarGlError::prefixed_with("Error creating OpenGL ES context"))?;

    Ok(egl_context)
}

/// Whether the display supports the EGL extension `name`.
fn display_has_extension(display: &Display, name: &str) -> bool {
    EGL.query_string(Some(display.as_egl_display()), khronos_egl::EXTENSIONS)
        .map(|extensions| extensions.to_string_lossy().into_owned())
        .unwrap_or_default()
        .split_ascii_whitespace()
        .any(|extension| extension == name)
}

/// A GLES 3 context with no EGL surface, owning its EGLContext.
///
/// This is the building block of every context kind of this crate: it draws into
/// framebuffer objects that the owner makes. It keeps its display alive, and it destroys its
/// EGLContext when dropped, releasing it first if it is current on the calling thread.
pub struct SurfacelessContext {
    display: Arc<Display>,
    context: khronos_egl::Context,
}

impl SurfacelessContext {
    /// Creates the context on `display` and makes it current on the calling thread.
    ///
    /// Also loads the GL entry points if this is the first context of the process.
    pub fn new(display: Arc<Display>) -> Result<Self, HarGlError> {
        let context = create_surfaceless_context(&display)?;
        let surfaceless = SurfacelessContext { display, context };
        // SAFETY: The context was just created, no other thread knows it.
        unsafe { surfaceless.make_current()? };
        crate::load_gl_entry_points()?;
        Ok(surfaceless)
    }

    /// Makes the context current on the calling thread, with no draw or read surface.
    ///
    /// # Safety
    ///
    /// The context must not be current on another thread.
    pub unsafe fn make_current(&self) -> Result<(), HarGlError> {
        EGL.make_current(self.display.as_egl_display(), None, None, Some(self.context)).map_err(
            |error| {
                if display_has_extension(&self.display, SURFACELESS_CONTEXT_EXTENSION) {
                    HarGlError::new(
                        ErrorKind::Egl,
                        format!("Failed to make OpenGL ES context current: {}", error),
                    )
                } else {
                    HarGlError::new(
                        ErrorKind::NotFound,
                        format!(
                            "Failed to make a context current without a surface ({}), the \
                            display does not support {}",
                            error, SURFACELESS_CONTEXT_EXTENSION
                        ),
                    )
                }
            },
        )
    }

    /// Whether the context is current on the calling thread.
    pub fn is_current(&self) -> bool {
        EGL.get_current_context() == Some(self.context)
    }

    /// The display the context is made on.
    pub fn display(&self) -> &Arc<Display> {
        &self.display
    }

    /// The EGLContext handle.
    pub fn egl_context(&self) -> khronos_egl::Context {
        self.context
    }
}

impl Drop for SurfacelessContext {
    fn drop(&mut self) {
        let egl_display = self.display.as_egl_display();
        // Releasing only this context leaves another display's context current, if it is.
        if self.is_current() {
            if let Err(error) = EGL.make_current(egl_display, None, None, None) {
                log::error!("Failed to release the OpenGL ES context: {}", error);
            }
        }
        if let Err(error) = EGL.destroy_context(egl_display, self.context) {
            log::error!("Failed to destroy the OpenGL ES context: {}", error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egl::test_utils::setup;

    #[test]
    fn a_surfaceless_context_is_current_after_creation() {
        let _gl = setup();
        let display = Display::create_surfaceless().expect("Failed to open display");
        let context = SurfacelessContext::new(display.clone()).expect("Failed to create context");
        assert!(context.is_current());
        assert!(Arc::ptr_eq(context.display(), &display));
    }

    #[test]
    fn dropping_a_current_context_releases_it() {
        let _gl = setup();
        let display = Display::create_surfaceless().expect("Failed to open display");
        let context = SurfacelessContext::new(display).expect("Failed to create context");
        let handle = context.egl_context();
        drop(context);
        assert_ne!(EGL.get_current_context(), Some(handle));
    }

    #[test]
    fn dropping_a_context_leaves_another_one_current() {
        let _gl = setup();
        let display = Display::create_surfaceless().expect("Failed to open display");
        let first = SurfacelessContext::new(display.clone()).expect("Failed to create context");
        let second = SurfacelessContext::new(display).expect("Failed to create context");
        drop(first);
        assert!(second.is_current());
    }
}
