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

use impeller_rs_bindgen::ImpellerMapping;
use impeller_rs_bindgen::ImpellerTexture;
use impeller_rs_bindgen::ImpellerTextureCreateWithContentsNew;
use impeller_rs_bindgen::ImpellerTextureCreateWithOpenGLTextureHandleNew;
use impeller_rs_bindgen::ImpellerTextureDescriptor;
use impeller_rs_bindgen::ImpellerTextureGetOpenGLHandle;
use impeller_rs_bindgen::ImpellerTextureRelease;
use impeller_rs_bindgen::ImpellerTextureRetain;

use crate::Context;

/// A reference to a texture whose data is resident on the GPU. These can be
/// referenced in draw calls and paints.
///
/// Creating textures is extremely expensive. Creating a single one can
/// typically comfortably blow the frame budget of an application. Textures
/// should be created on background threads.
///
/// WARNING: While textures themselves are thread safe, some context types
///          (like OpenGL) may need extra configuration to be able to operate
///          from multiple threads.
pub struct Texture {
    texture: ImpellerTexture,
}

impl Texture {
    /// Creates a texture with uncompressed bytes.
    ///
    /// Impeller will do its best to perform the transfer of this data to GPU
    /// memory with a minimal number of copies. Towards this end, it may need
    /// to send this data to a different thread for preparation and transfer.
    /// To facilitate this transfer, it is recommended that the content mapping
    /// have a release callback attached to it. When there is a release
    /// callback, Impeller assumes that collection of the data can be deferred
    /// till texture upload is done and can happen on a background thread. When
    /// there is no release callback, Impeller may try to perform an eager copy
    /// of the data if it needs to perform data preparation and transfer on a
    /// background thread.
    ///
    /// Whether an extra data copy actually occurs will always depend on the
    /// rendering backend in use. But it is best practice to provide a release
    /// callback and be resilient to the data being released in a deferred
    /// manner on a background thread.
    ///
    /// WARNING: Do **not** supply compressed image data directly (PNG, JPEG,
    /// etc...). This function only works with tightly packed decompressed
    /// data.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the `contents` parameter contains a pointer to valid
    /// image data (see WARNING about image data format above), the correct size for that
    /// data, and optionally a pointer to a valid callback function that will properly
    /// release the data when called. If `contents_on_release_user_data` is not null,
    /// it must point to a valid user data block that can be properly interpreted by
    /// the provided callback function.
    pub unsafe fn create_with_contents(
        context: &Context,
        descriptor: &ImpellerTextureDescriptor,
        contents: &ImpellerMapping,
        contents_on_release_user_data: *mut std::ffi::c_void,
    ) -> Option<Self> {
        // SAFETY: The caller ensures that the `contents` parameter contains a pointer to valid
        // image data, the correct size for that data, and optionally a pointer to a valid callback
        // function that will properly release the data when called. If `contents_on_release_user_data`
        // is not null, it points to a valid user data block that can be properly interpreted by
        // the provided callback function.
        unsafe {
            let texture = ImpellerTextureCreateWithContentsNew(
                context.as_impeller_context(),
                descriptor as *const ImpellerTextureDescriptor,
                contents as *const ImpellerMapping,
                contents_on_release_user_data,
            );

            if texture.is_null() {
                None
            } else {
                Some(Texture { texture })
            }
        }
    }

    /// Create a texture with an externally created OpenGL texture handle.
    ///
    /// Ownership of the handle is transferred over to Impeller after a
    /// successful call to this method. Impeller is responsible for calling
    /// glDeleteTextures on this handle. Do **not** collect this handle
    /// yourself as this will lead to a double-free.
    ///
    /// If the context is not an OpenGL context, this call will always fail.
    ///
    /// Returns the new Texture if successful, or None upon failure.
    ///
    /// # Safety
    ///
    /// The provided `handle` is created in the same OpenGL context as the
    /// `context` used by Impeller. If a different context is used, that
    /// context must be in the same sharegroup as Impeller's OpenGL context and
    /// all synchronization of texture contents must already be complete.
    pub unsafe fn create_with_opengl_texture_handle(
        context: &Context,
        descriptor: &ImpellerTextureDescriptor,
        handle: u64,
    ) -> Option<Self> {
        // SAFETY: The caller guarantees that the provided `handle` is created in the same
        // OpenGL context as the `context` used by Impeller. If a different context is used,
        // that context must be in the same sharegroup as Impeller's OpenGL context and all
        // synchronization of texture contents must already be complete.
        unsafe {
            let texture = ImpellerTextureCreateWithOpenGLTextureHandleNew(
                context.as_impeller_context(),
                descriptor as *const ImpellerTextureDescriptor,
                handle,
            );
            if texture.is_null() {
                None
            } else {
                Some(Texture { texture })
            }
        }
    }

    /// Creates a texture from the given raw `ImpellerTexture` pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `texture` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(texture: ImpellerTexture) -> Self {
        // SAFETY: The caller ensures that the provided `texture` is a valid pointer
        // properly obtained from Impeller. The call to `ImpellerTextureRetain` will
        // increment the reference count of the texture, ensuring that it will not be
        // released prematurely.
        unsafe {
            ImpellerTextureRetain(texture);
        }
        Texture { texture }
    }

    /// Returns the OpenGL texture handle associated with the Texture.
    ///
    /// # Safety
    ///
    /// While this method isn't inherently unsafe (apart from the FFI call),
    /// there is no practical use for the returned OpenGL texture handle,
    /// except in unsafe code. The caller is responsible for using the texture
    /// handle safely.
    pub unsafe fn get_opengl_handle(&self) -> u64 {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe { ImpellerTextureGetOpenGLHandle(self.texture) }
    }

    /// Returns the raw `ImpellerTexture` pointer from this `Texture`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_texture(&self) -> ImpellerTexture {
        self.texture
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        // SAFETY: The internal `texture` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerTextureRelease(self.texture);
        }
    }
}

impl ToOwned for Texture {
    type Owned = Texture;

    fn to_owned(&self) -> Self::Owned {
        // SAFETY: `self.texture` is guaranteed to be a valid ImpellerTexture pointer. The
        // call to from_impeller will increment the internal reference count, giving the
        // caller shared ownership of the Texture.
        unsafe { Texture::from_impeller(self.texture) }
    }
}

/// SAFETY: Textures are not mutable via this API once created.
unsafe impl Send for Texture {}
