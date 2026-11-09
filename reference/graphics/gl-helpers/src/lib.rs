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

//! This crate provides helper functions and sample 3D objects (with shaders) for testing OpenGL rendering.

// TODO(b/444542406): Fix the lints and remove these allow attributes.

/// Error types for the gl-helpers crate.
pub mod error;
mod gl_helpers;
pub use gl_helpers::*;

/// Module containing various renderable OpenGL content.
pub mod gl_content;
