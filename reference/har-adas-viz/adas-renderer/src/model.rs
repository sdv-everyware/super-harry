// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use serde::{Deserialize, Serialize};

// A Shader contains a list of Attributes and Uniforms, which tells the renderer how to configure
// OpenGL to render. Some Uniforms are either parameters of shaders (and therefore baked into models
// and identical for all of the rendered geometry) and others are computed by the renderer (e.g.:
// projection/model/view/normal matrices, global lighting, time, viewport resolution).
//
// This design is inspired by the KHR_techniques_webgl glTF 2.0 extension (but lacks many features).

/// Reference to a texture within the model's texture list.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct TextureRef {
    /// The index of the texture in the associated texture list.
    pub id: usize,
}

/// Represents a configurable shader uniform value.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub enum Uniform {
    // Projection / Vertex
    /// u_ModelMatrix, 4x4 matrix model to world coordinates
    ModelMatrix,
    /// u_ViewProjectionMatrix, 4x4 matrix of view * projection, so model to viewport coordinates
    ViewProjectionMatrix,
    /// u_NormalMatrix, 4x4 matrix of model to normal coordinates
    NormalMatrix,
    /// u_Camera, vec3 of camera position in world coordinates
    Camera,

    // Directional Lighting
    /// u_LightDirection, vec3 (normalized) of light direction. Only one light (which is
    /// directional) is supported currently.
    LightDirection,
    /// u_LightColorIntensity, vec3 of light's color multiplied by its intensity.
    LightColorIntensity,

    // Image-based Lighting
    /// u_MipCount, int, count of the number of mip levels in GGXEnvSampler and CharlieSampler (so
    /// they can be sampled with textureLod).
    MipCount,
    /// u_GGXLUT, sampler2D containing the Smith GGX BRDF lookup table (the convoluted BRDF part
    /// of the split sum integral).
    GGXLookupTable,
    /// u_GGXEnvSampler, samplerCube containing a mip-mapped cube texture of the environment with
    /// mip-levels summing the light contribution from the lower mip.
    GGXEnvSampler,
    /// u_LambertianEnvSampler, samplerCube containing cube map for diffuse lighting.
    LambertianEnvSampler,
    /// u_CharlieLUT, sampler2D containing the "Charlie" sheen BRDF lookup.
    CharlieLookupTable,
    /// u_CharlieEnvSampler, samplerCube containing a mip-mapped cube texture of the environmnent
    /// for sheen sampling.
    CharlieEnvSampler,

    // Metallic-Roughness
    /// u_MetallicFactor, float, 0 - 1
    MetallicFactor(f32),
    /// u_RoughnessFactor, float, 0 - 1
    RoughnessFactor(f32),
    /// u_BaseColorFactor, vec4 (rgba).
    BaseColorFactor([f32; 4]),
    /// u_EmissiveFactor, vec3 (rgb).
    EmissiveFactor([f32; 3]),

    // Specular-Glossiness (coming soon)
    // Sheen (coming soon)

    // Anisotropy (coming soon)
    // Subsurface (coming soon)
    // Thin Film (coming soon)
    // IOR (coming soon)
    // Thickness / Absorbtion (coming soon)
    // Transmission (coming soon)

    // Alpha Mode
    /// u_AlphaCutoff, float, 0 - 1
    AlphaCutoff(f32),

    // Material Textures
    /// u_NormalSampler, sampler2D containing normal map.
    NormalSampler(TextureRef),
    /// u_NormalUVSet, int 0 for uv attribute 0, 1 for uv attribute 1.
    NormalUVSet(u32),
    /// u_NormalScale, 0 - 1
    NormalScale(f32),
    /// u_BaseColorSampler, sampler2D containing albedo map.
    BaseColorSampler(TextureRef),
    /// u_BaseColorUVSet, int 0 for uv attribute 0, 1 for uv attribute 1.
    BaseColorUVSet(u32),
    /// u_MetallicRoughnessSampler
    MetallicRoughnessSampler(TextureRef),
    /// u_MetallicRoughnessSet, int 0 for uv attribute 0, 1 for uv attribute 1.
    MetallicRoughnessSet(u32),
    /// u_EmissiveSampler, sampler2D containing emissive map.
    EmissiveSampler(TextureRef),
    /// u_EmissiveSet, int 0 for uv attribute 0, 1 for uv attribute 1.
    EmissiveSet(u32),
    /// u_OcclusionSampler, sampler2D containing baked ambient occlusion map.
    OcclusionSampler(TextureRef),
    /// u_OcclusionSet, int 0 for uv attribute 0, 1 for uv attribute 1.
    OcclusionSet(u32),
    /// u_OcclusionStrength, float 0 - 1
    OcclusionStrength(f32),

    // MetallicRoughnessSpecularFactor ??
    // MetallicRoughnessSpecularSampler ??

    // Clearcoat texture/roughness/normal maps (coming soon)

    // Custom uniforms
    /// "float" type uniform, (name, default value)
    UniformFloat(std::borrow::Cow<'static, str>, f32),
    /// "int" (or sampler) type uniform, (name default value)
    UniformInt(std::borrow::Cow<'static, str>, i32),
    /// "vec2" type uniform, (name, default value)
    UniformVec2(std::borrow::Cow<'static, str>, [f32; 2]),
    /// "vec3" type uniform, (name, default value)
    UniformVec3(std::borrow::Cow<'static, str>, [f32; 3]),
    /// "vec4" type uniform, (name, default value)
    UniformVec4(std::borrow::Cow<'static, str>, [f32; 4]),
}

/// Represents a compiled shader with vertex and fragment sources.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Shader {
    /// The vertex shader source code.
    pub vertex_source: std::borrow::Cow<'static, str>,
    /// The fragment shader source code.
    pub fragment_source: std::borrow::Cow<'static, str>,
    /// hash of vertex_source + fragment_source, can be used as a key to cached compiled programs.
    pub hash: u64,
    /// List of uniforms required by this shader.
    pub uniforms: std::borrow::Cow<'static, [Uniform]>,
    /// Whether alpha blending is enabled.
    pub blend: bool,
    /// can backfaces be culled (false) or not (true).
    pub double_sided: bool,
}

/// This is a generic unoptimized vertex type that has all of the attributes used by the PBR
/// pipeline.
#[repr(C)]
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct Vertex {
    /// The 3D position of the vertex.
    pub position: [f32; 3],
    /// The 3D normal vector of the vertex.
    pub normal: [f32; 3],
    /// The 4D tangent vector of the vertex.
    pub tangent: [f32; 4],
    /// The primary texture coordinate.
    pub tex_coord_0: [f32; 2],
    /// The secondary texture coordinate.
    pub tex_coord_1: [f32; 2],
    /// The primary color associated with the vertex.
    pub color_0: [f32; 4],
}

/// A command to issue a draw call for a primitive.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub enum DrawCommand {
    /// Issue a draw call with indexed geometry.
    DrawElements {
        /// Number of elements.
        count: u32,
        /// Offset into the index buffer.
        index_offset: u32,
    },
    /// Issue a draw call with unindexed geometry.
    DrawArrays {
        /// Number of vertices.
        count: u32,
        /// First vertex.
        first: u32,
    },
}

/// Associates geometrical data with a material and draw command.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Primitive {
    /// Optional material associated with this primitive.
    pub material_name: Option<String>,
    /// The drawing command for this primitive.
    pub draw_command: DrawCommand,
    /// GLenum GL_POINTS, GL_TRIANGLES, GL_LINES.
    pub mode: u32,
    /// The configured shader program used to render.
    pub shader: Shader,
}

/// A node within the hierarchical scene graph.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Node {
    /// Optional name of the node.
    pub name: Option<String>,
    /// Quaternion rotation of the node relative to its parent.
    pub rotation: [f32; 4],
    /// xyz translation of the node relative to its parent.
    pub translation: [f32; 3],
    /// xyz scaling of the node relative to its parent.
    pub scale: [f32; 3],
    /// The bounding box spanning all children and primitives.
    pub bounding_box: BoundingBox,
    /// The children nodes of this node.
    pub children: Vec<Node>,
    /// The geometry primitives directly rendered by this node.
    pub primitives: Vec<Primitive>,
}

/// Supported texture formats.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum TextureFormat {
    /// Single channel format.
    R,
    /// Dual channel format.
    Rg,
    /// 3-channel (RGB) format.
    Rgb,
    /// 4-channel (RGBA) format.
    Rgba,
    /// KTX2 texture format.
    Ktx2,
}

/// Configuration for sampling a texture.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Sampler {
    /// gl TEXTURE_WRAP_S
    pub wrap_s: u32,
    /// gl TEXTURE_WRAP_T
    pub wrap_t: u32,
    /// gl TEXTURE_MAG_FILTER
    pub mag_filter: u32,
    /// gl TEXTURE_MIN_FILTER
    pub min_filter: u32,
}

/// Representation of a loaded texture and its properties.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Texture {
    /// this is the index from glTF, but our indices aren't guaranteed to align.
    pub id: usize,
    /// Width of the texture image.
    pub width: u32,
    /// Height of the texture image.
    pub height: u32,
    /// The pixel data format of the texture image.
    pub format: TextureFormat,
    /// Raw unparsed texture data.
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
    /// Sampler configuration.
    pub sampler: Sampler,
    /// Controls whether mipmaps should be generated for this texture.
    pub gen_mipmaps: bool,
}

/// A 3D bounding volume spanning `min` to `max`.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct BoundingBox {
    /// The minimum corner xyz.
    pub min: [f32; 3],
    /// The maximum corner xyz.
    pub max: [f32; 3],
}

impl BoundingBox {
    /// Fetch the width of the bounding box.
    pub fn width(&self) -> f32 {
        self.max[0] - self.min[0]
    }
    /// Fetch the height of the bounding box.
    pub fn height(&self) -> f32 {
        self.max[1] - self.min[1]
    }
    /// Fetch the length of the bounding box.
    pub fn length(&self) -> f32 {
        self.max[2] - self.min[2]
    }
}

/// The entire scene graph, consisting of hierarchical nodes and shared textures.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Model {
    /// Human readable name of the model.
    pub name: String,
    /// The roots of the scene hierarchy.
    pub roots: Vec<Node>,
    /// Set of textures available for primitives.
    pub textures: Vec<Texture>,
    /// Global bounding box of the whole model.
    pub bounding_box: BoundingBox,
    /// hash payload to compare integrity of this model's data.
    pub sha256: String,
}

/// Interleaved meshes and nodes making up a collection of loaded models.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct ModelCollection {
    /// Set of individual `Model` references.
    pub models: Vec<Model>,
    /// Consolidated buffer of all vertices used by objects in the models.
    pub vertices: Vec<Vertex>,
    /// Consolidated buffer of all draw indices.
    pub indices: Vec<u32>,
}

impl Default for ModelCollection {
    #[inline(never)]
    fn default() -> ModelCollection {
        ModelCollection { models: vec![], vertices: vec![], indices: vec![] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_model_collection_default() {
        let coll = ModelCollection::default();
        assert!(coll.models.is_empty());
        assert!(coll.vertices.is_empty());
        assert!(coll.indices.is_empty());
    }

    #[test]
    fn test_bounding_box_dimensions() {
        let bbox = BoundingBox { min: [-1.0, -2.5, 0.0], max: [1.0, 2.5, 5.0] };

        // Width is along X axis: 1.0 - (-1.0) = 2.0
        assert_eq!(bbox.width(), 2.0);

        // Height is along Y axis: 2.5 - (-2.5) = 5.0
        assert_eq!(bbox.height(), 5.0);

        // Length is along Z axis: 5.0 - 0.0 = 5.0
        assert_eq!(bbox.length(), 5.0);
    }

    #[test]
    fn test_bounding_box_zero_volume() {
        let bbox = BoundingBox { min: [0.0, 0.0, 0.0], max: [0.0, 0.0, 0.0] };

        assert_eq!(bbox.width(), 0.0);
        assert_eq!(bbox.height(), 0.0);
        assert_eq!(bbox.length(), 0.0);
    }

    #[test]
    fn test_bounding_box_negative_space() {
        let bbox = BoundingBox { min: [-10.0, -10.0, -10.0], max: [-5.0, -2.0, -1.0] };

        assert_eq!(bbox.width(), 5.0);
        assert_eq!(bbox.height(), 8.0);
        assert_eq!(bbox.length(), 9.0);
    }
}
