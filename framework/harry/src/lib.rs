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

//! Harry is a framework for building high-availability rendering (HAR)
//! applications.

/// Handles camera data processing and integration.
pub mod camera_data;
/// Manages design tokens and CSS-like variables for styling.
pub mod design_tokens_and_variables;
/// Represents and manages DesignCompose documents.
pub mod document;
/// Defines error types specific to the Harry framework.
pub mod error;
/// Collects image dependencies from a view hierarchy.
pub mod image_deps;
/// A helper for measuring and truncating vector paths.
pub mod path_measure;
/// The PreRenderer orchestrates the transformation from a design document and customizations into a
/// renderable display list.
pub mod pre_renderer;
/// Handles the presentation logic, converting state to renderable views.
pub mod presentation;
/// Implements the state reducer pattern for managing application state.
pub mod reducer;
/// Manages side effects triggered by state changes.
pub mod side_effects;
/// Handles the splash screen display and logic.
pub mod splash;
/// Defines the application state structure.
pub mod state;
/// Helper functions for text processing and layout.
pub mod text_helper;
/// Defines the UI model trait and related structures.
pub mod ui_model;
/// Handles vehicle data integration and structures.
pub mod vehicle_data;

/// Contains the `PreRenderCache` struct and associated hashing logic for optimizing
/// the rendering pipeline by caching structural view trees.
pub mod pre_render_cache;
