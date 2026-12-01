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

use crate::HarGlError;
use crate::EGL;
use gl::types::GLuint;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use std::sync::OnceLock;

/// EGL enumeration for the Mesa surfaceless platform.
#[cfg(not(target_os = "android"))]
const EGL_PLATFORM_SURFACELESS_MESA: GLuint = 0x31DD;

/// EGL enumeration for the Android platform.
#[cfg(target_os = "android")]
const EGL_PLATFORM_ANDROID_KHR: GLuint = 0x3141;

static DISPLAY_REF_COUNTS: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();

fn get_display_counts() -> &'static Mutex<HashMap<usize, usize>> {
    DISPLAY_REF_COUNTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// A reference-counted connection wrapper around an EGL display.
///
/// Automatically terminates the EGL display connection on drop when the
/// reference count reaches zero.
#[derive(Debug, Clone)]
pub struct Display {
    display: khronos_egl::Display,
}

impl Display {
    /// Creates a Display from an existing khronos_egl::Display.
    ///
    /// Assumes that the provided egl_display is valid.
    pub fn from_egl_display(egl_display: khronos_egl::Display) -> Arc<Display> {
        let ptr = egl_display.as_ptr() as usize;
        *get_display_counts().lock().unwrap().entry(ptr).or_insert(0) += 1;
        Arc::new(Display { display: egl_display })
    }

    /// Creates a surfaceless display (capable of generating contexts that don't require a native
    /// surface) using either the Mesa or Android native platform.
    pub fn create_surfaceless() -> Result<Arc<Display>, HarGlError> {
        #[cfg(not(target_os = "android"))]
        return crate::egl::display::Display::create_platform(EGL_PLATFORM_SURFACELESS_MESA);
        #[cfg(target_os = "android")]
        return crate::egl::display::Display::create_platform(EGL_PLATFORM_ANDROID_KHR);
    }

    /// Creates a Display for the given NativeDisplayType.
    ///
    /// Pass `khronos_egl::DEFAULT_DISPLAY` as the native_display parameter to get the default
    /// display for the current platform.
    ///
    /// On Android, falls back to the Android platform display if the given NativeDisplayType
    /// fails to open.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided native_display is valid.
    pub unsafe fn create_native(
        native_display: khronos_egl::NativeDisplayType,
    ) -> Result<Arc<Display>, HarGlError> {
        // SAFETY: 'native_display' must be verified as a valid value by the caller.
        // In this situation, the caller has obtained the value from a valid GBM device.
        if let Some(egl_display) = unsafe { EGL.get_display(native_display) } {
            let display = crate::egl::display::Display::from_egl_display(egl_display);
            display.initialize()?;
            return Ok(display);
        }

        #[cfg(target_os = "android")]
        {
            // Getting EGL display through the GBM device handle fails on SDVM,
            // so if no display was obtained we try to get the default platform display.
            log::info!(
                "Error getting EGL display from GBM Device, Trying Android platform extension"
            );
            crate::egl::display::Display::create_platform(EGL_PLATFORM_ANDROID_KHR)
        }

        #[cfg(not(target_os = "android"))]
        return Err(HarGlError::new(crate::ErrorKind::Egl, "Failed to open native display"));
    }

    /// Creates a Display from the default display for the given platform.
    pub fn create_platform(platform: khronos_egl::Enum) -> Result<Arc<Display>, HarGlError> {
        // SAFETY: `get_platform_display` is called with known safe default values, except
        // for the `platform` value, which is passed in. The eglGetPlatformDisplay spec indicates
        // that it is tolerant of invalid platform values, simply returning no display in such
        // cases.
        unsafe {
            let platform_display = EGL
                .get_platform_display(
                    platform,
                    khronos_egl::DEFAULT_DISPLAY,
                    &[khronos_egl::ATTRIB_NONE],
                )
                .map_err(HarGlError::prefixed_with("Unable to get platform display"))?;
            let display = crate::egl::display::Display::from_egl_display(platform_display);
            display.initialize()?;
            Ok(display)
        }
    }

    /// Creates a Display from a specific native display pointer for the given platform.
    pub fn create_platform_with_display(
        platform: khronos_egl::Enum,
        native_display: har_platform_api::looper::HarGlDisplay,
    ) -> Result<Arc<Display>, HarGlError> {
        // SAFETY: The caller guarantees validity via the HarGlDisplay unforgeable token.
        unsafe {
            let platform_display = EGL
                .get_platform_display(
                    platform,
                    native_display.as_ptr() as *mut c_void,
                    &[khronos_egl::ATTRIB_NONE],
                )
                .map_err(HarGlError::prefixed_with("Unable to get platform display"))?;
            let display = Display::from_egl_display(platform_display);
            display.initialize()?;
            Ok(display)
        }
    }

    fn initialize(&self) -> Result<(), HarGlError> {
        let (major, minor) = EGL
            .initialize(self.display)
            .map_err(HarGlError::prefixed_with("Failed to initialize display"))?;
        log::info!("Initialized EGL display connection, EGL version {}.{}", major, minor);
        Ok(())
    }

    /// Returns the underlying raw EGL display handle.
    pub fn as_egl_display(&self) -> khronos_egl::Display {
        self.display
    }

    /// Returns the underlying raw EGL display pointer as a C void pointer.
    pub fn as_ptr(&self) -> *const c_void {
        self.display.as_ptr()
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let ptr = self.display.as_ptr() as usize;
        let mut counts = get_display_counts().lock().unwrap();
        if let Some(count) = counts.get_mut(&ptr) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&ptr);
                match EGL.terminate(self.display) {
                    Ok(()) => log::info!("Terminated EGL display connection"),
                    Err(error) => {
                        log::error!("Failed to terminate EGL Display connection, {}", error)
                    }
                }
            } else {
                log::debug!("EGL display reference count decremented to {}", count);
            }
        }
    }
}

// // SAFETY: The opaque handle used by the platform to identify an EGL Display
// is thread-safe, despite it being typed as a C void pointer.
//
// According to the EGL spec, multiple calls made to eglGetDisplay or
// eglGetPlatformDisplay with the same parameters will always return the same
// EGLDisplay handle, so passing the handle between threads is the equivalent of
// opening a duplicate of the same display in a second thread.
//
// Multiple calls to initialize the display are permitted (any calls after the
// first are effectively no-ops).
//
unsafe impl Send for Display {}

// // SAFETY: According to spec, any EGL calls to create or destroy resources on
// the Display are handled atomically, so there is no issue with concurrent
// access to mutable state.
//
// Note that in the case of terminate() being called, resources associated with a
// display will remain valid, so long as the resources are associated with a GL
// context that is current on the thread, but will be freed once the context is no
// longer current on any thread. Ideally, terminate() shouldn't be called until
// the program is ready to shut down.
unsafe impl Sync for Display {}
