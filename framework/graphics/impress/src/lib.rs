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

//! Safe, rich Rust API for the Impress graphics engine.
//!
//! # Lifetime and Ownership Taxonomy
//!
//! Wrapper types in this API map directly to C API objects, falling into three categories:
//!
//! 1. **Value Handles** (e.g., [`Node`], components like [`Camera`], [`Light`]):
//!    Lightweight structs passed by value that behave like weak pointers to C++ engine
//!    objects. They are copyable and have no allocation/deallocation overhead.
//!
//! 2. **Ref-Counted Resource References** (e.g., [`Mesh`], [`IblAsset`], [`Material`],
//!    [`RenderTarget`]):
//!    Opaque reference wrappers that manage shared engine resources. Underlying C++
//!    objects are kept alive via internal reference counting (`Retain`/`Release` calls),
//!    which are automatically managed via Rust's [`Clone`] and [`Drop`] traits.
//!
//! 3. **Unique Opaque Pointers** (e.g., [`View`], [`MeshData`], [`RenderFence`]):
//!    Opaque wrappers representing uniquely owned contexts or helpers. Created once and
//!    must be destroyed exactly once (managed automatically via Rust's [`Drop`] trait).

/// Impress Component definitions.
pub mod component;
mod future;
/// Impress Material definitions.
pub mod material;
mod mesh_buffer;
mod node;
mod render_fence;
mod render_target;
/// Impress View definitions.
pub mod view;

// Impress Objects
pub use component::{
    Camera, Component, GltfAnimator, GltfRenderer, GltfScene, Light, MeshRenderer,
};
pub use future::{Future, IblAsset};
pub use material::Material;
pub use mesh_buffer::{
    Mesh, MeshData, VERTEX_ATTRIBUTE_COLOR, VERTEX_ATTRIBUTE_POSITION, VERTEX_ATTRIBUTE_TANGENTS,
    VERTEX_ATTRIBUTE_UV0, VERTEX_ATTRIBUTE_UV1,
};
pub use node::Node;
pub use render_fence::RenderFence;
pub use render_target::RenderTarget;
pub use view::{EglImageProvider, View, ViewRef};

// Re-export basic FFI types and enums that are useful for clients.
pub use impress_rs_bindgen::ImpressFloat2 as Float2;
pub use impress_rs_bindgen::ImpressFloat3 as Float3;
pub use impress_rs_bindgen::ImpressFloat4 as Float4;
pub use impress_rs_bindgen::ImpressKeyAction as KeyAction;
pub use impress_rs_bindgen::ImpressLightType as LightType;
pub use impress_rs_bindgen::ImpressPointerStage as PointerStage;
pub use impress_rs_bindgen::ImpressQuatF as Quat;
pub use impress_rs_bindgen::ImpressStatus as Status;
pub use impress_rs_bindgen::ImpressStatusCode as StatusCode;
/// Converts a normal vector component to a tangent quaternion.
///
/// Re-implemented in Rust from the Filament math library.
pub fn normal_to_tangent(normal: Float3) -> Quat {
    let normal_v3 = glam::Vec3::new(normal.x, normal.y, normal.z).normalize();
    let k_right = glam::Vec3::X;
    let k_up = glam::Vec3::Y;
    let temp_axis = if normal_v3.dot(k_right).abs() < 0.99 { k_right } else { k_up };

    let mut fake_bitangent = temp_axis.cross(normal_v3);

    // Gram-Schmidt orthonormalize.
    let fake_tangent = temp_axis - normal_v3 * normal_v3.dot(temp_axis);
    fake_bitangent = fake_bitangent
        - fake_tangent * fake_tangent.dot(fake_bitangent)
        - normal_v3 * normal_v3.dot(fake_bitangent);

    let m0 = fake_tangent;
    let m1 = fake_bitangent;
    let m2 = normal_v3;

    let new_bitangent = m2.cross(m0);
    let mat = glam::Mat3::from_cols(m0, new_bitangent, m2);
    let mut q = glam::Quat::from_mat3(&mat);
    q = q.normalize();
    if q.w < 0.0 {
        q = -q;
    }

    let bias = 1.0 / 32767.0;
    if q.w < bias {
        q.w = bias;
        let factor = (1.0 - bias * bias).sqrt();
        q.x *= factor;
        q.y *= factor;
        q.z *= factor;
    }

    if m0.cross(m2).dot(m1) < 0.0 {
        q = -q;
    }

    Quat { x: q.x, y: q.y, z: q.z, w: q.w }
}

/// Converts a `glam::Quat` to a native `Quat`.
pub fn glam_to_quat(q: glam::Quat) -> Quat {
    Quat { x: q.x, y: q.y, z: q.z, w: q.w }
}

/// Converts a native `Quat` to a `glam::Quat`.
pub fn quat_to_glam(q: Quat) -> glam::Quat {
    glam::Quat::from_xyzw(q.x, q.y, q.z, q.w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_api_compilation() {
        // Safe placeholder to verify types are defined and importable
        let _view: Option<View> = None;
        let _node: Option<Node> = None;
        let _component: Option<&dyn Component> = None;
        let _mesh: Option<Mesh> = None;
        let _mesh_data: Option<MeshData> = None;

        // Verify clean renamed enums and math types are importable
        let _f3: Option<Float3> = None;
        let _q: Option<Quat> = None;
        let _b: Option<view::BackendType> = None;
        let _c: Option<component::ComponentType> = None;
        let _s: Option<material::Spec> = None;
    }

    #[test]
    #[ignore]
    fn test_noop_creation() {
        let view = View::new_noop("TestNoop");
        assert!(view.is_some());
    }
}
