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

use lazy_static::lazy_static;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::egl::context::create_surfaceless_context;
use crate::egl::display::Display;
use crate::EGL;

pub struct TestEglGlobal {
    pub display: Arc<Display>,
    pub context: khronos_egl::Context,
}

// Mark TestEglGlobal safe to send between threads.
// SAFETY: This is safe here because it's only used for test suites, where the
//         Display/Context is protected by a Mutex and only one thread at a time will
//         ever access it.
unsafe impl Send for TestEglGlobal {}

lazy_static! {
    static ref TEST_EGL_GLOBAL: Mutex<Option<TestEglGlobal>> = Mutex::new(None);
}

pub struct TestGlContext<'a> {
    pub _guard: MutexGuard<'a, Option<TestEglGlobal>>,
}

impl<'a> TestGlContext<'a> {
    pub fn display(&mut self) -> Arc<Display> {
        self._guard.as_ref().unwrap().display.clone()
    }

    pub fn context(&mut self) -> khronos_egl::Context {
        self._guard.as_ref().unwrap().context
    }
}

impl<'a> Drop for TestGlContext<'a> {
    fn drop(&mut self) {
        let display = self.display();
        let _ = EGL.make_current(display.as_egl_display(), None, None, None);
    }
}

/// Sets up and returns a shared EGL Display and Context for tests.
/// The first call initializes the EGL state, and subsequent calls reuse it.
/// The returned TestContext holds a MutexGuard, ensuring serialized access.
pub fn setup<'a>() -> TestGlContext<'a> {
    let mut guard = TEST_EGL_GLOBAL.lock().unwrap_or_else(|e| e.into_inner());

    if guard.is_none() {
        let display = Display::create_surfaceless()
            // SAFETY: `khronos_egl::DEFAULT_DISPLAY` is a valid default native display handle for the current platform.
            .or_else(|_| unsafe { Display::create_native(khronos_egl::DEFAULT_DISPLAY) })
            .expect("Failed to open default EGL Display");

        let context = create_surfaceless_context(&display)
            .expect("Failed to create surfaceless OpenGL ES context");
        crate::load_gl_entry_points().expect("Failed to load the GL entry points");
        *guard = Some(TestEglGlobal { display, context });
    }

    let egl_global = guard.as_ref().unwrap();
    let display = egl_global.display.clone();
    let context = egl_global.context;

    EGL.make_current(display.as_egl_display(), None, None, Some(context))
        .expect("Failed to make OpenGL ES context current");

    TestGlContext { _guard: guard }
}
