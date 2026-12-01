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

use crate::View;

// Re-export attribute flag constants as u32.
/// Expected to be 3 floats.
pub const VERTEX_ATTRIBUTE_POSITION: u32 =
    ImpressVertexAttributeFlags::IMPRESS_VERTEX_ATTRIBUTE_POSITION as u32;
/// Expected to be 4 floats representing a tangent space quaternion.
pub const VERTEX_ATTRIBUTE_TANGENTS: u32 =
    ImpressVertexAttributeFlags::IMPRESS_VERTEX_ATTRIBUTE_TANGENTS as u32;
/// Expected to be 4 floats representing vertex colors (RGBA).
pub const VERTEX_ATTRIBUTE_COLOR: u32 =
    ImpressVertexAttributeFlags::IMPRESS_VERTEX_ATTRIBUTE_COLOR as u32;
/// Expected to be 2 floats representing texture coordinates (u, v).
pub const VERTEX_ATTRIBUTE_UV0: u32 =
    ImpressVertexAttributeFlags::IMPRESS_VERTEX_ATTRIBUTE_UV0 as u32;
/// Expected to be 2 floats representing texture coordinates (u, v).
pub const VERTEX_ATTRIBUTE_UV1: u32 =
    ImpressVertexAttributeFlags::IMPRESS_VERTEX_ATTRIBUTE_UV1 as u32;

/// CPU-side staging container for vertex and index mesh data.
///
/// Uniquely owned resource. Must be destroyed via `ImpressMeshDataDestroy` (handled via `Drop`).
pub struct MeshData {
    pub(crate) raw: NonNull<_ImpressMeshData>,
    _thread_marker: PhantomData<*const std::ffi::c_void>,
}

impl MeshData {
    /// Allocates CPU-side vertex and index buffers.
    ///
    /// `layout_flags` specifies the vertex attributes layout structure (e.g., combination of
    /// `VERTEX_ATTRIBUTE_*` constants).
    pub fn new(
        view: &View,
        max_vertices: i32,
        max_indices: i32,
        layout_flags: u32,
    ) -> Option<Self> {
        // SAFETY: view pointer is valid.
        let raw = unsafe {
            ImpressMeshDataCreate(view.raw.as_ptr(), max_vertices, max_indices, layout_flags)
        };
        NonNull::new(raw).map(|raw| Self { raw, _thread_marker: PhantomData })
    }

    /// Updates CPU-side vertex buffers for a specific vertex attribute channel using a typed slice.
    ///
    /// `buffer_index` specifies the index of the attribute buffer, and `offset_bytes` indicates
    /// the write offset within the buffer.
    pub fn update_vertices<T: bytemuck::Pod>(
        &self,
        buffer_index: i32,
        offset_bytes: i32,
        data: &[T],
    ) -> ImpressStatus {
        let size_bytes = std::mem::size_of_val(data);
        let len: i32 = size_bytes.try_into().expect("Vertex data size exceeds i32::MAX");
        // SAFETY: `raw` is valid, and the data slice is valid. The `bytemuck::Pod` bound
        // guarantees that `T` contains no uninitialized bytes or pointers, making it safe to
        // pass to foreign C code.
        unsafe {
            ImpressMeshDataUpdateVertices(
                self.raw.as_ptr(),
                buffer_index,
                offset_bytes,
                data.as_ptr() as *const std::ffi::c_void,
                len,
            )
        }
    }

    /// Updates the CPU-side index buffer using a typed slice.
    ///
    /// `offset_bytes` indicates the write offset within the index buffer.
    pub fn update_indices<T: bytemuck::Pod>(&self, offset_bytes: i32, data: &[T]) -> ImpressStatus {
        let size_bytes = std::mem::size_of_val(data);
        let len: i32 = size_bytes.try_into().expect("Index data size exceeds i32::MAX");
        // SAFETY: `raw` is valid, and the data slice is valid. The `bytemuck::Pod` bound
        // guarantees that `T` contains no uninitialized bytes or pointers, making it safe to
        // pass to foreign C code.
        unsafe {
            ImpressMeshDataUpdateIndices(
                self.raw.as_ptr(),
                offset_bytes,
                data.as_ptr() as *const std::ffi::c_void,
                len,
            )
        }
    }
}

impl Drop for MeshData {
    fn drop(&mut self) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressMeshDataDestroy(self.raw.as_ptr());
        }
    }
}

// SAFETY: The underlying CPU-side geometry data buffers are thread-compatible.
unsafe impl Send for MeshData {}

/// GPU-backed Mesh resource ready for rendering.
///
/// Ref-counted wrapper. Releasing is managed automatically via `Drop` and cloning increments
/// the reference count.
pub struct Mesh {
    pub(crate) raw: NonNull<_ImpressMeshRef>,
    _thread_marker: PhantomData<*const std::ffi::c_void>,
}

impl Mesh {
    /// Creates a GPU-backed Mesh resource initialized with the contents of the given CPU MeshData.
    pub fn new(view: &View, mesh_data: &MeshData) -> Option<Self> {
        // SAFETY: both view and mesh_data pointers are valid.
        let raw = unsafe { ImpressMeshCreate(view.raw.as_ptr(), mesh_data.raw.as_ptr()) };
        NonNull::new(raw).map(|raw| Self { raw, _thread_marker: PhantomData })
    }

    /// Uploads/Updates the GPU mesh buffers with the current contents of the given CPU MeshData.
    pub fn update(&self, mesh_data: &MeshData) {
        // SAFETY: both pointers are valid.
        unsafe {
            ImpressMeshUpdateMeshData(self.raw.as_ptr(), mesh_data.raw.as_ptr());
        }
    }
}

impl Clone for Mesh {
    fn clone(&self) -> Self {
        // SAFETY: `raw` is valid. Increment C++ ref count.
        unsafe {
            ImpressMeshRetain(self.raw.as_ptr());
        }
        Self { raw: self.raw, _thread_marker: PhantomData }
    }
}

impl Drop for Mesh {
    fn drop(&mut self) {
        // SAFETY: `raw` is valid. Decrement C++ ref count.
        unsafe {
            ImpressMeshRelease(self.raw.as_ptr());
        }
    }
}
