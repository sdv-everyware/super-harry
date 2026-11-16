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

use crate::har_gl_error::ErrorKind;
use crate::HarGlError;
use crate::EGL;
use har_platform_api::looper::HarGlDisplay;
use std::ffi::c_void;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::OnceLock;
use std::sync::Weak;

/// EGL_PLATFORM_ANDROID_KHR, from EGL_KHR_platform_android.
#[cfg(target_os = "android")]
const PLATFORM_ANDROID: khronos_egl::Enum = 0x3141;
/// EGL_PLATFORM_SURFACELESS_MESA, from EGL_MESA_platform_surfaceless.
#[cfg(not(target_os = "android"))]
const PLATFORM_SURFACELESS_MESA: khronos_egl::Enum = 0x31DD;
/// EGL_PLATFORM_GBM_KHR (same value as EGL_PLATFORM_GBM_MESA).
#[cfg(not(target_os = "android"))]
const PLATFORM_GBM: khronos_egl::Enum = 0x31D7;

/// Attributes of the config that every context on a display is created with: GLES 3, 8 bit
/// RGBA, 24 bit depth and 8 bit stencil, with 4x MSAA where the display has such a config.
#[rustfmt::skip]
const CONFIG_ATTRS_MSAA: [khronos_egl::Int; 21] = [
    khronos_egl::SURFACE_TYPE, khronos_egl::DONT_CARE,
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

/// The same without MSAA, for displays that have no multisample config. A context without a
/// surface never draws into the config's buffers, so this changes nothing for it.
#[rustfmt::skip]
const CONFIG_ATTRS: [khronos_egl::Int; 17] = [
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

/// An initialized EGL display connection, shared by everything made on it.
///
/// EGL hands out one EGLDisplay per native display (two KMS outputs on one card get the
/// same one, and so does every caller of the Android platform display), and it does not
/// count eglInitialize and eglTerminate calls: one eglTerminate ends the display for all of
/// its users. So this crate keeps one `Display` per EGLDisplay handle. Opening a display
/// that is already open returns the same `Arc` without a second eglInitialize, and the
/// display is terminated once, when the last `Arc` is dropped.
///
/// A display can also be borrowed (`from_egl_display`, `from_ptr`): a handle that someone
/// else opened, such as the raw handle a looper hands out. If the handle belongs to a
/// display that this crate opened and that is still alive, borrowing it shares that display
/// and keeps it alive. Otherwise the borrowed value only wraps the handle and never
/// terminates it.
///
/// Everything here may be used from any thread: EGL display calls are thread safe.
#[derive(Debug)]
pub struct Display {
    display: khronos_egl::Display,
    /// Set when this crate initialized the display: the serial of this opening, which the
    /// registry of open displays holds as well (see `Drop`).
    opened: Option<u64>,
    /// The config of every context made on this display (`context_config`).
    config: OnceLock<Option<ConfigHandle>>,
    /// The display's extension string.
    extensions: OnceLock<String>,
}

/// An EGLConfig. Configs are display-level handles that EGL lets any thread use.
#[derive(Debug, Clone, Copy)]
struct ConfigHandle(khronos_egl::Config);

/// One display that this crate opened.
struct OpenDisplay {
    handle: usize,
    serial: u64,
    display: Weak<Display>,
}

/// The displays this crate opened, by EGLDisplay handle. A short list: one entry per GPU
/// device or platform display in use.
static OPEN_DISPLAYS: Mutex<Vec<OpenDisplay>> = Mutex::new(Vec::new());

/// The serial of the next opening of a display.
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

/// Locks the registry of open displays. A poisoned lock still holds a consistent list: every
/// change to it is a single push or remove.
fn open_displays() -> MutexGuard<'static, Vec<OpenDisplay>> {
    OPEN_DISPLAYS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Display {
    /// Shares the open display for `egl_display`, or initializes it and registers it.
    fn open(egl_display: khronos_egl::Display) -> Result<Arc<Display>, HarGlError> {
        let handle = egl_display.as_ptr() as usize;
        let mut open = open_displays();
        if let Some(display) =
            open.iter().find(|d| d.handle == handle).and_then(|d| d.display.upgrade())
        {
            return Ok(display);
        }

        // Either the display is not open, or its last user is being dropped right now. In the
        // second case the dropping `Display` sees a newer serial in the registry and leaves
        // the display initialized for this new opening (see `Drop`).
        let (major, minor) = EGL
            .initialize(egl_display)
            .map_err(HarGlError::prefixed_with("Failed to initialize display"))?;
        log::info!("Initialized EGL display connection, EGL version {}.{}", major, minor);

        let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
        let display = Arc::new(Display::new(egl_display, Some(serial)));
        open.retain(|d| d.handle != handle);
        open.push(OpenDisplay { handle, serial, display: Arc::downgrade(&display) });
        Ok(display)
    }

    fn new(display: khronos_egl::Display, opened: Option<u64>) -> Display {
        Display { display, opened, config: OnceLock::new(), extensions: OnceLock::new() }
    }

    /// Wraps an EGLDisplay that someone else initialized (see the type documentation).
    ///
    /// Assumes that the provided egl_display is valid and initialized.
    pub fn from_egl_display(egl_display: khronos_egl::Display) -> Arc<Display> {
        let handle = egl_display.as_ptr() as usize;
        let open = open_displays();
        if let Some(display) =
            open.iter().find(|d| d.handle == handle).and_then(|d| d.display.upgrade())
        {
            return display;
        }
        Arc::new(Display::new(egl_display, None))
    }

    /// Wraps a raw EGLDisplay pointer, such as the one `Looper::get_egl_display` returns
    /// (see `from_egl_display`).
    ///
    /// # Safety
    ///
    /// `display_ptr` must be a valid and initialized EGLDisplay, and it must stay so while the
    /// returned value is used, unless the value shares a display that this crate opened.
    pub unsafe fn from_ptr(display_ptr: *const c_void) -> Arc<Display> {
        // SAFETY: The caller guarantees that the pointer is a valid EGLDisplay.
        let egl_display =
            unsafe { khronos_egl::Display::from_ptr(display_ptr as khronos_egl::EGLDisplay) };
        Self::from_egl_display(egl_display)
    }

    /// Opens the display for contexts that need no native surface: the Mesa surfaceless
    /// platform off Android, the Android platform display on Android, and the default display
    /// where the platform display is not available.
    pub fn create_surfaceless() -> Result<Arc<Display>, HarGlError> {
        #[cfg(not(target_os = "android"))]
        let platform = PLATFORM_SURFACELESS_MESA;
        #[cfg(target_os = "android")]
        let platform = PLATFORM_ANDROID;
        Self::create_platform(platform).or_else(|platform_error| {
            log::info!("No surfaceless platform display ({}), trying the default", platform_error);
            // SAFETY: EGL_DEFAULT_DISPLAY is a valid native display on every platform.
            match unsafe { EGL.get_display(khronos_egl::DEFAULT_DISPLAY) } {
                Some(display) => Self::open(display),
                None => Err(platform_error),
            }
        })
    }

    /// Opens the display for the given NativeDisplayType (a GBM device).
    ///
    /// On Android, falls back to the Android platform display if the given NativeDisplayType
    /// fails to open.
    ///
    /// # Safety
    ///
    /// The caller has to ensure that the provided native_display is valid.
    pub unsafe fn create_native(
        native_display: khronos_egl::NativeDisplayType,
    ) -> Result<Arc<Display>, HarGlError> {
        // SAFETY: 'native_display' must be verified as a valid value by the caller.
        // In this situation, the caller has obtained the value from a valid GBM device.
        let native = match unsafe { EGL.get_display(native_display) } {
            Some(egl_display) => Self::open(egl_display),
            None => Err(HarGlError::new(ErrorKind::Egl, "Failed to open native display")),
        };

        #[cfg(not(target_os = "android"))]
        let native = native.or_else(|error| {
            // SAFETY: As above, the caller guarantees that the GBM device is valid.
            match unsafe {
                EGL.get_platform_display(PLATFORM_GBM, native_display, &[khronos_egl::ATTRIB_NONE])
            } {
                Ok(egl_display) => Self::open(egl_display),
                Err(_) => Err(error),
            }
        });

        #[cfg(target_os = "android")]
        let native = native.or_else(|error| {
            // Getting EGL display through the GBM device handle fails on SDVM,
            // so if no display was obtained we try to get the default platform display.
            log::info!(
                "Error getting EGL display from GBM Device ({}), Trying Android platform extension",
                error
            );
            Self::create_platform(PLATFORM_ANDROID)
        });

        native
    }

    /// Opens the default display of the given platform.
    pub fn create_platform(platform: khronos_egl::Enum) -> Result<Arc<Display>, HarGlError> {
        // SAFETY: `get_platform_display` is called with known safe default values, except
        // for the `platform` value, which is passed in. The eglGetPlatformDisplay spec indicates
        // that it is tolerant of invalid platform values, simply returning no display in such
        // cases.
        let platform_display = unsafe {
            EGL.get_platform_display(
                platform,
                khronos_egl::DEFAULT_DISPLAY,
                &[khronos_egl::ATTRIB_NONE],
            )
        }
        .map_err(HarGlError::prefixed_with("Unable to get platform display"))?;
        Self::open(platform_display)
    }

    /// Whether this value only borrows a handle that this crate did not open.
    pub fn is_borrowed(&self) -> bool {
        self.opened.is_none()
    }

    /// Whether the display supports the EGL extension `name`.
    pub fn has_extension(&self, name: &str) -> bool {
        self.extensions
            .get_or_init(|| {
                EGL.query_string(Some(self.display), khronos_egl::EXTENSIONS)
                    .map(|extensions| extensions.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .split_ascii_whitespace()
            .any(|extension| extension == name)
    }

    /// The config that every context on this display is created with, chosen once, so that
    /// all of them stay compatible.
    pub fn context_config(&self) -> Result<khronos_egl::Config, HarGlError> {
        self.config
            .get_or_init(|| {
                find_config(self, &CONFIG_ATTRS_MSAA)
                    .or_else(|_| find_config(self, &CONFIG_ATTRS))
                    .map_err(|e| log::error!("No GLES 3 RGBA8 config on the display: {}", e))
                    .ok()
                    .map(ConfigHandle)
            })
            .map(|config| config.0)
            .ok_or_else(|| {
                HarGlError::new(
                    ErrorKind::Egl,
                    "Error choosing fb config: no config matching attributes",
                )
            })
    }

    /// The EGLDisplay handle.
    pub fn as_egl_display(&self) -> khronos_egl::Display {
        self.display
    }

    /// The EGLDisplay handle as a raw pointer.
    pub fn as_ptr(&self) -> *const c_void {
        self.display.as_ptr()
    }

    /// The handle in the form the looper API hands out.
    pub fn har_gl_display(&self) -> HarGlDisplay {
        HarGlDisplay::from_ptr(self.as_ptr())
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let Some(serial) = self.opened else {
            return;
        };
        let handle = self.display.as_ptr() as usize;
        // Hold the registry while terminating, so that nobody opens the display in between.
        let mut open = open_displays();
        let Some(index) = open.iter().position(|d| d.handle == handle && d.serial == serial) else {
            // The display was opened again while this last user went away: the new opening
            // uses it now.
            return;
        };
        open.swap_remove(index);
        match EGL.terminate(self.display) {
            Ok(()) => log::info!("Terminated EGL display connection"),
            Err(error) => log::error!("Failed to terminate EGL Display connection, {}", error),
        }
    }
}

/// Finds the first config matching `config_attrs` with the highest number of samples.
pub(crate) fn find_config(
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
    let samples = |config: &khronos_egl::Config| {
        EGL.get_config_attrib(egl_display, *config, khronos_egl::SAMPLES).unwrap_or_else(|_| {
            log::warn!("Failed to get number of samples from config");
            0
        })
    };
    let mut best: Option<(khronos_egl::Config, khronos_egl::Int)> = None;
    for config in candidate_configs {
        let config_samples = samples(&config);
        if best.is_none_or(|(_, best_samples)| config_samples > best_samples) {
            best = Some((config, config_samples));
        }
    }
    let (config, config_samples) = best.ok_or_else(|| {
        HarGlError::new(ErrorKind::Egl, "Error choosing fb config: no config returned")
    })?;
    log::debug!("Found framebuffer config with {} samples", config_samples);
    Ok(config)
}

// SAFETY: The opaque handle used by the platform to identify an EGL Display
// is thread-safe, despite it being typed as a C void pointer.
//
// According to the EGL spec, multiple calls made to eglGetDisplay or
// eglGetPlatformDisplay with the same parameters will always return the same
// EGLDisplay handle, so passing the handle between threads is the equivalent of
// opening a duplicate of the same display in a second thread. The same holds for the
// EGLConfig handle kept here.
unsafe impl Send for Display {}

// SAFETY: According to spec, any EGL calls to create or destroy resources on
// the Display are handled atomically, so there is no issue with concurrent
// access to mutable state. The display is terminated only when the last
// reference is dropped, so no other thread can use it at that moment.
unsafe impl Sync for Display {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egl::context::create_surfaceless_context;
    use crate::egl::test_utils::setup;

    #[test]
    fn opening_a_display_twice_shares_it() {
        let _gl = setup();
        let first = Display::create_surfaceless().expect("Failed to open display");
        let second = Display::create_surfaceless().expect("Failed to open display");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!first.is_borrowed());
    }

    #[test]
    fn dropping_one_user_keeps_the_display_for_the_other() {
        let _gl = setup();
        let first = Display::create_surfaceless().expect("Failed to open display");
        let second = Display::create_surfaceless().expect("Failed to open display");
        drop(first);
        // The display must still be initialized: an uninitialized one has no extension
        // string and gives no context.
        assert!(EGL.query_string(Some(second.as_egl_display()), khronos_egl::EXTENSIONS).is_ok());
        let context = create_surfaceless_context(&second).expect("Failed to create a context");
        EGL.destroy_context(second.as_egl_display(), context).expect("Failed to destroy");
    }

    #[test]
    fn a_borrowed_handle_never_terminates_the_display() {
        let _gl = setup();
        let owned = Display::create_surfaceless().expect("Failed to open display");
        // Not through the registry: a pure borrow of the same handle.
        let borrowed = Arc::new(Display::new(owned.as_egl_display(), None));
        assert!(borrowed.is_borrowed());
        drop(borrowed);
        assert!(EGL.query_string(Some(owned.as_egl_display()), khronos_egl::EXTENSIONS).is_ok());
    }

    #[test]
    fn borrowing_an_open_display_shares_it() {
        let _gl = setup();
        let owned = Display::create_surfaceless().expect("Failed to open display");
        // SAFETY: The pointer comes from a display that is open.
        let borrowed = unsafe { Display::from_ptr(owned.as_ptr()) };
        assert!(Arc::ptr_eq(&owned, &borrowed));
    }

    #[test]
    fn borrowing_an_unknown_handle_wraps_it_only() {
        // Never initialized, never terminated: nothing is called on it.
        let unknown = 0x1234 as khronos_egl::EGLDisplay;
        // SAFETY: The handle is only wrapped and compared, never passed to EGL.
        let handle = unsafe { khronos_egl::Display::from_ptr(unknown) };
        let borrowed = Display::from_egl_display(handle);
        assert!(borrowed.is_borrowed());
        assert_eq!(borrowed.as_ptr(), unknown as *const c_void);
    }

    #[test]
    fn all_contexts_of_a_display_use_one_config() {
        let _gl = setup();
        let display = Display::create_surfaceless().expect("Failed to open display");
        let first = display.context_config().expect("No config");
        let second = display.context_config().expect("No config");
        assert_eq!(first, second);
    }
}
