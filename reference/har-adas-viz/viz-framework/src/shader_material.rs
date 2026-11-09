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

use adas_renderer::{model, MaterialCustomization};

/// Trait implemented by the `#[derive(ShaderMaterial)]` macro to simplify
/// material creation and shader construction.
pub trait ShaderMaterialTrait: Into<smallvec::SmallVec<[model::Uniform; 8]>> {
    /// Builds the `model::Shader` instance for this material.
    fn build_shader() -> model::Shader;

    /// Converts this material into a vector of `MaterialCustomization`s
    /// ready to be applied to a `StrokeStyle` or `FillStyle`.
    fn into_material(self) -> smallvec::SmallVec<[MaterialCustomization<'static>; 8]>;
}
