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

/// Identifies a specific field within the Style or View that can be driven by a variable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BindingTarget {
    /// Binds to the text color.
    TextColor,
    /// Binds to the font size.
    FontSize,
    /// Binds to the font weight.
    FontWeight,
    /// Binds to the opacity.
    Opacity,
    /// Binds to the width.
    Width,
    /// Binds to the height.
    Height,
    /// Binds to a specific background color by index.
    BackgroundColor {
        /// Index into the background vector
        index: usize,
    },
    /// Binds to a specific color stop within a gradient background.
    GradientStopColor {
        /// The index of the background to target.
        background_index: usize,
        /// The index of the color stop within the gradient to target.
        stop_index: usize,
    },

    /// Binds to a specific stroke color by index.
    StrokeColor(usize),
    /// Binds to the stroke weight.
    StrokeWeight,
    /// Binds to a specific corner radius by index (TopLeft, TopRight, BottomRight, BottomLeft).
    CornerRadius(usize), // Index for corner radii (TopLeft, TopRight, BottomRight, BottomLeft)
}

/// A single binding: "When variable `var_id` changes, update `target_field`."
#[derive(Clone, Debug, PartialEq)]
pub struct VariableBinding {
    /// The ID of the variable to bind to.
    pub var_id: String,
    /// The field to update when the variable changes.
    pub target_field: BindingTarget,
    // Fallback values are typically baked into the initial Style,
    // so we might not strictly need them here if we trust the initial hydration.
    // However, having them allows for a "reset to default" if the variable disappears.
}
