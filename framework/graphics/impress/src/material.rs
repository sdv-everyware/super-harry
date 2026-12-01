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
use std::ptr::NonNull;

pub use impress_rs_bindgen::ImpressGltfMaterialBlendMode as BlendMode;
pub use impress_rs_bindgen::ImpressGltfMaterialDepthClearMaterial as DepthClearMaterial;
pub use impress_rs_bindgen::ImpressGltfMaterialDoubleSidedMode as DoubleSidedMode;
pub use impress_rs_bindgen::ImpressGltfMaterialLightingModel as LightingModel;
/// Material specification for loading dynamic glTF materials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    /// The lighting model (e.g. LIT, UNLIT).
    pub lighting_model: LightingModel,
    /// The blending mode (e.g. OPAQUE, TRANSPARENT).
    pub blend_mode: BlendMode,
    /// Double sided rendering configuration.
    pub double_sided_mode: DoubleSidedMode,
    /// Depth buffer clearing options.
    pub depth_clear_material: DepthClearMaterial,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            lighting_model: LightingModel::IMPRESS_GLTF_MATERIAL_LIGHTING_MODEL_LIT,
            blend_mode: BlendMode::IMPRESS_GLTF_MATERIAL_BLEND_MODE_OPAQUE,
            double_sided_mode:
                DoubleSidedMode::IMPRESS_GLTF_MATERIAL_DOUBLE_SIDED_MODE_SINGLE_SIDED,
            depth_clear_material:
                DepthClearMaterial::IMPRESS_GLTF_MATERIAL_DEPTH_CLEAR_MATERIAL_DISABLED,
        }
    }
}

impl Spec {
    pub(crate) fn to_ffi(self) -> impress_rs_bindgen::ImpressGltfMaterialSpec {
        impress_rs_bindgen::ImpressGltfMaterialSpec {
            lighting_model: self.lighting_model,
            blend_mode: self.blend_mode,
            double_sided_mode: self.double_sided_mode,
            depth_clear_material: self.depth_clear_material,
        }
    }
}

/// Safe wrapper for `ImpressMaterialRef`, representing a GltfMaterial.
///
/// GltfMaterial represents a generic ubershader conforming to the glTF 2.0 Specification.
/// Primitives render using materials via `MeshRenderer::set_material`.
///
/// Ref-counted wrapper. Releasing is managed automatically via `Drop` and cloning increments
/// the reference count.
///
/// ### Dynamically Settable Parameters
/// Depending on the material specification, parameters can be set using the
/// `set_parameter_*` family of functions. Common supported parameters include:
/// - `"baseColorFactor"` (float4, default `[1, 1, 1, 1]`)
/// - `"metallicFactor"` (float, default `1.0`)
/// - `"roughnessFactor"` (float, default `1.0`)
/// - `"normalScale"` (float, default `1.0`)
/// - `"aoStrength"` (float, default `1.0`)
/// - `"emissiveFactor"` (float3, default `[0, 0, 0]`)
/// - `"clearcoat_roughness_normal_factors"` (float3)
/// - `"sheenColorFactor"` (float3, default `[0, 0, 0]`)
/// - `"sheenRoughnessFactor"` (float, default `0.0`)
/// - `"transmissionFactor"` (float, default `0.0`)
/// - `"thicknessFactor"` (float, default `0.0`)
/// - `"attenuationDistance"` (float, default max float)
/// - `"attenuationColor"` (float3, default `[1, 1, 1]`)
/// - `"indexOfRefraction"` (float, default `1.5`)
pub struct Material {
    pub(crate) raw: NonNull<_ImpressMaterialRef>,
    _thread_marker: PhantomData<*const std::ffi::c_void>,
}

impl Material {
    /// Create a Material from an existing raw pointer.
    pub(crate) fn from_raw(raw: NonNull<_ImpressMaterialRef>) -> Self {
        Self { raw, _thread_marker: PhantomData }
    }

    /// Returns the name of the material.
    ///
    /// The returned string is owned by the material and is valid until the material
    /// is destroyed.
    pub fn get_name(&self) -> Option<&str> {
        // SAFETY: self.raw is valid. Returned string pointer lifetime is tied to self.
        unsafe {
            let ptr = ImpressMaterialGetName(self.raw.as_ptr());
            if ptr.is_null() {
                None
            } else {
                CStr::from_ptr(ptr).to_str().ok()
            }
        }
    }

    /// Returns true if the material has the parameter with the given name.
    pub fn has_parameter(&self, name: &str) -> bool {
        let name_c = CString::new(name).ok();
        name_c.is_some_and(|name_c| unsafe {
            // SAFETY: self.raw is valid, name_c is null-terminated.
            ImpressMaterialHasParameter(self.raw.as_ptr(), name_c.as_ptr())
        })
    }

    /// Sets a float parameter on the material if it exists.
    pub fn set_parameter_float(&self, name: &str, value: f32) -> Option<()> {
        let name_c = CString::new(name).ok()?;
        unsafe {
            // SAFETY: self.raw is valid, name_c is null-terminated.
            ImpressMaterialTrySetParameterFloat(self.raw.as_ptr(), name_c.as_ptr(), value);
        }
        Some(())
    }

    /// Sets a float2 parameter on the material if it exists.
    pub fn set_parameter_float2(&self, name: &str, value: ImpressFloat2) -> Option<()> {
        let name_c = CString::new(name).ok()?;
        unsafe {
            // SAFETY: self.raw is valid, name_c is null-terminated.
            ImpressMaterialTrySetParameterFloat2(self.raw.as_ptr(), name_c.as_ptr(), value);
        }
        Some(())
    }

    /// Sets a float3 parameter on the material if it exists.
    pub fn set_parameter_float3(&self, name: &str, value: ImpressFloat3) -> Option<()> {
        let name_c = CString::new(name).ok()?;
        unsafe {
            // SAFETY: self.raw is valid, name_c is null-terminated.
            ImpressMaterialTrySetParameterFloat3(self.raw.as_ptr(), name_c.as_ptr(), value);
        }
        Some(())
    }

    /// Sets a float4 parameter on the material if it exists.
    pub fn set_parameter_float4(&self, name: &str, value: ImpressFloat4) -> Option<()> {
        let name_c = CString::new(name).ok()?;
        unsafe {
            // SAFETY: self.raw is valid, name_c is null-terminated.
            ImpressMaterialTrySetParameterFloat4(self.raw.as_ptr(), name_c.as_ptr(), value);
        }
        Some(())
    }

    /// Sets a bool parameter on the material if it exists.
    pub fn set_parameter_bool(&self, name: &str, value: bool) -> Option<()> {
        let name_c = CString::new(name).ok()?;
        unsafe {
            // SAFETY: self.raw is valid, name_c is null-terminated.
            ImpressMaterialTrySetParameterBool(self.raw.as_ptr(), name_c.as_ptr(), value);
        }
        Some(())
    }

    /// Sets an int parameter on the material if it exists.
    pub fn set_parameter_int(&self, name: &str, value: i32) -> Option<()> {
        let name_c = CString::new(name).ok()?;
        unsafe {
            // SAFETY: self.raw is valid, name_c is null-terminated.
            ImpressMaterialTrySetParameterInt(self.raw.as_ptr(), name_c.as_ptr(), value);
        }
        Some(())
    }
}

impl Clone for Material {
    fn clone(&self) -> Self {
        // SAFETY: self.raw is valid. Increment C++ ref count.
        unsafe {
            ImpressMaterialRetain(self.raw.as_ptr());
        }
        Self { raw: self.raw, _thread_marker: PhantomData }
    }
}

impl Drop for Material {
    fn drop(&mut self) {
        // SAFETY: self.raw is valid. Decrement C++ ref count.
        unsafe {
            ImpressMaterialRelease(self.raw.as_ptr());
        }
    }
}
