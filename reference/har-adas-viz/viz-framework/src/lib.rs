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

#![doc = include_str!("../README.md")]

/// Animation utilities and spring physics.
pub mod animation;
/// Management of 3D asset metadata.
pub mod asset_metadata;
/// 2D billboards rendered in 3D space.
pub mod billboard;
/// Color representations and conversions.
pub mod color;
/// Top-level frame rendering API.
pub mod frame;
/// Mathematical utilities and filters.
pub mod math;
/// Abstractions for referencing models.
pub mod model_reference;
/// 2D path construction for filling and stroking.
pub mod path2d;
/// Derive macro support and traits for custom shaders.
pub mod shader_material;
/// Runtime-configurable parameter tweaking.
pub mod tweaks;
/// Common rendering and math utilities.
pub mod utils;

pub use animation::{AnimationValue, Spring};
pub use asset_metadata::{AssetMetadata, ModelMetadata, SerializableMaterialCustomization};
pub use billboard::{Alignment, Billboard, BillboardStyle};
pub use color::Color;
pub use frame::{FillStyle, Frame, FrameContext, StrokeStyle};
pub use math::{
    eval_cubic_poly, exponential_decay, lane_change_cubic_poly, sample_cubic_poly,
    sample_cubic_poly_angle, KalmanFilter1D, Lerp,
};
pub use model_reference::ModelReference;
pub use path2d::Path2D;
pub use shader_material::ShaderMaterialTrait;
