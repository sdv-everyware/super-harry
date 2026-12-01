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
use std::ffi::CStr;
use std::marker::PhantomData;
use std::ptr::NonNull;

use crate::{Material, Node, View, ViewRef};

/// Safe wrapper for `ImpressIblAssetRef`, representing a pre-baked environment reflections
/// and irradiance asset.
///
/// Ref-counted wrapper. Releasing is managed automatically via `Drop` and cloning increments
/// the reference count.
pub struct IblAsset {
    pub(crate) raw: NonNull<_ImpressIblAssetRef>,
    pub(crate) _thread_marker: PhantomData<*const std::ffi::c_void>,
}

impl IblAsset {
    /// Return the raw pointer to the underlying FFI resource.
    #[allow(dead_code)]
    pub(crate) fn raw_ptr(&self) -> *mut _ImpressIblAssetRef {
        self.raw.as_ptr()
    }
}

impl Clone for IblAsset {
    fn clone(&self) -> Self {
        // SAFETY: `raw` is valid. Increment C++ ref count.
        unsafe {
            ImpressIblAssetRetain(self.raw.as_ptr());
        }
        Self { raw: self.raw, _thread_marker: PhantomData }
    }
}

impl Drop for IblAsset {
    fn drop(&mut self) {
        // SAFETY: `raw` is valid. Decrement C++ ref count.
        unsafe {
            ImpressIblAssetRelease(self.raw.as_ptr());
        }
    }
}

/// Safe wrapper for `ImpressFutureRef`, representing an asynchronous operation.
///
/// Ref-counted wrapper. Releasing is managed automatically via `Drop`.
pub struct Future<T> {
    pub(crate) raw: NonNull<_ImpressFutureRef>,
    pub(crate) _marker: PhantomData<T>,
}

// SAFETY: The underlying C++ wrappers are thread-compatible. Future callbacks are
// guaranteed to execute and clean up on the main Frame Thread, ensuring safe
// deallocation of captured states.
unsafe impl<T> Send for Future<T> {}

impl<T> Future<T> {
    pub(crate) fn from_raw(raw: NonNull<_ImpressFutureRef>) -> Self {
        Self { raw, _marker: PhantomData }
    }

    /// Retains the future by the given view, keeping it alive until the view is destroyed.
    pub fn keep_alive_by_view(&self, view: &View) {
        // SAFETY: both pointers are valid.
        unsafe {
            ImpressFutureKeptByView(self.raw.as_ptr(), view.raw.as_ptr());
        }
    }

    /// Retains the future by the given node, keeping it alive until the node is destroyed.
    pub fn keep_alive_by_node(&self, owner: &Node) {
        // SAFETY: raw handles are valid.
        unsafe {
            ImpressFutureKeptByNode(self.raw.as_ptr(), owner.raw);
        }
    }
}

impl<T> Drop for Future<T> {
    fn drop(&mut self) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressFutureRelease(self.raw.as_ptr());
        }
    }
}

/// A trait for types that can be resolved from an Impress Future.
pub trait FutureValue: Sized {
    /// Constructs `Self` from the FFI union value.
    ///
    /// # Safety:
    /// The caller must ensure that the union actually contains the active variant matching `Self`,
    /// and that the pointer values inside the union are valid.
    unsafe fn from_result_value(value: ImpressFutureValue) -> Self;
}

impl FutureValue for Node {
    unsafe fn from_result_value(value: ImpressFutureValue) -> Self {
        // SAFETY: The caller guarantees `value.node` is the active variant.
        Self { raw: unsafe { value.node } }
    }
}

impl FutureValue for IblAsset {
    unsafe fn from_result_value(value: ImpressFutureValue) -> Self {
        // SAFETY: The caller guarantees `value.ibl` is the active variant.
        let ibl_raw = unsafe { value.ibl };
        // SAFETY: `ibl_raw` is a valid pointer.
        unsafe {
            ImpressIblAssetRetain(ibl_raw);
        }
        Self { raw: NonNull::new(ibl_raw).unwrap(), _thread_marker: PhantomData }
    }
}

impl FutureValue for Material {
    unsafe fn from_result_value(value: ImpressFutureValue) -> Self {
        // SAFETY: The caller guarantees `value.material` is the active variant.
        let mat_raw = unsafe { value.material };
        // SAFETY: `mat_raw` is a valid pointer.
        unsafe {
            ImpressMaterialRetain(mat_raw);
        }
        Self::from_raw(NonNull::new(mat_raw).unwrap())
    }
}

impl<T: FutureValue> Future<T> {
    /// Registers a callback to execute when the Future completes.
    pub fn then<F>(&self, view: &View, callback: F)
    where
        F: FnOnce(Result<T, String>, ViewRef<'_>) + 'static,
    {
        struct Payload<T> {
            callback: Box<dyn for<'a> FnOnce(Result<T, String>, ViewRef<'a>)>,
            view_raw: NonNull<_ImpressView>,
        }
        let payload = Box::new(Payload { callback: Box::new(callback), view_raw: view.raw });
        let user_data = Box::into_raw(payload) as *mut std::ffi::c_void;

        unsafe extern "C" fn ffi_callback<T: FutureValue>(
            user_data: *mut std::ffi::c_void,
            result: *const ImpressFutureResult,
        ) {
            // Reclaim the Boxed payload to ensure it is dropped/freed at the end of this scope.
            // SAFETY: `user_data` was allocated in `then` using `Box::into_raw`. The C++ Future
            // contract guarantees this callback is invoked exactly once (upon completion or
            // cancellation), meaning we reclaim ownership exactly once, avoiding double frees.
            let payload = unsafe { Box::from_raw(user_data as *mut Payload<T>) };

            let view_ref = ViewRef { raw: payload.view_raw, _marker: PhantomData };

            // SAFETY: `result` is a valid, aligned pointer to `ImpressFutureResult` guaranteed
            // by the FFI callback lifetime contract.
            let res = unsafe { &*result };

            if res.status.code == ImpressStatusCode::IMPRESS_STATUS_OK {
                // SAFETY: The Future type constraint guarantees `res.value` contains the correct variant.
                let val = unsafe { T::from_result_value(res.value) };
                (payload.callback)(Ok(val), view_ref);
            } else {
                let msg = if res.status.message.is_null() {
                    "Unknown future error".to_string()
                } else {
                    // SAFETY: `res.status.message` is a valid null-terminated C string pointer.
                    let c_str = unsafe { CStr::from_ptr(res.status.message) };
                    c_str.to_string_lossy().into_owned()
                };
                (payload.callback)(Err(msg), view_ref);
            }
        }

        // SAFETY: `ffi_callback` matches ImpressFutureVoidCallback function signature.
        unsafe {
            ImpressFutureThenVoid(self.raw.as_ptr(), Some(ffi_callback::<T>), user_data);
        }
    }
}
