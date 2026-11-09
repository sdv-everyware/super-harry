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

use crate::model::Uniform;

/// Most materials have a name (specified in glTF for models that are imported from glTF), but the
/// default material for a RenderGeometry item, and the glTF default material do not have names.
#[derive(Clone, Debug, Copy, PartialEq)]
pub enum MaterialName<'a> {
    /// Match any material, either unnamed or with a specific name.
    Any,
    /// Match a material with a specific name.
    Specific(&'a str),
}

/// MaterialCustomization is used to specify override uniform values to be used by the glTF 2.0
/// Physically-based Rendering shader that is customized and used to render models imported from
/// glTF.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialCustomization<'a> {
    /// The name of the material to customize, or `MaterialName::Any` to match every material in
    /// the model.
    pub name: MaterialName<'a>,
    /// The uniform values to override when rendering this material. These uniforms control every
    /// aspect of the model appearance, including color, metallic-roughness, emission...
    pub uniforms: smallvec::SmallVec<[Uniform; 8]>,
}
