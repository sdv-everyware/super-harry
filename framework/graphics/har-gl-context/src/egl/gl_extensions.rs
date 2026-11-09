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

use gl::types::GLenum;

use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;
use crate::EGL;

/// Type definition for eglDupNativeFenceFDANDROID().
/// https://registry.khronos.org/EGL/extensions/ANDROID/EGL_ANDROID_native_fence_sync.txt
pub type EglDupNativeFenceFDAndroidFn = unsafe extern "system" fn(
    dpy: khronos_egl::EGLDisplay,
    sync: khronos_egl::EGLSync,
) -> khronos_egl::Int;

/// Type definition for glEglImageTargetTexture2DOES().
/// https://registry.khronos.org/OpenGL/extensions/OES/OES_EGL_image.txt
pub type GlEglImageTargetTexture2DOESFn =
    unsafe extern "system" fn(target: khronos_egl::Enum, image: *mut std::ffi::c_void) -> ();

/// Loads an OpenGL ES extension function and re-types the function pointer to the
/// specified type.
///
/// # Safety
///
/// The provided `fn_name` must be valid and must refer to an OpenGL ES extension
/// function that matches the provided type parameter.
unsafe fn load_ext_fn<T>(fn_name: &str) -> Result<T, HarGlError> {
    // SAFETY: The `get_proc_address` call returns a raw pointer to a function. The caller of
    // `load_ext_fn` is responsible for ensuring that the type `T` is a function pointer type
    // that correctly matches the signature of the function being loaded. `transmute_copy` is
    // used to cast the raw pointer to the specific function pointer type `T`. This is safe
    // under the assumption that the caller upholds their end of the contract.
    unsafe {
        EGL.get_proc_address(fn_name).map(|func| std::mem::transmute_copy(&func)).ok_or(
            HarGlError::new(ErrorKind::NotFound, format!("Unable to load function {}", fn_name)),
        )
    }
}

/// Struct to manage EGL extension functions.
pub struct EglExtApi {
    egl_dup_native_fence_fd_android: EglDupNativeFenceFDAndroidFn,
}

impl EglExtApi {
    pub fn init() -> Result<Self, HarGlError> {
        // SAFETY: All entries in the EglExtApi below match the correct
        // function name with the correct function type parameter, as required
        // by the load_ext_fn spec.
        unsafe {
            Ok(EglExtApi {
                egl_dup_native_fence_fd_android: load_ext_fn::<EglDupNativeFenceFDAndroidFn>(
                    "eglDupNativeFenceFDANDROID",
                )?,
            })
        }
    }

    // Duplicates the native file descriptor wrapped by the provided EGLSync
    // object on the provided display. The returned fd can be polled to wait for
    // it to be signaled by the GPU.
    //
    // # Safety
    //
    // The `sync` object must have been created on the same display as the provided
    // `display`.
    pub unsafe fn dup_native_fence_fd_android(
        &self,
        display: khronos_egl::Display,
        sync: khronos_egl::Sync,
    ) -> khronos_egl::Int {
        // SAFETY: The function pointer is guaranteed to be valid if init() succeeds.
        // The caller guarantees that `sync` was created on `display`.
        unsafe { (self.egl_dup_native_fence_fd_android)(display.as_ptr(), sync.as_ptr()) }
    }
}

/// Object to manage OpenGL extension functions.
#[derive(Debug)]
pub struct GlExtApi {
    gl_egl_image_target_texture_2d_oes: GlEglImageTargetTexture2DOESFn,
}

/// Implementation for the OpenGL extensions.
impl GlExtApi {
    pub fn init() -> Result<Self, HarGlError> {
        // SAFETY: All entries in the GlExtApi below match the correct
        // function name with the correct function type parameter, as required
        // by the load_ext_fn spec.
        unsafe {
            Ok(GlExtApi {
                gl_egl_image_target_texture_2d_oes: load_ext_fn::<GlEglImageTargetTexture2DOESFn>(
                    "glEGLImageTargetTexture2DOES",
                )?,
            })
        }
    }

    /// Binds the provided `image` to the texture object that is currently bound
    /// to the given texture `target`.
    ///
    /// # Safety
    ///
    /// The corresponding function pointer must have been correctly set up via
    /// a call to the init() function.
    pub unsafe fn egl_image_target_texture_2d_oes(
        &self,
        target: GLenum,
        image: khronos_egl::Image,
    ) {
        // SAFETY: The function pointer is guaranteed to be valid if init() succeeds.
        unsafe {
            (self.gl_egl_image_target_texture_2d_oes)(target, image.as_ptr());
        }
    }
}
