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

//! This crate provides a declarative UI framework.

use crate::view_params::SquooshViewParams;
use dc_bundle::color::Color;
use dc_bundle::variable::color_or_var::ColorOrVarType;
use dc_bundle::variable::ColorOrVar;
use harry_animation::animated_value::AnimatedValue;
use interpolator::view_params_interpolator::ViewParamsInterpolator;

/// Provides logic for converting DesignCompose Views to SquooshViews.
pub mod conversion;
/// Defines drawable elements, their styles, and geometric primitives.
pub mod drawable;
/// Provides interpolation logic for view parameters, enabling animations.
pub mod interpolator;
/// Defines component override structures.
pub mod overrides;
/// Stores pre-converted views for efficient variant swapping.
pub mod repository;
/// Handles 2D transformations like translation, rotation, and scaling.
pub mod transform;
/// Manages transitions and animations between different view states.
pub mod transitions;
/// Represents a Squoosh view, which is a fundamental UI component.
pub mod view;
/// Defines parameters that control the appearance and layout of a Squoosh view.
pub mod view_params;

/// Provides shared test helpers and utilities for the `squoosh` crate.
#[cfg(test)]
pub mod testing;

/// A layout animation type.
///
/// This type alias represents an animated value specifically for `SquooshViewParams`,
/// using `ViewParamsInterpolator` to handle the interpolation between states.
pub type SquooshAnimation = AnimatedValue<SquooshViewParams, ViewParamsInterpolator>;

/// Applies a mutation function to a `Color` within an `Option<ColorOrVar>`.
///
/// If `color_or_var` is `Some(ColorOrVarType::Color(color))`, the function `ff`
/// is applied to `color`, and the result is wrapped back into `Some(ColorOrVar)`.
/// If `color_or_var` is `Some(ColorOrVarType::Var { .. })` or `None`, or if the
/// `ColorOrVarType` is an unexpected variant, `color_or_var` is returned unchanged
/// or `None` is returned respectively.
pub fn mut_color_or_default(
    color_or_var: Option<ColorOrVar>,
    mut ff: impl FnMut(Color) -> Color,
) -> Option<ColorOrVar> {
    if let Some(ref c) = color_or_var {
        match &c.ColorOrVarType {
            Some(ColorOrVarType::Color(color)) => Some(ColorOrVar {
                ColorOrVarType: Some(ColorOrVarType::Color(ff(color.clone()))),
                ..Default::default()
            }),
            Some(ColorOrVarType::Var { .. }) | None => color_or_var,
            // Protobuf enums are not exhaustive.
            _ => None,
        }
    } else {
        color_or_var
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_bundle::variable::color_or_var::{ColorOrVarType, ColorVar};

    #[test]
    fn test_squoosh_lib_exists() {
        let root_exists = true;
        assert!(root_exists);
    }

    fn invert_color(color: Color) -> Color {
        Color {
            r: 255 - color.r,
            g: 255 - color.g,
            b: 255 - color.b,
            a: color.a,
            ..Default::default()
        }
    }

    #[test]
    fn test_mut_color_or_default_none() {
        let result = mut_color_or_default(None, invert_color);
        assert_eq!(result, None);
    }

    #[test]
    fn test_mut_color_or_default_color() {
        let color = Color { r: 10, g: 20, b: 30, a: 255, ..Default::default() };
        let color_or_var = Some(ColorOrVar {
            ColorOrVarType: Some(ColorOrVarType::Color(color.clone())),
            ..Default::default()
        });
        let result = mut_color_or_default(color_or_var, invert_color);
        match result {
            Some(ColorOrVar { ColorOrVarType: Some(ColorOrVarType::Color(new_color)), .. }) => {
                assert_eq!(new_color.r, 255 - color.r);
                assert_eq!(new_color.g, 255 - color.g);
                assert_eq!(new_color.b, 255 - color.b);
            }
            _ => panic!("Expected ColorOrVarType::Color"),
        }
    }

    #[test]
    fn test_mut_color_or_default_var() {
        let color_or_var = Some(ColorOrVar {
            ColorOrVarType: Some(ColorOrVarType::Var(ColorVar {
                id: "my_var".to_string(),
                ..Default::default()
            })),
            ..Default::default()
        });
        let result = mut_color_or_default(color_or_var.clone(), invert_color);
        assert_eq!(result, color_or_var);
    }
}
