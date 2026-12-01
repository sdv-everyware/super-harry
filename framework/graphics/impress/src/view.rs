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
use std::ffi::CString;
use std::marker::PhantomData;
use std::ptr::NonNull;

pub use impress_rs_bindgen::FilamentBackendType as BackendType;

use crate::{material, Future, IblAsset, Material, Node, RenderFence, RenderTarget};

/// Safe wrapper around the core Impress Engine and Scene context (`ImpressView`).
///
/// A uniquely owned context managing a view container, rendering thread,
/// swapchains, input dispatch, and the root scene graph.
pub struct View {
    pub(crate) raw: NonNull<_ImpressView>,
    pub(crate) ref_handle: ViewRef<'static>,
    /// Heap-allocated raw pointer to the user's leaked `Box<dyn EglImageProvider>` trait object.
    /// Double-boxed and leaked to convert the 16-byte fat pointer into a thin 8-byte `void*`
    /// context payload for C++.
    leaked_provider_box: Option<*mut Box<dyn EglImageProvider>>,
    /// Heap-allocated raw pointer to the C-compatible `ImpressEglImageProvider` callback struct.
    /// Leaked and kept alive for the lifetime of the `View` so Filament's C++ side can invoke
    /// its callbacks.
    leaked_ffi_provider_struct: Option<*mut ImpressEglImageProvider>,
    _thread_marker: PhantomData<*const std::ffi::c_void>,
}

/// Trait representing an external EGLImage supplier for custom swapchains.
pub trait EglImageProvider {
    /// Invoked before rendering a frame to obtain the active EGLImage and dimensions.
    ///
    /// Must return a tuple of `(egl_image_pointer, width, height)`.
    fn acquire_image(&mut self) -> Option<(*mut std::ffi::c_void, u32, u32)>;

    /// Invoked after GPU frame rendering completion to release/recycle the image.
    fn release_image(&mut self, egl_image: *mut std::ffi::c_void);
}

/// Callback trampoline for acquiring an EGLImage.
///
/// This function is called by Filament's rendering thread when preparing a frame.
///
/// # Safety
///
/// This function is called from C/C++ FFI boundaries and relies on raw pointers.
/// The caller must guarantee the following preconditions to avoid undefined behavior:
/// 1. `user_data` must be a valid, non-null pointer to an allocated `Box<dyn EglImageProvider>`
///    which was leaked using `Box::into_raw`.
/// 2. The memory pointed to by `user_data` must remain allocated and valid for the entire
///    duration of this call.
/// 3. `out_width` and `out_height` must either be null or point to valid, aligned, and writeable
///    `u32` memory locations.
/// 4. This function is thread-safe, but concurrent calls must not violate exclusive access to the
///    underlying `EglImageProvider` implementation.
unsafe extern "C" fn acquire_egl_image_trampoline(
    user_data: *mut std::ffi::c_void,
    out_width: *mut u32,
    out_height: *mut u32,
) -> *mut std::ffi::c_void {
    // SAFETY: The safety contract of `acquire_egl_image_trampoline` guarantees that `user_data`
    // is a valid, aligned, non-null pointer to a leaked `Box<dyn EglImageProvider>`.
    let provider = unsafe { &mut *(user_data as *mut Box<dyn EglImageProvider>) };
    if let Some((image, w, h)) = provider.acquire_image() {
        if !out_width.is_null() {
            // SAFETY: The safety contract of `acquire_egl_image_trampoline` guarantees that
            // `out_width` is a valid aligned pointer if not null.
            unsafe {
                *out_width = w;
            }
        }
        if !out_height.is_null() {
            // SAFETY: The safety contract of `acquire_egl_image_trampoline` guarantees that
            // `out_height` is a valid aligned pointer if not null.
            unsafe {
                *out_height = h;
            }
        }
        image
    } else {
        std::ptr::null_mut()
    }
}

/// Callback trampoline for releasing an EGLImage.
///
/// This function is called by the FFI layer on a background thread when Filament finishes
/// rendering to the EGLImage.
///
/// # Safety
///
/// This function is called from C/C++ FFI boundaries and relies on raw pointers.
/// The caller must guarantee the following preconditions to avoid undefined behavior:
/// 1. `user_data` must be a valid, non-null pointer to an allocated `Box<dyn EglImageProvider>`
///    which was leaked using `Box::into_raw`.
/// 2. The memory pointed to by `user_data` must remain allocated and valid for the entire
///    duration of this call.
/// 3. `egl_image` must be a valid raw EGLImage handle previously returned by `acquire_image`.
unsafe extern "C" fn release_egl_image_trampoline(
    user_data: *mut std::ffi::c_void,
    egl_image: *mut std::ffi::c_void,
) {
    // SAFETY: The safety contract of `release_egl_image_trampoline` guarantees that `user_data`
    // is a valid, aligned, non-null pointer to a leaked `Box<dyn EglImageProvider>`.
    let provider = unsafe { &mut *(user_data as *mut Box<dyn EglImageProvider>) };
    provider.release_image(egl_image);
}

impl View {
    /// Creates a standalone Impress view using a NOOP (non-rendering) graphics backend.
    ///
    /// `title` is the user-visible title of the view. Can be empty, in which case it
    /// defaults to "Impress Interop".
    pub fn new_noop(title: &str) -> Option<Self> {
        let title_c = CString::new(title).ok()?;
        // SAFETY: CString guarantees title_c is null-terminated and valid.
        let raw = unsafe { ImpressViewCreate(title_c.as_ptr()) };
        let raw_nonnull = NonNull::new(raw)?;
        Some(Self {
            raw: raw_nonnull,
            ref_handle: ViewRef { raw: raw_nonnull, _marker: PhantomData },
            leaked_provider_box: None,
            leaked_ffi_provider_struct: None,
            _thread_marker: PhantomData,
        })
    }

    /// Creates and sets up a standalone hosted Impress view.
    ///
    /// Useful when rendering off-screen or headlessly.
    ///
    /// `title` is the user-visible title of the view. Can be empty.
    /// `shared_egl_context` is an optional pointer to an EGLContext to share GPU resources with.
    /// `width` is the initial width of the offscreen swapchain.
    /// `height` is the initial height of the offscreen swapchain.
    /// `backend_type` is the Filament backend to use. NOOP is typically used for testing.
    ///
    /// # Safety
    ///
    /// `shared_egl_context` must be a valid pointer to an EGL context if not null.
    pub unsafe fn new_hosted(
        title: &str,
        shared_egl_context: *mut std::ffi::c_void,
        width: u32,
        height: u32,
        backend_type: BackendType,
    ) -> Option<Self> {
        let title_c = CString::new(title).ok()?;
        // SAFETY: CString guarantees title_c is null-terminated and valid.
        let raw = unsafe {
            ImpressViewCreateHosted(
                title_c.as_ptr(),
                shared_egl_context,
                width,
                height,
                backend_type,
            )
        };
        let raw_nonnull = NonNull::new(raw)?;
        Some(Self {
            raw: raw_nonnull,
            ref_handle: ViewRef { raw: raw_nonnull, _marker: PhantomData },
            leaked_provider_box: None,
            leaked_ffi_provider_struct: None,
            _thread_marker: PhantomData,
        })
    }

    /// Creates and sets up a hosted view tied to a native window surface.
    ///
    /// Allocates internal Filament swapchains targeting the provided native window pointer.
    ///
    /// `title` is the user-visible title of the view. Can be empty.
    /// `shared_gl_context` is an optional pointer to an EGL/GL context to share GPU resources with.
    /// `native_window_ptr` is the OS-specific native window handle (e.g., ANativeWindow* on
    /// Android).
    ///
    /// # Safety
    ///
    /// `shared_gl_context` and `native_window_ptr` must be valid, platform-appropriate pointers.
    pub unsafe fn new_hosted_on_window(
        title: &str,
        shared_gl_context: *mut std::ffi::c_void,
        native_window_ptr: *mut std::ffi::c_void,
    ) -> Option<Self> {
        let title_c = CString::new(title).ok()?;
        // SAFETY: CString guarantees title_c is null-terminated and valid.
        let raw = unsafe {
            ImpressViewCreateHostedOnWindow(title_c.as_ptr(), shared_gl_context, native_window_ptr)
        };
        let raw_nonnull = NonNull::new(raw)?;
        Some(Self {
            raw: raw_nonnull,
            ref_handle: ViewRef { raw: raw_nonnull, _marker: PhantomData },
            leaked_provider_box: None,
            leaked_ffi_provider_struct: None,
            _thread_marker: PhantomData,
        })
    }

    /// Creates and sets up a hosted Impress view driven by an external EGLImage provider.
    ///
    /// # Safety
    ///
    /// `egl_display` must be a valid, initialized EGLDisplay connection.
    /// `shared_egl_context` must be a valid, platform-appropriate EGLContext if not null.
    pub unsafe fn new_hosted_with_egl_platform(
        title: &str,
        egl_display: *mut std::ffi::c_void,
        shared_egl_context: *mut std::ffi::c_void,
        provider: Box<dyn EglImageProvider>,
    ) -> Option<Self> {
        let title_c = CString::new(title).ok()?;

        // Leak the provider Box so it remains alive for the duration of the View.
        let leaked_provider_box = Box::into_raw(Box::new(provider));

        // Create the C-compatible callback struct so Impress/Filament can properly call our
        // callbacks.  Leak the struct so that it remains active for the lifetime of the View.
        // We pass the leaked_provider_box as user_data to the FFI callbacks so they can
        // properly and safely access our Rust provider.
        let ffi_provider = Box::new(ImpressEglImageProvider {
            acquire_egl_image: Some(acquire_egl_image_trampoline),
            release_egl_image: Some(release_egl_image_trampoline),
            user_data: leaked_provider_box as *mut std::ffi::c_void,
        });
        let leaked_ffi_provider_struct = Box::into_raw(ffi_provider);

        // SAFETY: CString guarantees title_c is null-terminated. We pass the EGLDisplay,
        // EGLContext, and C-compatible provider structure to the FFI call.
        let raw = unsafe {
            ImpressViewCreateHostedWithEglPlatform(
                title_c.as_ptr(),
                egl_display,
                shared_egl_context,
                leaked_ffi_provider_struct,
            )
        };
        let raw_nonnull = NonNull::new(raw).or_else(|| {
            // SAFETY: Hosted view creation failed, so we must reclaim ownership of
            // the leaked pointers to prevent a memory leak. Both pointers were valid,
            // non-null raw pointers obtained immediately above via Box::into_raw.
            unsafe {
                let _ = Box::from_raw(leaked_ffi_provider_struct);
                let _ = Box::from_raw(leaked_provider_box);
            }
            None
        })?;

        Some(Self {
            raw: raw_nonnull,
            ref_handle: ViewRef { raw: raw_nonnull, _marker: PhantomData },
            leaked_provider_box: Some(leaked_provider_box),
            leaked_ffi_provider_struct: Some(leaked_ffi_provider_struct),
            _thread_marker: PhantomData,
        })
    }

    /// Wraps an existing, externally managed C++ View instance into a C API handle.
    ///
    /// No lifecycle ownership is claimed; dropping the returned wrapper will free
    /// the wrapper block but will NOT delete the native View pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `cpp_view_ptr` is a valid pointer.
    pub unsafe fn new_from_existing(cpp_view_ptr: *mut std::ffi::c_void) -> Option<Self> {
        // SAFETY: The caller guarantees that cpp_view_ptr is a valid pointer.
        let raw = unsafe { ImpressViewCreateFromExisting(cpp_view_ptr) };
        let raw_nonnull = NonNull::new(raw)?;
        Some(Self {
            raw: raw_nonnull,
            ref_handle: ViewRef { raw: raw_nonnull, _marker: PhantomData },
            leaked_provider_box: None,
            leaked_ffi_provider_struct: None,
            _thread_marker: PhantomData,
        })
    }
}

/// Borrowed handle representing a reference to an active Impress View context.
///
/// Can be copied and passed freely to asynchronous callbacks running on the Frame Thread.
#[derive(Copy, Clone, Debug)]
pub struct ViewRef<'a> {
    pub(crate) raw: NonNull<_ImpressView>,
    pub(crate) _marker: PhantomData<&'a _ImpressView>,
}

impl std::ops::Deref for View {
    type Target = ViewRef<'static>;

    fn deref(&self) -> &Self::Target {
        &self.ref_handle
    }
}

impl<'a> ViewRef<'a> {
    /// Creates a RenderTarget wrapper around an external native OpenGL Texture ID.
    ///
    /// Essential for direct external compositing (e.g., rendering directly into an
    /// external texture allocated by system window managers or graphics buffers).
    ///
    /// `native_texture_id` is the raw GL texture ID.
    /// `width` is the width of the texture destination in pixels.
    /// `height` is the height of the texture destination in pixels.
    pub fn create_render_target_from_external_texture(
        &self,
        native_texture_id: u32,
        width: u32,
        height: u32,
    ) -> Option<RenderTarget> {
        // SAFETY: self.raw is a valid pointer.
        let raw = unsafe {
            ImpressRenderTargetCreateFromExternalTexture(
                self.raw.as_ptr(),
                native_texture_id,
                width,
                height,
            )
        };
        NonNull::new(raw).map(RenderTarget::from_raw)
    }

    /// Binds a specific RenderTarget as the primary visual output of the view.
    pub fn set_render_target(&self, target: &RenderTarget) {
        // SAFETY: self.raw and target.raw are valid pointers.
        unsafe {
            ImpressViewSetRenderTarget(self.raw.as_ptr(), target.raw.as_ptr());
        }
    }

    /// Injects a sync fence into the GPU command stream and returns a handle.
    pub fn create_render_fence(&self) -> Option<RenderFence> {
        // SAFETY: self.raw is a valid pointer.
        let raw = unsafe { ImpressViewCreateRenderFence(self.raw.as_ptr()) };
        NonNull::new(raw).map(RenderFence::from_raw)
    }

    /// Blocks the calling thread until the GPU has passed the injected fence.
    ///
    /// Returns true if the condition was satisfied, false on timeout or error.
    pub fn wait_render_fence(&self, fence: &RenderFence, timeout_nanos: u64) -> bool {
        // SAFETY: self.raw and fence.raw are valid pointers.
        unsafe { ImpressViewWaitRenderFence(self.raw.as_ptr(), fence.raw.as_ptr(), timeout_nanos) }
    }

    /// Triggers initial Setup of Impress.
    ///
    /// Called automatically when using the "Hosted" create functions.
    pub fn setup(&self) {
        // SAFETY: `raw` is a valid NonNull pointer pointing to a valid ImpressView.
        unsafe {
            ImpressViewSetup(self.raw.as_ptr());
        }
    }

    /// Renders the next frame of the view under the current vsync interval clocks.
    ///
    /// Updates animations, physics simulation, component ticks, and issues draw
    /// calls to the pipeline.
    ///
    /// `previous_vsync_nanos` is the timestamp of the previous vsync mark in nanoseconds.
    /// `next_vsync_nanos` is the expected timestamp of the next vsync mark in nanoseconds.
    pub fn render_next_frame(&self, previous_vsync_nanos: u64, next_vsync_nanos: u64) {
        // SAFETY: `raw` is a valid NonNull pointer pointing to a valid ImpressView.
        unsafe {
            ImpressViewRenderNextFrame(self.raw.as_ptr(), previous_vsync_nanos, next_vsync_nanos);
        }
    }

    /// Sets the window viewport bounds size in pixels.
    pub fn resize(&self, width: u32, height: u32) {
        // SAFETY: `raw` is a valid NonNull pointer pointing to a valid ImpressView.
        unsafe {
            ImpressViewResize(self.raw.as_ptr(), width, height);
        }
    }

    /// Dispatches standard cursor/touch inputs to the view's InputManager.
    ///
    /// Coordinates map directly to the viewport coordinates space.
    pub fn send_pointer_event(&self, stage: ImpressPointerStage, x: f32, y: f32) {
        // SAFETY: `raw` is a valid NonNull pointer pointing to a valid ImpressView.
        unsafe {
            ImpressViewSendPointerEvent(self.raw.as_ptr(), stage, x, y);
        }
    }

    /// Dispatches key configurations to the view's InputManager.
    pub fn send_key_event(&self, action: ImpressKeyAction, key_code: i32) {
        // SAFETY: `raw` is a valid NonNull pointer pointing to a valid ImpressView.
        unsafe {
            ImpressViewSendKeyEvent(self.raw.as_ptr(), action, key_code);
        }
    }

    /// Loads a glTF scene asynchronously. Returns loader Future task handle.
    pub fn load_model(&self, path: &str) -> Option<Future<Node>> {
        let path_c = CString::new(path).ok()?;
        // SAFETY: `raw` is valid, and CString guarantees path_c is null-terminated.
        let raw = unsafe { ImpressViewLoadModel(self.raw.as_ptr(), path_c.as_ptr()) };
        NonNull::new(raw).map(Future::from_raw)
    }

    /// Creates an Impress Node.
    pub fn create_node(&self) -> Option<Node> {
        // SAFETY: `raw` is a valid NonNull pointer pointing to a valid ImpressView.
        let raw = unsafe { ImpressViewCreateNode(self.raw.as_ptr()) };
        // SAFETY: raw is a valid handle returned by the FFI call ImpressViewCreateNode.
        if unsafe { ImpressNodeIsValid(raw) } {
            Some(Node { raw })
        } else {
            None
        }
    }

    /// Destroys the Impress Node passed in.
    pub fn destroy_node(&self, node: Node) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressViewDestroyNode(self.raw.as_ptr(), node.raw);
        }
    }

    /// Loads a pre-baked environment reflections and irradiance asset file.
    pub fn load_image_based_lighting(&self, path: &str) -> Option<Future<IblAsset>> {
        let path_c = CString::new(path).ok()?;
        // SAFETY: `raw` is valid.
        let raw = unsafe { ImpressViewLoadImageBasedLighting(self.raw.as_ptr(), path_c.as_ptr()) };
        NonNull::new(raw).map(Future::from_raw)
    }

    /// Binds an environment image-based light asset maps container to the view scene.
    pub fn set_image_based_lighting(&self, ibl: &IblAsset) {
        // SAFETY: both pointers are valid.
        unsafe {
            ImpressViewSetImageBasedLighting(self.raw.as_ptr(), ibl.raw.as_ptr());
        }
    }

    /// Get the active camera node of the view.
    pub fn get_camera_node(&self) -> Option<Node> {
        // SAFETY: `raw` is valid.
        let node_raw = unsafe { ImpressViewGetCameraNode(self.raw.as_ptr()) };
        // SAFETY: node_raw is a valid handle returned by the FFI call ImpressViewGetCameraNode.
        if unsafe { ImpressNodeIsValid(node_raw) } {
            Some(Node { raw: node_raw })
        } else {
            None
        }
    }

    /// Loads a GltfMaterial asynchronously based on the given spec.
    ///
    /// Returns a future that resolves to a [`Material`] representing the loaded GltfMaterial.
    pub fn load_gltf_material(&self, spec: material::Spec) -> Option<Future<Material>> {
        // SAFETY: self.raw is a valid pointer.
        let raw = unsafe { ImpressViewLoadGltfMaterial(self.raw.as_ptr(), spec.to_ffi()) };
        NonNull::new(raw).map(Future::from_raw)
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: `raw` is a valid NonNull pointer.
        unsafe {
            ImpressViewDestroy(self.raw.as_ptr());
        }

        if let Some(ptr) = self.leaked_provider_box {
            // SAFETY: Re-box the pointer to drop the memory cleanly.
            let _ = unsafe { Box::from_raw(ptr) };
        }

        if let Some(ptr) = self.leaked_ffi_provider_struct {
            // SAFETY: Re-box the pointer to drop the memory cleanly.
            let _ = unsafe { Box::from_raw(ptr) };
        }
    }
}
