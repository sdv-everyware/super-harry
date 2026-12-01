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

pub use impress_rs_bindgen::ImpressComponentType as ComponentType;

use crate::{Material, Mesh, Node};

/// Safe, polymorphic trait representing any Impress component.
///
/// In the Impress entity-component system, a Component encapsulates specific behavioral
/// or visual data (like a Camera, Light, or MeshRenderer) that can be attached to a Node.
pub trait Component {
    /// Returns the C API ImpressComponentHandle.
    /// Internal use only.
    fn raw(&self) -> ImpressComponentHandle;

    /// Toggles component rendering and tick cycles.
    fn set_enabled(&self, enabled: bool) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressComponentSetEnabled(self.raw(), enabled);
        }
    }

    /// Checks if the component is enabled.
    fn is_enabled(&self) -> bool {
        // SAFETY: `raw` is valid.
        unsafe { ImpressComponentIsEnabled(self.raw()) }
    }
}

macro_rules! define_component {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Copy, Clone, Debug)]
        pub struct $name<'a> {
            pub(crate) raw: ImpressComponentHandle,
            pub(crate) _marker: PhantomData<&'a Node>,
        }

        impl<'a> Component for $name<'a> {
            fn raw(&self) -> ImpressComponentHandle {
                self.raw
            }
        }
    };
}

define_component!(GltfRenderer, "Safe wrapper for a glTF model renderer component.");
define_component!(GltfScene, "Safe wrapper for a glTF scene component.");
define_component!(GltfAnimator, "Safe wrapper for a glTF skeletal animator component.");
define_component!(Camera, "Safe wrapper for a virtual camera component.");
define_component!(Light, "Safe wrapper for a light source component.");
define_component!(MeshRenderer, "Safe wrapper for a dynamic mesh renderer component.");

impl<'a> GltfRenderer<'a> {
    /// Returns all materials used by the glTF model.
    pub fn get_materials(&self) -> Vec<Material> {
        // SAFETY: `self.raw` is a valid FFI component handle.
        let count = unsafe { ImpressComponentGltfRendererGetMaterialCount(self.raw) };
        if count == 0 {
            return Vec::new();
        }

        let mut raw_mats = vec![std::ptr::null_mut(); count as usize];
        unsafe {
            // SAFETY: `self.raw` is a valid handle, and `raw_mats` is allocated to hold `count` items.
            ImpressComponentGltfRendererGetMaterials(self.raw, raw_mats.as_mut_ptr(), count);
        }

        raw_mats.into_iter().filter_map(NonNull::new).map(Material::from_raw).collect()
    }

    /// Returns a map of all named materials used by the glTF model, keyed by their name.
    pub fn get_materials_by_name(&self) -> std::collections::HashMap<String, Material> {
        self.get_materials()
            .into_iter()
            .filter_map(|mat| {
                let name = mat.get_name()?.to_string();
                Some((name, mat))
            })
            .collect()
    }
}

impl<'a> GltfScene<'a> {
    /// Retrieves a handle to a sub-node inside a glTF model hierarchy by its name.
    pub fn get_or_create_node(&self, bone_name: &str) -> Option<Node> {
        let name_c = CString::new(bone_name).ok()?;
        // SAFETY: `raw` is valid, and name_c is null-terminated.
        let node_raw =
            unsafe { ImpressComponentGltfSceneGetOrCreateNode(self.raw, name_c.as_ptr()) };
        // SAFETY: node_raw is a valid handle returned by the FFI call.
        if unsafe { ImpressNodeIsValid(node_raw) } {
            Some(Node { raw: node_raw })
        } else {
            None
        }
    }
}

impl<'a> GltfAnimator<'a> {
    /// Starts playing the animation with the given name on the glTF.
    pub fn play(
        &self,
        animation_name: &str,
        loop_animation: bool,
        speed_multiplier: f32,
    ) -> Option<()> {
        let name_c = CString::new(animation_name).ok()?;
        // SAFETY: `raw` is valid, and name_c is null-terminated.
        unsafe {
            ImpressComponentGltfAnimatorPlay(
                self.raw,
                name_c.as_ptr(),
                loop_animation,
                speed_multiplier,
            );
        }
        Some(())
    }

    /// Stops playing animations.
    pub fn stop(&self) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressComponentGltfAnimatorStop(self.raw);
        }
    }
}

impl<'a> Camera<'a> {
    /// Sets the perspective projection parameters of the camera.
    pub fn set_projection(
        &self,
        fov_degrees: f32,
        aspect_ratio: f32,
        near_clip: f32,
        far_clip: f32,
    ) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressComponentCameraSetProjection(
                self.raw,
                fov_degrees,
                aspect_ratio,
                near_clip,
                far_clip,
            );
        }
    }
}

impl<'a> Light<'a> {
    /// Sets light components color properties.
    pub fn set_color(&self, color: ImpressFloat3) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressComponentLightSetColor(self.raw, color);
        }
    }

    /// Sets light intensity in lux unit metrics.
    pub fn set_intensity(&self, intensity: f32) {
        // SAFETY: `raw` is valid.
        unsafe {
            ImpressComponentLightSetIntensity(self.raw, intensity);
        }
    }
}

impl<'a> MeshRenderer<'a> {
    /// Sets the mesh for the given mesh renderer primitive.
    ///
    /// Noop if the mesh or mesh renderer is invalid.
    pub fn set_mesh(&self, mesh: &Mesh, primitive_index: u32) {
        // SAFETY: raw handles are valid.
        unsafe {
            ImpressComponentMeshRendererSetMesh(self.raw, mesh.raw.as_ptr(), primitive_index);
        }
    }

    /// Sets the material for the given mesh renderer primitive.
    ///
    /// Noop if the material or mesh renderer is invalid.
    pub fn set_material(&self, material: &Material, primitive_index: u32) {
        // SAFETY: raw handles are valid.
        unsafe {
            ImpressComponentMeshRendererSetMaterial(
                self.raw,
                material.raw.as_ptr(),
                primitive_index,
            );
        }
    }
}
