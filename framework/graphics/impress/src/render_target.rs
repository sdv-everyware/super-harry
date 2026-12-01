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

/// Safe wrapper for `ImpressRenderTargetRef`, representing an off-screen render destination.
///
/// A RenderTarget wraps an underlying OpenGL/Filament texture and framebuffer.
/// By creating a RenderTarget from an external native texture (like an EGLImage
/// or hardware buffer), you can instruct the Impress engine to render its scene
/// directly into that offscreen texture for integration with other rendering pipelines.
///
/// Ref-counted wrapper. Releasing is managed automatically via `Drop`.
pub struct RenderTarget {
    pub(crate) raw: NonNull<_ImpressRenderTargetRef>,
    _thread_marker: PhantomData<*const std::ffi::c_void>,
}

impl RenderTarget {
    /// Create a RenderTarget from an existing raw pointer.
    pub(crate) fn from_raw(raw: NonNull<_ImpressRenderTargetRef>) -> Self {
        Self { raw, _thread_marker: PhantomData }
    }
}

impl Drop for RenderTarget {
    fn drop(&mut self) {
        // SAFETY: self.raw is a valid pointer.
        unsafe {
            ImpressRenderTargetRelease(self.raw.as_ptr());
        }
    }
}
