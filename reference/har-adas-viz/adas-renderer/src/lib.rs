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

//! A 3D hardware-accelerated rendering engine used for painting ADAS visualizations.
//! This crate provides the core WebGL2/OpenGL ES 3.0 renderer implementation.

// Everything uses model.
/// The data model types representing the scene, geometries, textures, materials, and shaders.
pub mod model;

// Implementation details of the renderer.
mod gl_shader;
mod gl_shadow;
/// Utilities for OpenGL state and resource management.
pub mod gl_util;
/// Utilities for processing KTX2 texture formats.
pub mod ktx2;
mod render_node;
mod texture;

// These modules represent the public interface to the Renderer.
mod camera;
mod material;
mod node;
mod render_geometry;
mod render_model;
mod renderer;

pub use camera::{Camera, CameraSpec};
pub use material::{MaterialCustomization, MaterialName};
pub use node::NodeCustomization;
pub use render_geometry::{RenderGeometry, RenderGeometryPrimitive};
pub use render_model::RenderModel;
pub use renderer::{RenderCommand, Renderer};
