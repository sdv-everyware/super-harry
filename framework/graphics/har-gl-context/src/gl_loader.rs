/*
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

//! Loads the entry points of the `gl` crate once per process.
//!
//! The `gl` crate keeps its function pointers in process-wide statics. Loading them again
//! while another thread calls GL writes those statics under its feet, so every context of
//! this crate goes through `load_gl_entry_points`, which loads them once, before the first
//! GL call, and never again.

use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;
use crate::EGL;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

/// The entry points this crate, the renderer and the zone code call, checked after the load.
/// The load itself covers every function of the `gl` crate.
const REQUIRED: [(&str, fn() -> bool); 25] = [
    ("glBindFramebuffer", gl::BindFramebuffer::is_loaded),
    ("glBindRenderbuffer", gl::BindRenderbuffer::is_loaded),
    ("glBindTexture", gl::BindTexture::is_loaded),
    ("glBlitFramebuffer", gl::BlitFramebuffer::is_loaded),
    ("glCheckFramebufferStatus", gl::CheckFramebufferStatus::is_loaded),
    ("glDeleteFramebuffers", gl::DeleteFramebuffers::is_loaded),
    ("glDeleteRenderbuffers", gl::DeleteRenderbuffers::is_loaded),
    ("glDeleteTextures", gl::DeleteTextures::is_loaded),
    ("glFinish", gl::Finish::is_loaded),
    ("glFlush", gl::Flush::is_loaded),
    ("glFramebufferRenderbuffer", gl::FramebufferRenderbuffer::is_loaded),
    ("glFramebufferTexture2D", gl::FramebufferTexture2D::is_loaded),
    ("glGenFramebuffers", gl::GenFramebuffers::is_loaded),
    ("glGenRenderbuffers", gl::GenRenderbuffers::is_loaded),
    ("glGenTextures", gl::GenTextures::is_loaded),
    ("glGetError", gl::GetError::is_loaded),
    ("glGetIntegerv", gl::GetIntegerv::is_loaded),
    ("glGetString", gl::GetString::is_loaded),
    ("glPixelStorei", gl::PixelStorei::is_loaded),
    ("glReadPixels", gl::ReadPixels::is_loaded),
    ("glRenderbufferStorage", gl::RenderbufferStorage::is_loaded),
    ("glRenderbufferStorageMultisample", gl::RenderbufferStorageMultisample::is_loaded),
    ("glTexImage2D", gl::TexImage2D::is_loaded),
    ("glTexParameteri", gl::TexParameteri::is_loaded),
    ("glViewport", gl::Viewport::is_loaded),
];

/// The outcome of the one load: the names of the required entry points that are missing.
static LOADED: OnceLock<Vec<&'static str>> = OnceLock::new();

/// How often the entry points were loaded (once, or never).
static LOADS: AtomicUsize = AtomicUsize::new(0);

/// Loads the GL entry points of the `gl` crate through eglGetProcAddress, the first time it
/// is called in the process. Later calls, from any thread, return the outcome of that load
/// without touching the function pointers.
///
/// A caller that runs while another thread performs the load waits for it to finish.
/// Returns an error naming the entry points that EGL could not resolve.
pub fn load_gl_entry_points() -> Result<(), HarGlError> {
    let missing = LOADED.get_or_init(|| {
        LOADS.fetch_add(1, Ordering::Relaxed);
        // No log per missing function: the bindings cover desktop GL, and most of it does
        // not exist in GLES.
        gl::load_with(|name| match EGL.get_proc_address(name) {
            Some(function) => function as *const std::ffi::c_void,
            None => std::ptr::null(),
        });
        let missing: Vec<&'static str> =
            REQUIRED.iter().filter(|(_, is_loaded)| !is_loaded()).map(|(name, _)| *name).collect();
        if missing.is_empty() {
            log::info!("Loaded the GL entry points");
        } else {
            log::error!("GL entry points missing: {}", missing.join(", "));
        }
        missing
    });
    if missing.is_empty() {
        Ok(())
    } else {
        Err(HarGlError::new(
            ErrorKind::NotFound,
            format!("GL entry points missing: {}", missing.join(", ")),
        ))
    }
}

/// How often the process loaded the GL entry points: 1 after the first context, never more.
pub fn gl_entry_point_loads() -> usize {
    LOADS.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egl::test_utils::setup;

    #[test]
    fn the_entry_points_are_loaded_once() {
        let _gl = setup();
        load_gl_entry_points().expect("GL entry points missing");
        load_gl_entry_points().expect("GL entry points missing");
        assert_eq!(gl_entry_point_loads(), 1);
        assert!(REQUIRED.iter().all(|(_, is_loaded)| is_loaded()));
    }
}
