// Copyright (C) 2024 The Android Open Source Project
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

use adas_renderer::model::Uniform;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Represents the JSON-serializable metadata for 3D assets loaded externally.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AssetMetadata {
    /// A map of model names to their computed metadata.
    pub models: HashMap<String, ModelMetadata>,
}

/// Computations and references specific to an instantiated 3D model.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModelMetadata {
    /// Internal index of the model.
    pub index: usize,
    /// Width of the model's bounding box.
    pub width: f32,
    /// Height of the model's bounding box.
    pub height: f32,
    /// Length of the model's bounding box.
    pub length: f32,
    /// Overall opacity adjustment for the model.
    pub opacity: f32,
    /// Optional overrides for standard material parameters.
    pub material_customizations: Option<Vec<SerializableMaterialCustomization>>,
    /// Lookup table for mapping named nodes to their internal index.
    pub node_indices: HashMap<String, usize>,
}

/// JSON-serializable struct defining custom runtime material fields.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SerializableMaterialCustomization {
    /// The unique name of the custom material.
    pub name: String,
    /// Values and names of custom GLSL uniforms.
    pub uniforms: Vec<Uniform>,
}

impl AssetMetadata {
    /// Fetches the metadata for a specific model by its hierarchical name.
    #[inline(never)]
    pub fn get_model(&self, name: &str) -> Option<&ModelMetadata> {
        self.models.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asset_metadata_get_model() {
        let mut models = HashMap::new();
        models.insert(
            "EGO".to_string(),
            ModelMetadata {
                index: 0,
                width: 2.0,
                height: 1.5,
                length: 4.0,
                opacity: 1.0,
                material_customizations: None,
                node_indices: HashMap::new(),
            },
        );

        let metadata = AssetMetadata { models };

        assert!(metadata.get_model("EGO").is_some());
        assert_eq!(metadata.get_model("EGO").unwrap().index, 0);
        assert!(metadata.get_model("NonExistent").is_none());
    }
}
