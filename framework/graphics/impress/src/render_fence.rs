/*
 * Copyright (C) 2026 The Android Open Source Project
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

use impress_rs_bindgen::*;
use std::marker::PhantomData;
use std::ptr::NonNull;

/// Safe wrapper for `ImpressRenderFence`, representing a GPU synchronization fence.
///
/// A RenderFence allows the CPU (or other GPU contexts) to wait until the Impress
/// rendering engine has finished dispatching its current frame commands. This is
/// critical when sharing rendered textures across context boundaries (like ADAS)
/// to avoid visual tearing or use-after-free corruption on the GPU.
///
/// Uniquely owned resource. Must be destroyed exactly once (managed automatically via `Drop`).
pub struct RenderFence {
    pub(crate) raw: NonNull<_ImpressRenderFence>,
    _thread_marker: PhantomData<*const std::ffi::c_void>,
}

impl RenderFence {
    /// Create a RenderFence from an existing raw pointer.
    pub(crate) fn from_raw(raw: NonNull<_ImpressRenderFence>) -> Self {
        Self { raw, _thread_marker: PhantomData }
    }
}

impl Drop for RenderFence {
    fn drop(&mut self) {
        // SAFETY: self.raw is a valid pointer.
        unsafe {
            ImpressRenderFenceDestroy(self.raw.as_ptr());
        }
    }
}
