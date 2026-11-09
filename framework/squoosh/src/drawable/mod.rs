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

/// Defines geometric primitives like points, sizes, and rectangles.
pub mod bounds;
/// Handles layout properties and calculations.
pub mod layout;
/// Defines shapes that can be drawn, like rectangles and paths.
pub mod shape;
/// Contains styling information for drawables, such as colors, fonts, and shadows.
pub mod style;
/// Defines the mapping between variables and style fields.
pub mod style_bindings;
/// Defines override structures for sparse style updates.
pub mod style_override;
/// Provides text rendering capabilities and related styling.
pub mod text;
/// Manages transformations like translation, rotation, and scaling.
pub mod transform;

/// Contains the core `Drawable` trait and its implementations.
pub mod internal_drawable;
/// Re-exports the `internal_drawable` module for easier access to the `Drawable` trait and related items.
pub use internal_drawable as drawable;
