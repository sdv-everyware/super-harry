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

//! TFLite Support Wrapper Bindings.

#![allow(missing_docs)]
#![allow(non_upper_case_globals)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]

use std::ffi::CString;
use std::path::Path;

/// Delegate types for TFLite inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TfliteDelegate {
    /// Use CPU for inference.
    Cpu = 0,
    /// Use GPU for inference.
    Gpu = 1,
    /// Use NNAPI for inference.
    Nnapi = 2,
}

/// High-level wrapper for TFLite inference.
pub struct TfliteWrapper {
    inner: Option<std::ptr::NonNull<tflite_wrapper_bindgen::root::HarTfliteWrapper>>,
}

// SAFETY: TfliteWrapper owns the pointer and HarTfliteWrapper is designed to be thread-safe for inference.
unsafe impl Send for TfliteWrapper {}
// SAFETY: HarTfliteWrapper is designed to be thread-safe for inference.
unsafe impl Sync for TfliteWrapper {}

impl TfliteWrapper {
    /// Creates a new TfliteWrapper. Returns a wrapper with None inner if creation fails.
    pub fn new() -> Self {
        // SAFETY: The C function creates a new instance on the heap.
        let ptr = unsafe { tflite_wrapper_bindgen::root::HarTfliteWrapper_create() };
        Self { inner: std::ptr::NonNull::new(ptr) }
    }

    /// Loads a TFLite model from the given path using the specified delegate.
    pub fn load_model(&self, path: &Path, delegate: TfliteDelegate) -> bool {
        let inner = match self.inner {
            Some(p) => p.as_ptr(),
            None => return false,
        };
        let path_str = match path.to_str() {
            Some(s) => s,
            None => {
                log::warn!("Invalid path for TFLite model: {:?}", path);
                return false;
            }
        };
        let c_path = match CString::new(path_str) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("Failed to convert path to CString: {}", e);
                return false;
            }
        };
        // SAFETY: self.inner is valid as long as self exists. c_path.as_ptr() is valid for the duration of the call.
        unsafe {
            tflite_wrapper_bindgen::root::HarTfliteWrapper_LoadModel(
                inner,
                c_path.as_ptr(),
                delegate as u32,
            )
        }
    }

    /// Resizes the input tensor at the given index.
    pub fn resize_input(&self, index: i32, w: i32, h: i32, c: i32) -> bool {
        let inner = match self.inner {
            Some(p) => p.as_ptr(),
            None => return false,
        };
        // SAFETY: self.inner is valid.
        unsafe { tflite_wrapper_bindgen::root::HarTfliteWrapper_ResizeInput(inner, index, w, h, c) }
    }

    /// Copies input data to the tensor at the given index.
    pub fn copy_input(&self, index: i32, data: &[u8]) -> bool {
        let inner = match self.inner {
            Some(p) => p.as_ptr(),
            None => return false,
        };
        // SAFETY: self.inner is valid. data is a valid slice.
        unsafe {
            tflite_wrapper_bindgen::root::HarTfliteWrapper_CopyInput(
                inner,
                index,
                data.as_ptr(),
                data.len(),
            )
        }
    }

    /// Invokes the interpreter.
    pub fn invoke(&self) -> bool {
        let inner = match self.inner {
            Some(p) => p.as_ptr(),
            None => return false,
        };
        // SAFETY: self.inner is valid.
        unsafe { tflite_wrapper_bindgen::root::HarTfliteWrapper_Invoke(inner) }
    }

    /// Gets the output value at the given index.
    pub fn get_output_value(&self, index: i32) -> f32 {
        let inner = match self.inner {
            Some(p) => p.as_ptr(),
            None => return 0.0,
        };
        // SAFETY: self.inner is valid.
        unsafe { tflite_wrapper_bindgen::root::HarTfliteWrapper_GetOutputValue(inner, index) }
    }
}

impl Drop for TfliteWrapper {
    fn drop(&mut self) {
        if let Some(p) = self.inner {
            // SAFETY: self.inner is valid and we own it. This call releases the C++ object's memory.
            unsafe { tflite_wrapper_bindgen::root::HarTfliteWrapper_delete(p.as_ptr()) };
        }
    }
}

impl Default for TfliteWrapper {
    fn default() -> Self {
        Self::new()
    }
}
