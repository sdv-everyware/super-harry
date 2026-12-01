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
use std::ffi::{CStr, CString};
use std::marker::PhantomData;

use crate::{Camera, GltfAnimator, GltfRenderer, GltfScene, Light, MeshRenderer};

/// Safe wrapper for `ImpressNode`, representing an entity in the Impress scene graph.
///
/// A Node dictates the 3D transform (position, rotation, scale) of its attached
/// components. Nodes can be parented to other nodes. This is a copyable value handle
/// behaving like a weak pointer to the C++ engine object.
#[derive(Copy, Clone, Debug)]
pub struct Node {
    pub(crate) raw: ImpressNodeHandle,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.raw.opaque == other.raw.opaque
    }
}

impl Eq for Node {}

impl Node {
    /// Checks if this node is still valid in the scene graph.
    pub fn is_valid(&self) -> bool {
        // SAFETY: `raw` is a valid handle.
        unsafe { ImpressNodeIsValid(self.raw) }
    }

    /// Configures the node's parent in the scene graph.
    pub fn set_parent(&self, parent: &Node) {
        // SAFETY: both handles are valid.
        unsafe {
            ImpressNodeSetParent(self.raw, parent.raw);
        }
    }

    /// Returns the parent node wrapper. Returns `None` if the node is root.
    pub fn get_parent(&self) -> Option<Node> {
        // SAFETY: `raw` is a valid handle.
        let parent_raw = unsafe { ImpressNodeGetParent(self.raw) };
        // SAFETY: parent_raw is a valid handle returned by the FFI call ImpressNodeGetParent.
        if unsafe { ImpressNodeIsValid(parent_raw) } {
            Some(Node { raw: parent_raw })
        } else {
            None
        }
    }

    /// Sets position vector relative to parent coordinates.
    pub fn set_local_position(&self, position: ImpressFloat3) {
        // SAFETY: `raw` is a valid handle.
        unsafe {
            ImpressNodeSetLocalPosition(self.raw, position);
        }
    }

    /// Gets position vector relative to parent coordinates.
    pub fn get_local_position(&self) -> ImpressFloat3 {
        // SAFETY: `raw` is a valid handle.
        unsafe { ImpressNodeGetLocalPosition(self.raw) }
    }

    /// Sets rotation quaternion relative to parent coordinates.
    pub fn set_local_rotation(&self, rotation: ImpressQuatF) {
        // SAFETY: `raw` is a valid handle.
        unsafe {
            ImpressNodeSetLocalRotation(self.raw, rotation);
        }
    }

    /// Gets rotation quaternion relative to parent coordinates.
    pub fn get_local_rotation(&self) -> ImpressQuatF {
        // SAFETY: `raw` is a valid handle.
        unsafe { ImpressNodeGetLocalRotation(self.raw) }
    }

    /// Sets local scaling properties.
    pub fn set_local_scale(&self, scale: ImpressFloat3) {
        // SAFETY: `raw` is a valid handle.
        unsafe {
            ImpressNodeSetLocalScale(self.raw, scale);
        }
    }

    /// Gets local scaling properties.
    pub fn get_local_scale(&self) -> ImpressFloat3 {
        // SAFETY: `raw` is a valid handle.
        unsafe { ImpressNodeGetLocalScale(self.raw) }
    }

    /// Computes and returns the local 4x4 transform matrix (TRS).
    pub fn get_local_transform(&self) -> glam::Mat4 {
        let pos = self.get_local_position();
        let rot = self.get_local_rotation();
        let scale = self.get_local_scale();
        glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::new(scale.x, scale.y, scale.z),
            glam::Quat::from_xyzw(rot.x, rot.y, rot.z, rot.w),
            glam::Vec3::new(pos.x, pos.y, pos.z),
        )
    }

    /// Retrieves the `GltfScene` component attached to this node if present.
    pub fn get_gltf_scene(&self) -> Option<GltfScene<'_>> {
        // SAFETY: `raw` is a valid handle.
        let comp = unsafe {
            ImpressNodeGetComponent(self.raw, ImpressComponentType::IMPRESS_COMPONENT_GLTF_SCENE)
        };
        // SAFETY: comp is a valid handle returned by the FFI call ImpressNodeGetComponent.
        if unsafe { ImpressComponentIsValid(comp) } {
            Some(GltfScene { raw: comp, _marker: PhantomData })
        } else {
            None
        }
    }

    /// Retrieves the `GltfRenderer` component attached to this node if present.
    pub fn get_gltf_renderer(&self) -> Option<GltfRenderer<'_>> {
        // SAFETY: `raw` is a valid handle.
        let comp = unsafe {
            ImpressNodeGetComponent(self.raw, ImpressComponentType::IMPRESS_COMPONENT_GLTF_RENDERER)
        };
        // SAFETY: comp is a valid handle returned by the FFI call ImpressNodeGetComponent.
        if unsafe { ImpressComponentIsValid(comp) } {
            Some(GltfRenderer { raw: comp, _marker: PhantomData })
        } else {
            None
        }
    }

    /// Retrieves the `MeshRenderer` component attached to this node if present.
    pub fn get_mesh_renderer(&self) -> Option<MeshRenderer<'_>> {
        // SAFETY: `raw` is a valid handle.
        let comp = unsafe {
            ImpressNodeGetComponent(self.raw, ImpressComponentType::IMPRESS_COMPONENT_MESH_RENDERER)
        };
        // SAFETY: comp is a valid handle returned by the FFI call ImpressNodeGetComponent.
        if unsafe { ImpressComponentIsValid(comp) } {
            Some(MeshRenderer { raw: comp, _marker: PhantomData })
        } else {
            None
        }
    }

    /// Attaches a new `GltfAnimator` component to this node.
    pub fn add_gltf_animator(&self) -> Option<GltfAnimator<'_>> {
        // SAFETY: `raw` is a valid handle.
        let comp = unsafe { ImpressNodeAddComponentGltfAnimator(self.raw) };
        // SAFETY: comp is a valid handle returned by the FFI call
        // ImpressNodeAddComponentGltfAnimator.
        if unsafe { ImpressComponentIsValid(comp) } {
            Some(GltfAnimator { raw: comp, _marker: PhantomData })
        } else {
            None
        }
    }

    /// Retrieves the `Camera` component attached to this node if present.
    pub fn get_camera(&self) -> Option<Camera<'_>> {
        // SAFETY: `raw` is a valid handle.
        let comp = unsafe {
            ImpressNodeGetComponent(self.raw, ImpressComponentType::IMPRESS_COMPONENT_CAMERA)
        };
        // SAFETY: comp is a valid handle returned by the FFI call ImpressNodeGetComponent.
        if unsafe { ImpressComponentIsValid(comp) } {
            Some(Camera { raw: comp, _marker: PhantomData })
        } else {
            None
        }
    }

    /// Attaches a new standard `Light` source component of the given type.
    pub fn add_light(&self, light_type: ImpressLightType) -> Option<Light<'_>> {
        // SAFETY: `raw` is a valid handle.
        let comp = unsafe { ImpressNodeAddComponentLight(self.raw, light_type) };
        // SAFETY: comp is a valid handle returned by the FFI call
        // ImpressNodeAddComponentLight.
        if unsafe { ImpressComponentIsValid(comp) } {
            Some(Light { raw: comp, _marker: PhantomData })
        } else {
            None
        }
    }

    /// Attaches a new `MeshRenderer` component configured for `primitive_count` primitives.
    pub fn add_mesh_renderer(&self, primitive_count: u32) -> Option<MeshRenderer<'_>> {
        // SAFETY: `raw` is a valid handle.
        let comp = unsafe { ImpressNodeAddMeshRenderer(self.raw, primitive_count) };
        // SAFETY: comp is a valid handle returned by the FFI call
        // ImpressNodeAddMeshRenderer.
        if unsafe { ImpressComponentIsValid(comp) } {
            Some(MeshRenderer { raw: comp, _marker: PhantomData })
        } else {
            None
        }
    }

    /// Detaches and destroys a component of the given type from this node.
    pub fn remove_component(&self, component_type: ImpressComponentType) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressNodeRemoveComponent(self.raw, component_type);
        }
    }

    /// Returns a vector containing the node's direct children.
    pub fn get_children(&self) -> Vec<Node> {
        // SAFETY: `raw` is a valid handle.
        let count = unsafe { ImpressNodeGetChildrenCount(self.raw) } as usize;
        let mut out_children = vec![ImpressNodeHandle { opaque: [0; 2] }; count];
        // SAFETY: `raw` is a valid handle, and `out_children` is allocated to hold
        // `count` elements.
        unsafe {
            ImpressNodeGetChildren(self.raw, out_children.as_mut_ptr(), count);
        }
        out_children.into_iter().map(|raw| Node { raw }).collect()
    }

    /// Searches child hierarchy recursively for a child node matching the given name.
    pub fn find_by_name(&self, name: &str) -> Option<Node> {
        let name_c = CString::new(name).ok()?;
        // SAFETY: `raw` is valid, name_c is null-terminated.
        let child_raw = unsafe { ImpressNodeFindByName(self.raw, name_c.as_ptr()) };
        // SAFETY: child_raw is a valid handle returned by the FFI call ImpressNodeFindByName.
        if unsafe { ImpressNodeIsValid(child_raw) } {
            Some(Node { raw: child_raw })
        } else {
            None
        }
    }

    /// Sets the enabled state of the node.
    pub fn set_enabled(&self, enabled: bool) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressNodeSetEnabled(self.raw, enabled);
        }
    }

    /// Checks if the node is enabled.
    pub fn is_enabled(&self) -> bool {
        // SAFETY: `raw` is valid.
        unsafe { ImpressNodeIsEnabled(self.raw) }
    }

    /// Checks if the node is active (i.e. enabled and all ancestors are enabled).
    pub fn is_active(&self) -> bool {
        // SAFETY: `raw` is valid.
        unsafe { ImpressNodeIsActive(self.raw) }
    }

    /// Sets the node registration name identifier.
    pub fn set_name(&self, name: &str) -> Option<()> {
        let name_c = CString::new(name).ok()?;
        // SAFETY: `raw` is valid, name_c is null-terminated.
        unsafe {
            ImpressNodeSetName(self.raw, name_c.as_ptr());
        }
        Some(())
    }

    /// Gets the node registration name identifier.
    pub fn get_name(&self) -> Option<&str> {
        // SAFETY: `raw` is valid. The returned string pointer has its lifetime tied to `&self`.
        unsafe {
            let ptr = ImpressNodeGetName(self.raw);
            if ptr.is_null() {
                None
            } else {
                CStr::from_ptr(ptr).to_str().ok()
            }
        }
    }
}
