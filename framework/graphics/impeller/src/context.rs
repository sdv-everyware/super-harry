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

//! structs related to Impeller graphics contexts.

use impeller_rs_bindgen::ImpellerContext;
use impeller_rs_bindgen::ImpellerContextCreateMetalNew;
use impeller_rs_bindgen::ImpellerContextCreateOpenGLESNew;
use impeller_rs_bindgen::ImpellerContextCreateVulkanNew;
use impeller_rs_bindgen::ImpellerContextGetVulkanInfo;
use impeller_rs_bindgen::ImpellerContextRelease;
use impeller_rs_bindgen::ImpellerContextRetain;
use impeller_rs_bindgen::ImpellerContextVulkanInfo;
use impeller_rs_bindgen::ImpellerContextVulkanSettings;
use impeller_rs_bindgen::ImpellerProcAddressCallback;

use crate::impeller::get_version;

/// An Impeller graphics context. Contexts are platform and client-rendering-API
/// specific.
///
/// Contexts are thread-safe objects that are expensive to create. Most
/// applications will only ever create a single context during their lifetimes.
/// Once setup, Impeller is ready to render frames as performantly as possible.
///
/// During setup, context create the underlying graphics pipelines, allocators,
/// worker threads, etc...
///
/// The general guidance is to create as few contexts as possible (typically
/// just one) and share them as much as possible.
pub struct Context {
    context: ImpellerContext,
}

/// An Impeller graphics context. Contexts are platform and client-rendering-API
/// specific.
///
/// Contexts are thread-safe objects that are expensive to create. Most
/// applications will only ever create a single context during their lifetimes.
/// Once setup, Impeller is ready to render frames as performantly as possible.
///
/// During setup, context create the underlying graphics pipelines, allocators,
/// worker threads, etc...
///
/// The general guidance is to create as few contexts as possible (typically
/// just one) and share them as much as possible.
///
impl Context {
    /// Creates an OpenGL(ES) Impeller context.
    ///
    /// Unlike other context types, the OpenGL ES context can only be
    /// created, used, and collected on the calling thread. This
    /// restriction may be lifted in the future once reactor workers are
    /// exposed in the API. No other context types have threading
    /// restrictions. Till reactor workers can be used, using the
    /// context on a background thread will cause a stall of OpenGL
    /// operations.
    ///
    /// Parameters:
    /// version: The version of the Impeller standalone API. See
    ///          `impeller::get_version`. If the version specified here is
    ///          not compatible with the version of the library, context
    ///          creation will fail and NULL context returned from this
    ///          call.
    /// gl_proc_address_callback: The gl proc address callback used to look up
    ///                           OpenGL function addresses. For instance,
    ///                           `eglGetProcAddress`.
    /// gl_proc_address_callback_user_data:
    ///                          The gl proc address callback user data baton. This
    ///                          pointer is not interpreted by Impeller and will be
    ///                          returned as user data in the proc address callback.
    ///                          user data.
    ///
    /// Returns an Option containing the context, or None if one cannot be created.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `gl_proc_address_callback` is a valid
    /// function pointer and `gl_proc_address_callback_user_data` is a valid
    /// pointer to data that the callback function can safely use.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub unsafe fn create_open_gles(
        version: u32,
        gl_proc_address_callback: ImpellerProcAddressCallback,
        gl_proc_address_callback_user_data: *mut std::ffi::c_void,
    ) -> Option<Self> {
        // SAFETY: The caller has guaranteed that `gl_proc_address_callback` is a
        // valid function pointer and `gl_proc_address_callback_user_data` is a
        // valid pointer to data that the callback function can safely use.
        unsafe {
            let context = ImpellerContextCreateOpenGLESNew(
                version,
                gl_proc_address_callback,
                gl_proc_address_callback_user_data,
            );

            if context.is_null() {
                None
            } else {
                Some(Context { context })
            }
        }
    }

    /// Create a Metal Impeller context using the system default Metal device.
    ///
    /// Returns the Metal context or None if one cannot be created.
    ///
    /// # Warning
    ///
    /// Metal support is experimental and untested.
    pub fn create_metal() -> Option<Self> {
        log::warn!("Creating an experimental, untested Metal context.");
        // SAFETY: The version parameter value is obtained directly from the
        // Impeller library.
        unsafe {
            let context = ImpellerContextCreateMetalNew(get_version());
            if context.is_null() {
                None
            } else {
                Some(Context { context })
            }
        }
    }

    /// Create a Vulkan context using the provided Vulkan Settings.
    ///
    /// Returns the Vulkan context or None if one cannot be created.
    ///
    /// # Warning
    ///
    /// Vulkan support is experimental and untested.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `settings` contains a valid
    /// proc address callback function pointer and a valid pointer to data that
    /// the callback function can safely use.
    pub unsafe fn create_vulkan(settings: &ImpellerContextVulkanSettings) -> Option<Self> {
        log::warn!("Creating an experimental, untested Vulkan context.");
        // SAFETY: The version parameter value is obtained directly from the
        // Impeller library.   The caller has guaranteed that the pointers in
        // `settings` are valid.
        unsafe {
            let context = ImpellerContextCreateVulkanNew(get_version(), settings);
            if context.is_null() {
                None
            } else {
                Some(Context { context })
            }
        }
    }

    /// Get internal Vulkan handles managed by the given Vulkan context.
    /// Ownership of the handles is still maintained by Impeller. This
    /// accessor is just available so embedders can create resources
    /// using the same device and instance as Impeller for interop.
    ///
    /// # Warning
    ///
    /// Vulkan support is experimental and untested.
    ///
    /// # Safety
    ///
    /// The caller must ensure that this is a Vulkan context.
    pub unsafe fn get_vulkan_info(&self) -> Option<ImpellerContextVulkanInfo> {
        let mut info: ImpellerContextVulkanInfo = ImpellerContextVulkanInfo {
            vk_instance: std::ptr::null_mut(),
            vk_physical_device: std::ptr::null_mut(),
            vk_logical_device: std::ptr::null_mut(),
            graphics_queue_family_index: 0,
            graphics_queue_index: 0,
        };
        // SAFETY: The caller ensures that this context is a valid Vulkan
        // context. The info parameter was properly created above and is ready
        // to receive the output of the function call.
        unsafe {
            if ImpellerContextGetVulkanInfo(self.context, &mut info) {
                Some(info)
            } else {
                None
            }
        }
    }

    /// Creates a context from an existing raw `ImpellerContext` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the `context` pointer is a valid pointer
    /// properly obtained from Impeller.
    pub unsafe fn from_impeller(context: ImpellerContext) -> Self {
        // SAFETY: The caller has ensured that the `context` pointer is a valid
        // pointer obtained from Impeller, and this call to `ImpellerContextRetain`
        // will properly increment the reference count of the object.
        unsafe {
            ImpellerContextRetain(context);
        }
        Context { context }
    }

    /// Returns the `ImpellerContext` pointer from this `Context`.
    ///
    /// # Safety
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_context(&self) -> ImpellerContext {
        self.context
    }
}

impl Default for Context {
    fn default() -> Self {
        Self { context: std::ptr::null_mut() }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        if !self.context.is_null() {
            // SAFETY: The internal `context` reference is maintained properly by this
            // implementation
            // and is safe to release.
            unsafe {
                ImpellerContextRelease(self.context);
            }
        }
    }
}
