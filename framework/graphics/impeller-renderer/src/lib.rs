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

//! This crate provides an Impeller-based renderer for the display-safety framework.

/// Provides the main Impeller rendering logic.
mod renderer;
pub use renderer::*;

/// Defines error types specific to the Impeller renderer.
pub mod error;

/// Contains utility functions and types for the renderer.
mod utils;
pub use utils::*;
