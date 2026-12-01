/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! This crate defines common graphics and geometry types used by the HAR.

use dc_bundle::color::Color as DcColor;
use dc_bundle::variable::color_or_var::ColorOrVarType;
use dc_bundle::variable::ColorOrVar;

/// A color value.
///
/// Valid values are 0.0 to 1.0, inclusive.
#[derive(Debug, Clone, Copy)]
pub struct Color {
    /// The red component of the color (0.0 to 1.0).
    pub r: f32,
    /// The green component of the color (0.0 to 1.0).
    pub g: f32,
    /// The blue component of the color (0.0 to 1.0).
    pub b: f32,
    /// The alpha (opacity) component of the color (0.0 to 1.0).
    pub a: f32,
}

impl PartialEq for Color {
    fn eq(&self, other: &Self) -> bool {
        f32_eq(self.r, other.r)
            && f32_eq(self.g, other.g)
            && f32_eq(self.b, other.b)
            && f32_eq(self.a, other.a)
    }
}

impl Eq for Color {}

impl std::hash::Hash for Color {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        normalize_f32(self.r).hash(state);
        normalize_f32(self.g).hash(state);
        normalize_f32(self.b).hash(state);
        normalize_f32(self.a).hash(state);
    }
}

impl From<&ColorOrVar> for Color {
    /// Converts a `dc_bundle::variable::ColorOrVar` into a `Color`.
    fn from(color_or_var: &ColorOrVar) -> Self {
        if let Some(color_or_var_type) = &color_or_var.ColorOrVarType {
            match color_or_var_type {
                ColorOrVarType::Var(var) => {
                    if let Some(fallback) = var.fallback.as_ref() {
                        return Color::from(fallback);
                    }
                    log::error!("Color variable {} was not properly resolved", var.id);
                    return Color::HOT_PINK;
                }
                ColorOrVarType::Color(c) => {
                    return Color::from(c);
                }
                other => panic!("Unexpected ColorOrVarType: {:?}", other),
            }
        }
        panic!("Color entry not found!");
    }
}

impl From<&DcColor> for Color {
    /// Converts a `dc_bundle::color::Color` (with u32 components 0-255) into a
    /// `Color` (with f32 components 0.0-1.0).
    fn from(color: &DcColor) -> Self {
        Color {
            r: color.r as f32 / 255.0,
            g: color.g as f32 / 255.0,
            b: color.b as f32 / 255.0,
            a: color.a as f32 / 255.0,
        }
    }
}

impl From<&dc_bundle::color::FloatColor> for Color {
    /// Converts a `dc_bundle::color::FloatColor` into a `Color`.
    fn from(color: &dc_bundle::color::FloatColor) -> Self {
        Color { r: color.r, g: color.g, b: color.b, a: color.a }
    }
}

impl From<&Color> for DcColor {
    /// Converts a `Color` (with f32 components 0.0-1.0) back into a
    /// `dc_bundle::color::Color` (with u32 components 0-255).
    fn from(val: &Color) -> Self {
        DcColor {
            r: (val.r * 255.0).round() as u32,
            g: (val.g * 255.0).round() as u32,
            b: (val.b * 255.0).round() as u32,
            a: (val.a * 255.0).round() as u32,
            ..Default::default()
        }
    }
}

impl From<Color> for DcColor {
    /// Converts a `Color` (with f32 components 0.0-1.0) back into a
    /// `dc_bundle::color::Color` (with u32 components 0-255).
    fn from(val: Color) -> Self {
        DcColor {
            r: (val.r * 255.0).round() as u32,
            g: (val.g * 255.0).round() as u32,
            b: (val.b * 255.0).round() as u32,
            a: (val.a * 255.0).round() as u32,
            ..Default::default()
        }
    }
}

impl From<&Color> for ColorOrVar {
    /// Converts a `Color` into a `dc_bundle::variable::ColorOrVar`.
    fn from(val: &Color) -> Self {
        ColorOrVar { ColorOrVarType: Some(ColorOrVarType::Color(val.into())), ..Default::default() }
    }
}

impl From<(f32, f32, f32, f32)> for Color {
    /// Converts a tuple of four `f32` values (r, g, b, a) into a `Color`.
    fn from(value: (f32, f32, f32, f32)) -> Self {
        Self { r: value.0, g: value.1, b: value.2, a: value.3 }
    }
}

impl From<DcColor> for Color {
    /// Converts a `dc_bundle::color::Color` (with u32 components 0-255) into a
    /// `Color` (with f32 components 0.0-1.0).
    fn from(color: DcColor) -> Self {
        Color {
            r: color.r as f32 / 255.0,
            g: color.g as f32 / 255.0,
            b: color.b as f32 / 255.0,
            a: color.a as f32 / 255.0,
        }
    }
}

impl Color {
    /// Returns the color components as a tuple of f32 values (r, g, b, a).
    pub fn as_f32_tuple(&self) -> (f32, f32, f32, f32) {
        (self.r, self.g, self.b, self.a)
    }

    // Equivalent color values from the implementation for Color in Design Compose.
    /// Represents the color white (R:1, G:1, B:1, A:1).
    pub const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    /// Represents the color black (R:0, G:0, B:0, A:1).
    pub const BLACK: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    /// Represents the color red (R:1, G:0, B:0, A:1).
    pub const RED: Color = Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
    /// Represents the color green (R:0, G:1, B:0, A:1).
    pub const GREEN: Color = Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 };
    /// Represents the color blue (R:0, G:0, B:1, A:1).
    pub const BLUE: Color = Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 };
    /// Represents the color yellow (R:1, G:1, B:0, A:1).
    pub const YELLOW: Color = Color { r: 1.0, g: 1.0, b: 0.0, a: 1.0 };
    /// Represents the color magenta (R:1, G:0, B:1, A:1).
    pub const MAGENTA: Color = Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    /// Represents the color cyan (R:0, G:1, B:1, A:1).
    pub const CYAN: Color = Color { r: 0.0, g: 1.0, b: 1.0, a: 1.0 };
    /// Represents the color gray (R:0.5, G:0.5, B:0.5, A:1).
    pub const GRAY: Color = Color { r: 0.5, g: 0.5, b: 0.5, a: 1.0 };
    /// Represents the color hot pink (R:1, G:0.412, B:0.706, A:1).
    pub const HOT_PINK: Color = Color { r: 1.0, g: 0.412, b: 0.706, a: 1.0 };
}

/// Color stop data, used for establishing color gradients.
///
/// The `position` parameter varies between 0.0 and 1.0, representing the center
/// of the gradient (0.0) and the edge (1.0).
#[derive(Debug, Clone, PartialEq)]
pub struct ColorStop {
    /// The position of the color stop along the gradient, from 0.0 to 1.0.
    pub position: f32,
    /// The color at this stop.
    pub color: Color,
    /// The original opacity of the gradient layer this stop belongs to.
    pub opacity: f32,
}

impl From<&dc_bundle::background::background::ColorStop> for ColorStop {
    /// Converts a `dc_bundle::background::background::ColorStop` into a `ColorStop`.
    fn from(color_stop: &dc_bundle::background::background::ColorStop) -> Self {
        let Some(in_color) = color_stop.color.as_ref() else {
            panic!("ColorStop entry not found!");
        };
        ColorStop { position: color_stop.position, color: Color::from(in_color), opacity: 1.0 }
    }
}

impl From<&ColorStop> for dc_bundle::background::background::ColorStop {
    /// Converts a `ColorStop` back into a `dc_bundle::background::background::ColorStop`.
    fn from(val: &ColorStop) -> Self {
        dc_bundle::background::background::ColorStop {
            position: val.position,
            color: Some((&val.color).into()).into(),
            ..Default::default()
        }
    }
}

/// Geometric primitives (points, sizes, rectangles).
pub mod bounds;
/// Path geometry types (paths, commands, winding rules).
pub mod path;
/// Resource management types.
pub mod resources;
/// Styling types (backgrounds, gradients, scale modes).
pub mod style;
/// Transformations (affine transforms).
pub mod transform;
/// Vector graphics types (images, elements).
pub mod vector;

pub use bounds::{Point, Rect, Size};
pub use path::{
    PathCommand, PathElement, StrokeCap, WindingRule, PATH_COMMAND_CLOSE, PATH_COMMAND_CUBIC_TO,
    PATH_COMMAND_LINE_TO, PATH_COMMAND_MOVE_TO, PATH_COMMAND_QUAD_TO,
};
pub use resources::{Resource, ResourceManagerMessage};
pub use style::{Background, RenderMethod, ScaleMode};
pub use transform::{AffineTransform, Transform};
pub use vector::{VectorElement, VectorImage, VectorPathElement};

/// Normalizes an f32 value for consistent hashing and comparisons.
/// Maps NaN to the canonical 0x7fc00000_u32, and -0.0 to 0.0.
pub fn normalize_f32(f: f32) -> u32 {
    let f_norm = if f == 0.0 { 0.0 } else { f };
    if f_norm.is_nan() {
        0x7fc00000
    } else {
        f_norm.to_bits()
    }
}

/// Compares two f32 values for equality after normalization.
pub fn f32_eq(a: f32, b: f32) -> bool {
    normalize_f32(a) == normalize_f32(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_conversion_rounding() {
        let color = Color { r: 0.999999, g: 0.5, b: 0.000001, a: 1.0 };
        let dc_color: DcColor = (&color).into();
        assert_eq!(dc_color.r, 255);
        assert_eq!(dc_color.g, 128);
        assert_eq!(dc_color.b, 0);
        assert_eq!(dc_color.a, 255);

        let dc_color2: DcColor = color.into();
        assert_eq!(dc_color2.r, 255);
        assert_eq!(dc_color2.g, 128);
        assert_eq!(dc_color2.b, 0);
        assert_eq!(dc_color2.a, 255);
    }
}
