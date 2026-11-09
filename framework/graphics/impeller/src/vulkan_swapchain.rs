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

use impeller_rs_bindgen::ImpellerVulkanSwapchain;
use impeller_rs_bindgen::ImpellerVulkanSwapchainAcquireNextSurfaceNew;
use impeller_rs_bindgen::ImpellerVulkanSwapchainCreateNew;
use impeller_rs_bindgen::ImpellerVulkanSwapchainRelease;

use crate::Context;
use crate::Surface;

/// A Vulkan swapchain.
///
/// # Warning
///
/// Vulkan support is experimental and untested.
pub struct VulkanSwapchain {
    swapchain: ImpellerVulkanSwapchain,
}

impl VulkanSwapchain {
    /// Creates a new Vulkan swapchain using a VkSurfaceKHR instance.
    /// Ownership of the surface is transferred over to Impeller. The
    /// Vulkan instance the surface is created from must the same as the
    /// context provided.
    ///
    /// # Warning
    ///
    /// Vulkan support is experimental and untested.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `context` is a valid Vulkan context and
    /// `vulkan_surface_khr` is a valid `VkSurfaceKHR` handle.
    pub unsafe fn new(
        context: &Context,
        vulkan_surface_khr: *mut std::ffi::c_void,
    ) -> Option<Self> {
        // SAFETY: The caller has guaranteed that the context is a valid Vulkan
        // Context and that the vulkan_surface_khr is a valid VkSurfaceKHR.
        let swapchain = unsafe {
            ImpellerVulkanSwapchainCreateNew(context.as_impeller_context(), vulkan_surface_khr)
        };
        if swapchain.is_null() {
            None
        } else {
            Some(Self { swapchain })
        }
    }

    /// A potentially blocking operation, acquires the next surface to
    /// render to. Since this may block, surface acquisition must be
    /// delayed for as long as possible to avoid an idle wait on the
    /// CPU.
    pub fn acquire_next_surface(&self) -> Option<Surface> {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        let surface = unsafe { ImpellerVulkanSwapchainAcquireNextSurfaceNew(self.swapchain) };
        if surface.is_null() {
            None
        } else {
            // SAFETY: The surface is guaranteed to be valid if it's not null.
            Some(unsafe { Surface::from_impeller(surface) })
        }
    }
}

impl Drop for VulkanSwapchain {
    fn drop(&mut self) {
        // SAFETY: The internal `swapchain` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerVulkanSwapchainRelease(self.swapchain);
        }
    }
}
