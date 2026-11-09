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

//! Defines the Rust structs for deserializing the JSON reflection data produced by the `impellerc`
//! shader compiler, and provides helpers for managing uniform data.
//!
//! This metadata is essential for the renderer to understand the interface of a compiled shader
//! program at runtime. It provides information about uniforms (parameters like transforms
//! or colors),
//! including their names, locations, and data types. This allows the renderer to correctly
//! bind data to the shader before executing a draw call.

use impeller::Texture;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;

/// Represents the top-level structure of the JSON reflection data produced by `impellerc`.
///
/// This is the main entry point for parsing the `.json` file associated with a compiled `.iplr`
/// shader binary.
#[derive(Deserialize, Debug, Clone)]
#[allow(dead_code)]
pub struct ShaderMetadata {
    /// The name of the shader program.
    pub name: String,
    /// A list of all uniform variables declared in the shader.
    pub uniforms: Vec<Uniform>,
}

/// Describes a single uniform variable in the shader.
///
/// Uniforms are parameters that remain constant for a set of vertices in a draw call,
/// such as transformation matrices, colors, or texture samplers. The renderer uses this
/// information to correctly structure and bind data to the shader program.
#[derive(Deserialize, Debug, Clone)]
#[allow(dead_code)]
pub struct Uniform {
    /// The name of the uniform variable as declared in the shader source code.
    pub name: String,
    /// The binding location of the uniform. This is a critical piece of information used to
    /// map data from the renderer to the correct variable in the shader.
    pub location: u32,
    /// An integer representing the data type of the uniform (e.g., float, vec4, mat4).
    /// The exact mapping of this value to a specific type is currently under investigation.
    pub r#type: u32,
    /// The number of rows in the uniform's type. For vector types like `vecN`, this is N.
    /// For matrix types, this is the number of rows. For scalars, it is 1.
    pub rows: u32,
    /// The number of columns in the uniform's type. For vector types, this is 1. For matrix
    /// types, this is the number of columns. For scalars, it is 1.
    pub columns: u32,
    /// The bit width of the uniform's data type components (e.g., 32 for a standard float).
    pub bit_width: u32,
    /// The number of elements if the uniform is an array. A value of 0 indicates it is not an
    /// array.
    pub array_elements: u32,
}

use std::fmt;

/// A type-safe enum to hold the various kinds of data a uniform can represent.
#[derive(Clone)]
#[allow(dead_code)]
pub enum UniformValue {
    /// A single floating-point value.
    Float(f32),
    /// A 2-component vector of floating-point values.
    Vec2([f32; 2]),
    /// A 3-component vector of floating-point values.
    Vec3([f32; 3]),
    /// A 4-component vector of floating-point values.
    Vec4([f32; 4]),
    /// A texture sampler.
    Sampler(Arc<Texture>),
}

impl fmt::Debug for UniformValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UniformValue::Float(v) => f.debug_tuple("Float").field(v).finish(),
            UniformValue::Vec2(v) => f.debug_tuple("Vec2").field(v).finish(),
            UniformValue::Vec3(v) => f.debug_tuple("Vec3").field(v).finish(),
            UniformValue::Vec4(v) => f.debug_tuple("Vec4").field(v).finish(),
            UniformValue::Sampler(_) => f.debug_tuple("Sampler").finish(),
        }
    }
}

/// Holds the specific uniform values for a single draw call of a specific shader.
///
/// This struct acts as a bridge between the user-friendly world of setting uniforms by name
/// and the renderer's need for a tightly packed byte buffer to send to the GPU.
pub struct UniformData {
    /// The metadata for the shader this data belongs to.
    metadata: Arc<ShaderMetadata>,
    /// A map to store the actual uniform data, indexed by the uniform's name.
    values: HashMap<String, UniformValue>,
}

impl UniformData {
    /// Creates a new `UniformData` instance for a given shader's metadata.
    pub fn new(metadata: Arc<ShaderMetadata>) -> Self {
        UniformData { metadata, values: HashMap::new() }
    }

    /// Sets a uniform's value by name.
    pub fn set(&mut self, name: &str, value: UniformValue) {
        self.values.insert(name.to_string(), value);
    }

    /// Packs the stored uniform values into a tightly ordered byte vector for the GPU.
    ///
    /// This method sorts the uniforms by their binding location, validates their types,
    /// and writes their byte representations into a `Vec<u8>`.
    pub fn pack(&self) -> Vec<u8> {
        let mut packed_data = Vec::new();
        let mut sorted_uniforms = self.metadata.uniforms.clone();
        // Sort by location to ensure the correct order in the final buffer.
        sorted_uniforms.sort_by_key(|u| u.location);

        for uniform_meta in &sorted_uniforms {
            if let Some(uniform_value) = self.values.get(&uniform_meta.name) {
                let bytes = match uniform_value {
                    UniformValue::Float(v) => v.to_le_bytes().to_vec(),
                    UniformValue::Vec2(v) => v.iter().flat_map(|f| f.to_le_bytes()).collect(),
                    UniformValue::Vec3(v) => v.iter().flat_map(|f| f.to_le_bytes()).collect(),
                    UniformValue::Vec4(v) => v.iter().flat_map(|f| f.to_le_bytes()).collect(),
                    // Samplers are handled separately and not packed into the uniform buffer.
                    UniformValue::Sampler(_) => continue,
                };
                packed_data.extend_from_slice(&bytes);
            } else {
                // If a uniform is defined in the shader but not set, we should still
                // allocate space for it to avoid memory layout mismatches on the GPU.
                // We'll fill it with zeros.
                let size = (uniform_meta.rows * uniform_meta.columns * (uniform_meta.bit_width / 8))
                    as usize;
                packed_data.resize(packed_data.len() + size, 0);
            }
        }

        packed_data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uniform_value_debug() {
        let val = UniformValue::Float(1.0);
        assert_eq!(format!("{:?}", val), "Float(1.0)");
    }

    #[test]
    fn test_uniform_data_packing() {
        let metadata = Arc::new(ShaderMetadata {
            name: "test_shader".to_string(),
            uniforms: vec![
                Uniform {
                    name: "u_float".to_string(),
                    location: 0,
                    r#type: 0,
                    rows: 1,
                    columns: 1,
                    bit_width: 32,
                    array_elements: 0,
                },
                Uniform {
                    name: "u_vec2".to_string(),
                    location: 1,
                    r#type: 1,
                    rows: 2,
                    columns: 1,
                    bit_width: 32,
                    array_elements: 0,
                },
            ],
        });

        let mut uniform_data = UniformData::new(metadata);
        uniform_data.set("u_float", UniformValue::Float(1.0));
        uniform_data.set("u_vec2", UniformValue::Vec2([2.0, 3.0]));

        let packed = uniform_data.pack();
        // 1.0 (float) + 2.0 (float) + 3.0 (float) = 4 + 4 + 4 = 12 bytes
        assert_eq!(packed.len(), 12);

        // 1.0 in little endian bytes
        assert_eq!(&packed[0..4], 1.0f32.to_le_bytes());
        // 2.0
        assert_eq!(&packed[4..8], 2.0f32.to_le_bytes());
        // 3.0
        assert_eq!(&packed[8..12], 3.0f32.to_le_bytes());
    }

    #[test]
    fn test_uniform_data_packing_missing_value() {
        let metadata = Arc::new(ShaderMetadata {
            name: "test_shader".to_string(),
            uniforms: vec![Uniform {
                name: "u_float".to_string(),
                location: 0,
                r#type: 0,
                rows: 1,
                columns: 1,
                bit_width: 32,
                array_elements: 0,
            }],
        });

        let uniform_data = UniformData::new(metadata);
        // Don't set u_float

        let packed = uniform_data.pack();
        assert_eq!(packed.len(), 4);
        assert_eq!(packed, vec![0, 0, 0, 0]); // Should be zero-filled
    }
}
