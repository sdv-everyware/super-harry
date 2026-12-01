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

use crate::har_gl_error::HarGlError;

/// Load EGL via `libEGL.so`.
/// Note this implementation specifically uses `load_required_from_filename`
/// to pick up the required fix for https://github.com/timothee-haudebourg/khronos-egl/issues/14.
/// We are able to replicate that issue in Rust unit tests in our Ubuntu 22.04
/// docker container.
///
/// # Safety
///
/// This function is `unsafe` because it interfaces with a foreign, dynamically-loaded
/// library (`libEGL.so`). The caller must ensure that the environment provides a
/// valid and compatible EGL implementation. An incompatible or malformed library
/// could lead to undefined behavior when its functions are called.
pub unsafe fn load_egl_libraries(
) -> Result<khronos_egl::DynamicInstance<khronos_egl::EGL1_5>, HarGlError> {
    // SAFETY: This call loads a shared library from the filesystem. It is `unsafe` because
    // the library's initialization code (`init`) is executed, which can have arbitrary side
    // effects. However, `libloading::Library::new` itself is robust against the library not
    // being found or being invalid, in which case it will safely return an error.
    let lib = unsafe {
        libloading::Library::new("libEGL.so")
            .or_else(|_| libloading::Library::new("libEGL.so.1"))
            .map_err(HarGlError::prefixed_with("Unable to find libEGL.so or libEGL.so.1"))?
    };

    // SAFETY: This is `unsafe` because it loads function pointers from the dynamically
    // loaded library. The `load_required_from` function checks that all required EGL 1.5
    // functions are present. If any function is missing or if the library is not a
    // compatible EGL implementation, it will return an error instead of causing a crash,
    // but it relies on the library handle being valid.
    let egl = unsafe {
        khronos_egl::DynamicInstance::<khronos_egl::EGL1_5>::load_required_from(lib)
            .map_err(HarGlError::prefixed_with("Unable to load EGL library for khronos_egl"))?
    };

    Ok(egl)
}
