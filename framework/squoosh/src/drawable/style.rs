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

use crate::drawable::bounds::Point;
use crate::drawable::bounds::Size;
use crate::drawable::drawable::get_num_or_die;
use crate::drawable::layout::{Dimension, Layout};
use crate::drawable::style_bindings::BindingTarget;
use crate::drawable::text::FontStyle;
use crate::drawable::text::LineHeight;
use crate::drawable::text::TextAlign;
use crate::drawable::text::TextAlignVertical;
use crate::drawable::text::TextDecoration;
use crate::drawable::text::TextOverflow;
use crate::drawable::text::TextShadow;
use crate::drawable::transform::AffineTransform;
use crate::drawable::transform::Transform;
use dc_bundle::background::background::Background_type;
use dc_bundle::background::background::ScaleMode as DcScaleMode;
use dc_bundle::background::Background as DcBackground;
use dc_bundle::blend::BlendMode as DcBlendMode;
use dc_bundle::meter_data::MeterData as DcMeterData;
use dc_bundle::path::stroke_weight::{Individual, Stroke_weight_type};
use dc_bundle::path::Stroke as DcStroke;
use dc_bundle::path::StrokeAlign as DcStrokeAlign;
use dc_bundle::path::StrokeWeight as DcStrokeWeight;
use dc_bundle::positioning::LayoutSizing as DcLayoutSizing;
use dc_bundle::positioning::Overflow as DcOverflow;
use dc_bundle::shader::{
    shader_uniform_value::Value_type as DcUniformValueType, ShaderData as DcShaderData,
    ShaderUniform as DcShaderUniform, ShaderUniformValue as DcShaderUniformValue,
};
use dc_bundle::shadow as DcShadow;
use dc_bundle::shadow::box_shadow::Shadow_box;
use dc_bundle::variable::variable_value::Value;
use dc_bundle::variable::VariableValue;
use dc_bundle::view_style::ViewStyle;
use har_types::Color;
use har_types::ColorStop;
use protobuf::{EnumOrUnknown, MessageField};

/// Defines the visual styling attributes for a drawable element.
///
/// Equivalent to NodeStyle from DesignCompose, with all variables resolved, and
/// elements that are not supported by HAR removed.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// The primary color used for text.
    pub text_color: Background,
    /// The size of the font in pixels.
    pub font_size: f32,
    /// The name of the font family.
    pub font_family: Option<String>,
    /// The weight of the font (e.g., 400 for normal, 700 for bold).
    pub font_weight: f32,
    /// The style of the font (e.g., normal, italic).
    pub font_style: FontStyle,
    /// The spacing between letters.
    pub letter_spacing: Option<f32>,
    /// A list of background layers.
    pub background: Vec<Background>,
    /// A list of box shadow effects.
    pub box_shadow: Vec<BoxShadow>,
    /// The stroke (border) style.
    pub stroke: Stroke,
    /// The opacity of the element, from 0.0 (transparent) to 1.0 (opaque).
    pub opacity: f32,
    /// The transformation applied to the element.
    pub transform: Option<Transform>,
    /// The transformation applied relative to the element's parent.
    pub relative_transform: Option<Transform>,
    /// The horizontal alignment of text.
    pub text_align: TextAlign,
    /// The vertical alignment of text.
    pub text_align_vertical: TextAlignVertical,
    /// How text is decorated (e.g.: underline or strikethrough).
    pub text_decoration: TextDecoration,
    /// How text overflow is handled.
    pub text_overflow: TextOverflow,
    /// The shadow effect applied to text.
    pub text_shadow: Option<TextShadow>,
    /// The size of the node.
    pub node_size: Size,
    /// The height of each line of text.
    pub line_height: LineHeight,
    /// The maximum number of lines for text; None means no limit.
    pub line_count: Option<usize>,
    /// The blend mode used when compositing this element.
    pub blend_mode: BlendMode,
    /// How content that overflows the element's bounds is handled.
    pub overflow: Overflow,
    /// Data for rendering meter-like graphics (e.g., gauges, progress bars).
    pub meter_data: Option<MeterData>,
    /// Layout properties for the element.
    pub layout: Layout,
    /// Custom shader effect
    pub shader: Option<Shader>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            text_color: Background::None,
            font_size: 0.0,
            font_family: None,
            font_weight: 0.0,
            font_style: FontStyle::Normal,
            letter_spacing: None,
            background: Vec::default(),
            box_shadow: Vec::default(),
            stroke: Stroke::default(),
            opacity: 0.0,
            transform: None,
            relative_transform: None,
            text_align: TextAlign::Unspecified,
            text_align_vertical: TextAlignVertical::Unspecified,
            text_decoration: TextDecoration::Unspecified,
            text_overflow: TextOverflow::Unspecified,
            text_shadow: None,
            node_size: Size { width: 0.0, height: 0.0 },
            line_height: LineHeight::Percent(1.0),
            line_count: None,
            blend_mode: BlendMode::PassThrough,
            overflow: Overflow::Visible,
            meter_data: None,
            layout: Layout::default(),
            shader: None,
        }
    }
}

impl Style {
    /// Applies a variable value to a specific field in the style.
    pub fn apply_binding(&mut self, field: BindingTarget, value: &VariableValue) {
        match field {
            BindingTarget::TextColor => {
                if let Some(Value::Color(c)) = &value.Value {
                    self.text_color = Background::Solid(c.into());
                }
            }
            BindingTarget::FontSize => {
                if let Some(Value::Number(n)) = &value.Value {
                    self.font_size = *n;
                }
            }
            BindingTarget::FontWeight => {
                if let Some(Value::Number(n)) = &value.Value {
                    self.font_weight = *n;
                }
            }
            BindingTarget::Opacity => {
                if let Some(Value::Number(n)) = &value.Value {
                    self.opacity = *n;
                }
            }
            BindingTarget::Width => {
                if let Some(Value::Number(n)) = &value.Value {
                    self.node_size.width = *n;
                }
            }
            BindingTarget::Height => {
                if let Some(Value::Number(n)) = &value.Value {
                    self.node_size.height = *n;
                }
            }
            BindingTarget::BackgroundColor(index) => {
                if let Some(background) = self.background.get_mut(index) {
                    if let Some(Value::Color(c)) = &value.Value {
                        *background = Background::Solid(c.into());
                    }
                }
            }
            BindingTarget::GradientStopColor { background_index, stop_index } => {
                if let Some(background) = self.background.get_mut(background_index) {
                    if let Some(Value::Color(c)) = &value.Value {
                        match background {
                            Background::LinearGradient { color_stops, .. }
                            | Background::AngularGradient { color_stops, .. }
                            | Background::RadialGradient { color_stops, .. } => {
                                if let Some(stop) = color_stops.get_mut(stop_index) {
                                    stop.color = c.into();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            BindingTarget::StrokeColor(index) => {
                if let Some(Value::Color(c)) = &value.Value {
                    if let Some(stroke_bg) = self.stroke.strokes.get_mut(index) {
                        *stroke_bg = Background::Solid(c.into());
                    } else if index == self.stroke.strokes.len() {
                        // Allow appending if index is exactly next
                        self.stroke.strokes.push(Background::Solid(c.into()));
                    } else {
                        log::warn!(
                            "StrokeColor binding index {} out of bounds (len: {})",
                            index,
                            self.stroke.strokes.len()
                        );
                    }
                }
            }
            BindingTarget::StrokeWeight => {
                if let Some(Value::Number(n)) = &value.Value {
                    self.stroke.stroke_weight = StrokeWeight::Uniform(*n);
                }
            }
            _ => {
                // Other targets (like CornerRadius) are handled at the View level
            }
        }
    }
}

impl From<&Option<ViewStyle>> for Style {
    /// Converts an optional `dc_bundle::view_style::ViewStyle` into a `Style`.
    /// If the input is `None`, a default `Style` is returned.
    fn from(style: &Option<ViewStyle>) -> Self {
        if let Some(style) = style {
            Style::from(style)
        } else {
            log::warn!("ViewStyle is missing");
            Style::default()
        }
    }
}

impl From<&ViewStyle> for Style {
    /// Converts a `dc_bundle::view_style::ViewStyle` into a `Style`.
    fn from(view_style: &ViewStyle) -> Self {
        let Some(node_style) = view_style.node_style.as_ref() else {
            panic!("NodeStyle is missing");
        };
        let Some(layout_style) = view_style.layout_style.as_ref() else {
            panic!("LayoutStyle is missing");
        };
        let Some(font_color) = node_style.font_color.as_ref() else {
            panic!("Text color is missing in NodeStyle definition");
        };
        let Some(font_size) = node_style.font_size.as_ref() else {
            panic!("Font size is missing in NodeStyle definition");
        };
        let Some(font_weight) = node_style.font_weight.as_ref() else {
            panic!("Font weight is missing in NodeStyle definition");
        };
        let Some(font_weight) = font_weight.weight.as_ref() else {
            panic!("Font weight is missing in NodeStyle definition");
        };
        let Some(stroke) = node_style.stroke.as_ref() else {
            panic!("Stroke is missing in NodeStyle definition");
        };
        let Some(node_size) = node_style.node_size.as_ref() else {
            panic!("Node size is missing in NodeStyle definition");
        };
        let line_height = if let Some(line_height) = node_style.line_height.as_ref() {
            line_height.into()
        } else {
            LineHeight::Percent(1.0)
        };
        let mut layout: Layout = layout_style.into();

        // Figma sizing modes (Fixed/Hug/Fill) are explicitly provided in NodeStyle.
        // LayoutStyle may have lossy conversion (e.g. Fixed -> Auto when AlignSelf is Stretch).
        // We override the calculated layout size to respect the original Figma intent.
        match node_style.horizontal_sizing.enum_value_or_default() {
            DcLayoutSizing::LAYOUT_SIZING_FIXED => {
                let w =
                    layout_style.bounding_box.as_ref().map(|b| b.width).unwrap_or(node_size.width);
                layout.size.width = Dimension::Points(w);
                layout.min_size.width = Dimension::Points(w);
                layout.max_size.width = Dimension::Points(w);
            }
            DcLayoutSizing::LAYOUT_SIZING_HUG | DcLayoutSizing::LAYOUT_SIZING_FILL => {
                layout.size.width = Dimension::Auto;
                layout.min_size.width = Dimension::Auto;
                layout.max_size.width = Dimension::Auto;
            }
            _ => {}
        }
        match node_style.vertical_sizing.enum_value_or_default() {
            DcLayoutSizing::LAYOUT_SIZING_FIXED => {
                let h = layout_style
                    .bounding_box
                    .as_ref()
                    .map(|b| b.height)
                    .unwrap_or(node_size.height);
                layout.size.height = Dimension::Points(h);
                layout.min_size.height = Dimension::Points(h);
                layout.max_size.height = Dimension::Points(h);
            }
            DcLayoutSizing::LAYOUT_SIZING_HUG | DcLayoutSizing::LAYOUT_SIZING_FILL => {
                layout.size.height = Dimension::Auto;
                layout.min_size.height = Dimension::Auto;
                layout.max_size.height = Dimension::Auto;
            }
            _ => {}
        }

        Style {
            text_color: font_color.into(),
            font_size: get_num_or_die(font_size),
            font_family: node_style.font_family.clone(),
            font_weight: get_num_or_die(font_weight),
            font_style: node_style.font_style.enum_value_or_default().into(),
            letter_spacing: node_style.letter_spacing,
            background: node_style.backgrounds.iter().map(Into::into).collect(),
            box_shadow: node_style.box_shadows.iter().map(Into::into).collect(),
            stroke: stroke.into(),
            opacity: node_style.opacity.unwrap_or(1.0),
            transform: node_style.transform.as_ref().map(Into::into),
            relative_transform: node_style.relative_transform.as_ref().map(Into::into),
            text_align: node_style.text_align.enum_value_or_default().into(),
            text_align_vertical: node_style.text_align_vertical.enum_value_or_default().into(),
            text_decoration: node_style.text_decoration.enum_value_or_default().into(),
            text_overflow: node_style.text_overflow.enum_value_or_default().into(),
            text_shadow: node_style.text_shadow.as_ref().map(Into::into),
            node_size: node_size.into(),
            line_height,
            line_count: node_style.line_count.map(|x| x as usize),
            blend_mode: node_style.blend_mode.enum_value_or_default().into(),
            overflow: node_style.overflow.enum_value_or_default().into(),
            meter_data: node_style.meter_data.as_ref().map(Into::into),
            layout,
            shader: node_style.shader_data.as_ref().map(Into::into),
        }
    }
}

/// A custom shader effect.
#[derive(Debug, Clone, PartialEq)]
pub struct Shader {
    /// A key identifying the shader resource.
    pub key: String,
    /// A fallback color to use if the shader fails to load.
    pub fallback: Color,
    /// A list of uniform values to pass to the shader.
    pub uniforms: Vec<ShaderUniform>,
}

/// A single uniform value for a shader.
#[derive(Debug, Clone, PartialEq)]
pub struct ShaderUniform {
    /// The name of the uniform.
    pub name: String,
    /// The value of the uniform.
    pub value: ShaderUniformValue,
}

/// An enum representing the different data types a uniform can hold.
#[derive(Debug, Clone, PartialEq)]
pub enum ShaderUniformValue {
    /// A single floating-point value.
    Float(f32),
    /// A vector of floating-point values.
    FloatVec(Vec<f32>),
    /// A color value.
    FloatColor(Color),
    /// An image value.
    Image(ShaderUniformImage),
}

/// An enum representing the different ways an image can be identified.
#[derive(Debug, Clone, PartialEq)]
pub enum ShaderUniformImage {
    /// An image identified by a key.
    Ref {
        /// The key of the image.
        key: String,
    },
    /// An image represented by a byte array.
    Bytes(Vec<u8>),
    /// An image identified by a resource ID.
    Resource(u32),
}

impl From<&DcShaderUniformValue> for ShaderUniformValue {
    fn from(value: &DcShaderUniformValue) -> Self {
        if let Some(value_type) = &value.value_type {
            match value_type {
                DcUniformValueType::FloatValue(v) => ShaderUniformValue::Float(*v),
                DcUniformValueType::FloatVecValue(v) => {
                    ShaderUniformValue::FloatVec(v.floats.clone())
                }
                DcUniformValueType::FloatColorValue(v) => {
                    let c: Color = v.into();
                    ShaderUniformValue::FloatColor(c)
                }
                DcUniformValueType::ImageRefValue(v) => {
                    ShaderUniformValue::Image(ShaderUniformImage::Ref { key: v.key.clone() })
                }
                DcUniformValueType::ImageBytesValue(v) => {
                    ShaderUniformValue::Image(ShaderUniformImage::Bytes(v.data.clone()))
                }
                DcUniformValueType::ImageResourceValue(v) => {
                    ShaderUniformValue::Image(ShaderUniformImage::Resource(v.resource_id))
                }
                // Ignoring Int types for now
                _ => panic!("Unsupported uniform type"),
            }
        } else {
            panic!("Uniform value is missing");
        }
    }
}

impl From<&DcShaderUniform> for ShaderUniform {
    fn from(uniform: &DcShaderUniform) -> Self {
        let value = uniform.value.as_ref().expect("Uniform value is missing");
        ShaderUniform { name: uniform.name.clone(), value: value.into() }
    }
}

impl From<&DcShaderData> for Shader {
    fn from(shader_data: &DcShaderData) -> Self {
        let fallback_color =
            shader_data.shader_fallback_color.as_ref().expect("Fallback color is missing");
        Shader {
            key: har_utils::hash::fnv1a_hash_and_format(shader_data.shader.as_bytes()),
            fallback: fallback_color.into(),
            uniforms: shader_data.shader_uniforms.values().map(Into::into).collect(),
        }
    }
}

/// Settings for a box shadow to be drawn under (Outset) or atop (Inset) the view.
#[derive(Debug, Clone, PartialEq)]
pub enum BoxShadow {
    /// Shadow is drawn outside the element's bounds.
    Outset(ShadowStyle),
    /// Shadow is drawn inside the element's bounds.
    Inset(ShadowStyle),
}

impl From<&DcShadow::BoxShadow> for BoxShadow {
    /// Converts a `dc_bundle::shadow::BoxShadow` into a `BoxShadow`.
    fn from(shadow: &DcShadow::BoxShadow) -> Self {
        let Some(shadow_box) = &shadow.shadow_box else {
            panic!("Shadow box settings not specified in BoxShadow")
        };
        match shadow_box {
            Shadow_box::Outset(s) => BoxShadow::Outset(s.into()),
            Shadow_box::Inset(s) => BoxShadow::Inset(s.into()),
            _ => panic!("Unexpected shadow box type: {:?}", shadow_box),
        }
    }
}

/// Defines the style of a shadow effect.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowStyle {
    /// The radius of the blur effect for the shadow.
    pub blur_radius: f32,
    /// The distance the shadow is expanded outward from its original shape.
    pub spread_radius: f32,
    /// The color of the shadow.
    pub color: Color,
    /// The horizontal offset of the shadow.
    pub offset_x: f32,
    /// The vertical offset of the shadow.
    pub offset_y: f32,
}

impl From<&DcShadow::box_shadow::Shadow> for ShadowStyle {
    /// Converts a `dc_bundle::shadow::box_shadow::Shadow` into a `ShadowStyle`.
    fn from(shadow: &DcShadow::box_shadow::Shadow) -> Self {
        let color = shadow.color.as_ref().map(Into::into).unwrap_or_else(|| {
            log::warn!("Color not provided in BoxShadow definition");
            Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }
        });

        ShadowStyle {
            blur_radius: shadow.blur_radius,
            spread_radius: shadow.spread_radius,
            color,
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
        }
    }
}

/// Porter-Duff blending mode to be applied when drawing the node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BlendMode {
    /// Blend mode is not specified.
    Unspecified = 0,
    /// Default blend mode, defers blending to children.
    PassThrough = 1,
    /// Standard alpha blending.
    Normal = 2,
    /// Selects the darker of the source and destination colors.
    Darken = 3,
    /// Multiplies the source and destination colors.
    Multiply = 4,
    /// Darkens the destination color to reflect the source color.
    LinearBurn = 5,
    /// Darkens the destination color to reflect the source color.
    /// Similar to Linear Burn but stronger.
    ColorBurn = 6,
    /// Selects the lighter of the source and destination colors.
    Lighten = 7,
    /// Brightens the destination color to reflect the source color.
    Screen = 8,
    /// Brightens the destination color to reflect the source color.
    /// Similar to Screen but stronger.
    LinearDodge = 9,
    /// Brightens the destination color to reflect the source color.
    /// Similar to Linear Dodge but stronger.
    ColorDodge = 10,
    /// Multiplies or screens the colors, depending on the destination color.
    Overlay = 11,
    /// Darkens or lightens the colors, depending on the source color.
    SoftLight = 12,
    /// Multiplies or screens the colors, depending on the source color.
    HardLight = 13,
    /// Subtracts the darker of the two constituent colors from the lighter color.
    Difference = 14,
    /// Produces an effect similar to that of the Difference mode but lower
    /// in contrast.
    Exclusion = 15,
    /// Creates a color with the hue of the source color and the saturation
    /// and luminosity of the destination color.
    Hue = 16,
    /// Creates a color with the saturation of the source color and the hue
    /// and luminosity of the destination color.
    Saturation = 17,
    /// Creates a color with the hue and saturation of the source color and
    /// the luminosity of the destination color.
    Color = 18,
    /// Creates a color with the luminosity of the source color and the hue
    /// and saturation of the destination color.
    Luminosity = 19,
}

impl From<DcBlendMode> for BlendMode {
    /// Converts a `dc_bundle::blend::BlendMode` into a `BlendMode`.
    fn from(value: DcBlendMode) -> Self {
        match value {
            DcBlendMode::BLEND_MODE_UNSPECIFIED => BlendMode::Unspecified,
            DcBlendMode::BLEND_MODE_PASS_THROUGH => BlendMode::PassThrough,
            DcBlendMode::BLEND_MODE_NORMAL => BlendMode::Normal,
            DcBlendMode::BLEND_MODE_DARKEN => BlendMode::Darken,
            DcBlendMode::BLEND_MODE_MULTIPLY => BlendMode::Multiply,
            DcBlendMode::BLEND_MODE_LINEAR_BURN => BlendMode::LinearBurn,
            DcBlendMode::BLEND_MODE_COLOR_BURN => BlendMode::ColorBurn,
            DcBlendMode::BLEND_MODE_LIGHTEN => BlendMode::Lighten,
            DcBlendMode::BLEND_MODE_SCREEN => BlendMode::Screen,
            DcBlendMode::BLEND_MODE_LINEAR_DODGE => BlendMode::LinearDodge,
            DcBlendMode::BLEND_MODE_COLOR_DODGE => BlendMode::ColorDodge,
            DcBlendMode::BLEND_MODE_OVERLAY => BlendMode::Overlay,
            DcBlendMode::BLEND_MODE_SOFT_LIGHT => BlendMode::SoftLight,
            DcBlendMode::BLEND_MODE_HARD_LIGHT => BlendMode::HardLight,
            DcBlendMode::BLEND_MODE_DIFFERENCE => BlendMode::Difference,
            DcBlendMode::BLEND_MODE_EXCLUSION => BlendMode::Exclusion,
            DcBlendMode::BLEND_MODE_HUE => BlendMode::Hue,
            DcBlendMode::BLEND_MODE_SATURATION => BlendMode::Saturation,
            DcBlendMode::BLEND_MODE_COLOR => BlendMode::Color,
            DcBlendMode::BLEND_MODE_LUMINOSITY => BlendMode::Luminosity,
        }
    }
}

impl From<i32> for BlendMode {
    /// Converts an `i32` representation of `dc_bundle::blend::BlendMode` into a `BlendMode`.
    fn from(value: i32) -> Self {
        match value {
            val if val == DcBlendMode::BLEND_MODE_UNSPECIFIED as i32 => BlendMode::Unspecified,
            val if val == DcBlendMode::BLEND_MODE_PASS_THROUGH as i32 => BlendMode::PassThrough,
            val if val == DcBlendMode::BLEND_MODE_NORMAL as i32 => BlendMode::Normal,
            val if val == DcBlendMode::BLEND_MODE_DARKEN as i32 => BlendMode::Darken,
            val if val == DcBlendMode::BLEND_MODE_MULTIPLY as i32 => BlendMode::Multiply,
            val if val == DcBlendMode::BLEND_MODE_LINEAR_BURN as i32 => BlendMode::LinearBurn,
            val if val == DcBlendMode::BLEND_MODE_COLOR_BURN as i32 => BlendMode::ColorBurn,
            val if val == DcBlendMode::BLEND_MODE_LIGHTEN as i32 => BlendMode::Lighten,
            val if val == DcBlendMode::BLEND_MODE_SCREEN as i32 => BlendMode::Screen,
            val if val == DcBlendMode::BLEND_MODE_LINEAR_DODGE as i32 => BlendMode::LinearDodge,
            val if val == DcBlendMode::BLEND_MODE_COLOR_DODGE as i32 => BlendMode::ColorDodge,
            val if val == DcBlendMode::BLEND_MODE_OVERLAY as i32 => BlendMode::Overlay,
            val if val == DcBlendMode::BLEND_MODE_SOFT_LIGHT as i32 => BlendMode::SoftLight,
            val if val == DcBlendMode::BLEND_MODE_HARD_LIGHT as i32 => BlendMode::HardLight,
            val if val == DcBlendMode::BLEND_MODE_DIFFERENCE as i32 => BlendMode::Difference,
            val if val == DcBlendMode::BLEND_MODE_EXCLUSION as i32 => BlendMode::Exclusion,
            val if val == DcBlendMode::BLEND_MODE_HUE as i32 => BlendMode::Hue,
            val if val == DcBlendMode::BLEND_MODE_SATURATION as i32 => BlendMode::Saturation,
            val if val == DcBlendMode::BLEND_MODE_COLOR_DODGE as i32 => BlendMode::Color,
            val if val == DcBlendMode::BLEND_MODE_LUMINOSITY as i32 => BlendMode::Luminosity,
            _ => BlendMode::Unspecified,
        }
    }
}

/// How to handle contents that exist outside the boundaries of this node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Overflow {
    /// Content is not clipped and may be visible outside the node's bounds.
    Visible = 0,
    /// Content is clipped to the node's bounds.
    Hidden = 1,
    /// Content is clipped, and scrollbars may be shown to view the overflowing content.
    Scroll = 2,
}

impl From<DcOverflow> for Overflow {
    /// Converts a `dc_bundle::positioning::Overflow` into an `Overflow`.
    fn from(value: DcOverflow) -> Self {
        match &value {
            DcOverflow::OVERFLOW_UNSPECIFIED => Overflow::Visible,
            DcOverflow::OVERFLOW_VISIBLE => Overflow::Visible,
            DcOverflow::OVERFLOW_HIDDEN => Overflow::Hidden,
            DcOverflow::OVERFLOW_SCROLL => Overflow::Scroll,
        }
    }
}

impl From<i32> for Overflow {
    /// Converts an `i32` representation of `dc_bundle::positioning::Overflow` into an `Overflow`.
    fn from(value: i32) -> Self {
        match &value {
            val if *val == DcOverflow::OVERFLOW_UNSPECIFIED as i32 => Overflow::Visible,
            val if *val == DcOverflow::OVERFLOW_VISIBLE as i32 => Overflow::Visible,
            val if *val == DcOverflow::OVERFLOW_HIDDEN as i32 => Overflow::Hidden,
            val if *val == DcOverflow::OVERFLOW_SCROLL as i32 => Overflow::Scroll,
            _ => Overflow::Visible,
        }
    }
}

/// Background to be drawn behind the node's content.
#[derive(Debug, Clone, PartialEq)]
pub enum Background {
    /// No background.
    None,
    /// A solid color background.
    Solid(Color),
    /// A linear gradient background.
    LinearGradient {
        /// The x-coordinate of the gradient's start point.
        start_x: f32,
        /// The y-coordinate of the gradient's start point.
        start_y: f32,
        /// The x-coordinate of the gradient's end point.
        end_x: f32,
        /// The y-coordinate of the gradient's end point.
        end_y: f32,
        /// The color stops defining the gradient.
        color_stops: Vec<ColorStop>,
    },
    /// An angular (conic) gradient background.
    AngularGradient {
        /// The x-coordinate of the gradient's center point.
        center_x: f32,
        /// The y-coordinate of the gradient's center point.
        center_y: f32,
        /// The starting angle of the gradient in degrees.
        angle: f32,
        /// The scale factor of the gradient.
        scale: f32,
        /// The color stops defining the gradient.
        color_stops: Vec<ColorStop>,
    },
    /// A radial gradient background.
    RadialGradient {
        /// The x-coordinate of the gradient's center point.
        center_x: f32,
        /// The y-coordinate of the gradient's center point.
        center_y: f32,
        /// The angle of the gradient in degrees.
        angle: f32,
        /// The radius of the gradient along the x-axis.
        radius_x: f32,
        /// The radius of the gradient along the y-axis.
        radius_y: f32,
        /// The color stops defining the gradient.
        color_stops: Vec<ColorStop>,
    },
    /// An image background.
    Image {
        /// A key identifying the image resource.
        key: String,
        /// An optional affine transformation to apply to the image.
        transform: Option<AffineTransform>,
        /// How the image should be scaled to fit the node.
        scale_mode: ScaleMode,
        /// The opacity of the image.
        opacity: f32,
        /// An optional resource name for the image.
        res_name: Option<String>,
        /// The method used for rendering the image.
        render_method: RenderMethod,
    },
    /// A clear background (fully transparent).
    Clear,
}

impl From<&DcBackground> for Background {
    /// Converts a `dc_bundle::background::Background` into a `Background`.
    fn from(background: &DcBackground) -> Self {
        let Some(background_type) = &background.background_type else {
            panic!("Background entry not found!");
        };
        match background_type {
            Background_type::None(_) => Background::None,
            Background_type::Solid(color) => Background::Solid(Color::from(color)),
            Background_type::LinearGradient(lg) => Background::LinearGradient {
                start_x: lg.start_x,
                start_y: lg.start_y,
                end_x: lg.end_x,
                end_y: lg.end_y,
                color_stops: lg.color_stops.iter().map(Into::into).collect(),
            },
            Background_type::AngularGradient(ag) => Background::AngularGradient {
                center_x: ag.center_x,
                center_y: ag.center_y,
                angle: ag.angle,
                scale: ag.scale,
                color_stops: ag.color_stops.iter().map(Into::into).collect(),
            },
            Background_type::RadialGradient(rg) => Background::RadialGradient {
                center_x: rg.center_x,
                center_y: rg.center_y,
                angle: rg.angle,
                radius_x: rg.radius_x,
                radius_y: rg.radius_y,
                color_stops: rg.color_stops.iter().map(Into::into).collect(),
            },
            Background_type::Image(img) => Background::Image {
                key: img.key.clone(),
                transform: img.transform.clone().into_option().map(Into::into),
                scale_mode: img.scale_mode.enum_value_or_default().into(),
                opacity: img.opacity,
                res_name: img.res_name.clone(),
                render_method: RenderMethod::Default,
            },
            Background_type::Clear(_) => Background::Clear,
            other => panic!("Unexpected background type: {:?}", other),
        }
    }
}

impl From<&Background> for DcBackground {
    /// Converts a `Background` back into a `dc_bundle::background::Background`.
    fn from(val: &Background) -> Self {
        DcBackground {
            background_type: Some(match val {
                Background::None => Background_type::None(Default::default()),
                Background::Solid(color) => Background_type::Solid(color.into()),
                Background::LinearGradient { start_x, start_y, end_x, end_y, color_stops } => {
                    Background_type::LinearGradient(
                        dc_bundle::background::background::LinearGradient {
                            start_x: *start_x,
                            end_x: *end_x,
                            start_y: *start_y,
                            end_y: *end_y,
                            color_stops: color_stops.iter().map(Into::into).collect(),
                            ..Default::default()
                        },
                    )
                }
                Background::AngularGradient { center_x, center_y, angle, scale, color_stops } => {
                    Background_type::AngularGradient(
                        dc_bundle::background::background::AngularGradient {
                            center_x: *center_x,
                            center_y: *center_y,
                            angle: *angle,
                            scale: *scale,
                            color_stops: color_stops.iter().map(Into::into).collect(),
                            ..Default::default()
                        },
                    )
                }
                Background::RadialGradient {
                    center_x,
                    center_y,
                    angle,
                    radius_x,
                    radius_y,
                    color_stops,
                } => Background_type::RadialGradient(
                    dc_bundle::background::background::RadialGradient {
                        center_x: *center_x,
                        center_y: *center_y,
                        angle: *angle,
                        radius_x: *radius_x,
                        radius_y: *radius_y,
                        color_stops: color_stops.iter().map(Into::into).collect(),
                        ..Default::default()
                    },
                ),
                Background::Image { key, transform, scale_mode, opacity, res_name, .. } => {
                    Background_type::Image(dc_bundle::background::background::Image {
                        key: key.clone(),
                        filters: Vec::new(),
                        transform: MessageField::from(
                            transform.as_ref().map(|t: &AffineTransform| t.into()),
                        ),
                        scale_mode: EnumOrUnknown::new((*scale_mode).into()),
                        opacity: *opacity,
                        res_name: res_name.clone(),
                        ..Default::default()
                    })
                }
                Background::Clear => Background_type::Clear(Default::default()),
            }),
            ..Default::default()
        }
    }
}

/// Stroke (similar to a border) to be drawn above the background at the edges
/// of the node.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    /// How the stroke is aligned relative to the node's edges.
    pub stroke_align: StrokeAlign,
    /// The width of the stroke.
    pub stroke_weight: StrokeWeight,
    /// The background(s) used to draw the stroke.
    pub strokes: Vec<Background>,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            stroke_align: StrokeAlign::Unspecified,
            stroke_weight: StrokeWeight::Uniform(0.0),
            strokes: Vec::default(),
        }
    }
}

impl From<&DcStroke> for Stroke {
    /// Converts a `dc_bundle::path::Stroke` into a `Stroke`.
    fn from(stroke: &DcStroke) -> Self {
        let stroke_weight =
            stroke.stroke_weight.as_ref().map(Into::into).unwrap_or(StrokeWeight::Uniform(1.0));
        Stroke {
            stroke_align: stroke.stroke_align.enum_value_or_default().into(),
            stroke_weight,
            strokes: stroke.strokes.iter().map(Into::into).collect(),
        }
    }
}

impl From<&Stroke> for DcStroke {
    /// Converts a `Stroke` back into a `dc_bundle::path::Stroke`.
    fn from(val: &Stroke) -> Self {
        DcStroke {
            stroke_align: EnumOrUnknown::new(val.stroke_align.into()),
            stroke_weight: match val.stroke_weight {
                StrokeWeight::Individual { top, right, bottom, left } => Some(DcStrokeWeight {
                    stroke_weight_type: Some(Stroke_weight_type::Individual(Individual {
                        top,
                        right,
                        bottom,
                        left,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
                .into(),
                StrokeWeight::Uniform(u) => Some(DcStrokeWeight {
                    stroke_weight_type: Some(Stroke_weight_type::Uniform(u)),
                    ..Default::default()
                })
                .into(),
            },
            strokes: val.strokes.iter().map(Into::into).collect(),
            ..Default::default()
        }
    }
}

/// How to align the stroke with the edges of the node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StrokeAlign {
    /// Stroke is unspecified type
    Unspecified = 0,
    /// The stroke is entirely within the containing view. The stroke's outer edge
    /// matches the outer edge of the containing view.
    Inside = 1,
    /// The stroke is centered on the edge of the containing view, and extends into
    /// the view on the inside, and out of the view on the outside.
    Center = 2,
    /// The stroke is entirely outside. The stroke's inner edge is the
    /// outer edge of the containing view.
    Outside = 3,
}

impl From<DcStrokeAlign> for StrokeAlign {
    /// Converts a `dc_bundle::path::StrokeAlign` into a `StrokeAlign`.
    fn from(stroke_align: DcStrokeAlign) -> Self {
        match stroke_align {
            DcStrokeAlign::STROKE_ALIGN_UNSPECIFIED => StrokeAlign::Unspecified,
            DcStrokeAlign::STROKE_ALIGN_INSIDE => StrokeAlign::Inside,
            DcStrokeAlign::STROKE_ALIGN_CENTER => StrokeAlign::Center,
            DcStrokeAlign::STROKE_ALIGN_OUTSIDE => StrokeAlign::Outside,
        }
    }
}

impl From<StrokeAlign> for DcStrokeAlign {
    /// Converts a `StrokeAlign` back into a `dc_bundle::path::StrokeAlign`.
    fn from(stroke_align: StrokeAlign) -> Self {
        match stroke_align {
            StrokeAlign::Unspecified => DcStrokeAlign::STROKE_ALIGN_UNSPECIFIED,
            StrokeAlign::Inside => DcStrokeAlign::STROKE_ALIGN_INSIDE,
            StrokeAlign::Center => DcStrokeAlign::STROKE_ALIGN_CENTER,
            StrokeAlign::Outside => DcStrokeAlign::STROKE_ALIGN_OUTSIDE,
        }
    }
}

/// Width of the stroke. Rectangular shapes can have a different width on each
/// side, if desired.
#[derive(Debug, Clone, PartialEq)]
pub enum StrokeWeight {
    /// A uniform stroke weight applied to all sides.
    Uniform(f32),
    /// Individual stroke weights for each side of a rectangle.
    Individual {
        /// The stroke weight for the top side.
        top: f32,
        /// The stroke weight for the right side.
        right: f32,
        /// The stroke weight for the bottom side.
        bottom: f32,
        /// The stroke weight for the left side.
        left: f32,
    },
}

impl From<&DcStrokeWeight> for StrokeWeight {
    /// Converts a `dc_bundle::path::StrokeWeight` into a `StrokeWeight`.
    fn from(stroke_weight: &DcStrokeWeight) -> Self {
        if let Some(stroke_weight) = &stroke_weight.stroke_weight_type {
            match stroke_weight {
                Stroke_weight_type::Individual(i) => StrokeWeight::Individual {
                    top: i.top,
                    right: i.right,
                    bottom: i.bottom,
                    left: i.left,
                },
                Stroke_weight_type::Uniform(u) => StrokeWeight::Uniform(*u),
                other => panic!("Unexpected stroke weight type {:?}", other),
            }
        } else {
            log::warn!("StrokeWeightType is missing in Stroke definition");
            StrokeWeight::Uniform(1.0)
        }
    }
}

/// How to scale an Image Background to match the available space in the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ScaleMode {
    /// Scale mode is not specified.
    Unspecified = 0,
    /// Scale the image to fill the bounds, cropping if necessary to maintain aspect ratio.
    ///
    Fill = 1,
    /// Scale the image to fit within the bounds, maintaining aspect ratio (letterboxing may occur).
    ///
    Fit = 2,
    /// Tile the image to fill the bounds, without scaling.
    Tile = 3,
    /// Stretch the image to fill the bounds, potentially changing the aspect ratio.
    ///
    Stretch = 4,
}

/// Specifies the rendering method, particularly for images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum RenderMethod {
    /// Default rendering method, typically uses anti-aliasing.
    #[default]
    Default = 0,
    /// Render with pixel-perfect alignment, often disabling anti-aliasing for
    /// a crisp look.
    PixelPerfect = 1,
}

impl From<DcScaleMode> for ScaleMode {
    /// Converts a `dc_bundle::background::background::ScaleMode` into a `ScaleMode`.
    fn from(value: DcScaleMode) -> Self {
        match value {
            DcScaleMode::SCALE_MODE_UNSPECIFIED => ScaleMode::Unspecified,
            DcScaleMode::SCALE_MODE_FILL => ScaleMode::Fill,
            DcScaleMode::SCALE_MODE_FIT => ScaleMode::Fit,
            DcScaleMode::SCALE_MODE_TILE => ScaleMode::Tile,
            DcScaleMode::SCALE_MODE_STRETCH => ScaleMode::Stretch,
        }
    }
}

impl From<ScaleMode> for DcScaleMode {
    /// Converts a `ScaleMode` back into a `dc_bundle::background::background::ScaleMode`.
    fn from(val: ScaleMode) -> Self {
        match val {
            ScaleMode::Unspecified => DcScaleMode::SCALE_MODE_UNSPECIFIED,
            ScaleMode::Fill => DcScaleMode::SCALE_MODE_FILL,
            ScaleMode::Fit => DcScaleMode::SCALE_MODE_FIT,
            ScaleMode::Tile => DcScaleMode::SCALE_MODE_TILE,
            ScaleMode::Stretch => DcScaleMode::SCALE_MODE_STRETCH,
        }
    }
}

// Ancillary data to help draw a meter to graphically display a value.
// This data is filled in the original Figma design via the DesignCompose
// Dials and Gauges plugin.
//
/// Defines data for rendering meter-like graphical elements.
/// Meters can take various forms (rotation, arc, progress bar, etc.)
/// and their displayed values can be constrained to discrete steps.
#[derive(Debug, Clone, PartialEq)]
pub enum MeterData {
    /// Displays a value by rotating a view between start and end angles.
    /// (e.g., the needle of an analog speedometer).
    Rotation {
        /// Whether this meter type is enabled.
        is_enabled: bool,
        /// The starting angle of rotation in degrees.
        start_angle: f32,
        /// The ending angle of rotation in degrees.
        end_angle: f32,
        /// If true, the value is snapped to discrete steps.
        is_discrete: bool,
        /// The value of each discrete step if `is_discrete` is true.
        discrete_value: f32,
    },

    /// Displays a value by changing the sweep angle of an arc.
    Arc {
        /// Whether this meter type is enabled.
        is_enabled: bool,
        /// The starting angle of the arc in degrees.
        start_angle: f32,
        /// The ending angle of the arc in degrees.
        end_angle: f32,
        /// If true, the value is snapped to discrete steps.
        is_discrete: bool,
        /// The value of each discrete step if `is_discrete` is true.
        discrete_value: f32,
        /// The radius of the corners of the arc.
        corner_radius: f32,
    },

    /// Displays a value as a progress bar.
    /// The bar grows from the view's origin to the specified `end_point`.
    ProgressBar {
        /// Whether this meter type is enabled.
        is_enabled: bool,
        /// If true, the value is snapped to discrete steps.
        is_discrete: bool,
        /// The value of each discrete step if `is_discrete` is true.
        discrete_value: f32,
        /// If true, the progress bar is oriented vertically.
        is_vertical: bool,
        /// The end point of the progress bar.
        end_point: Point,
    },

    /// Displays a value as a moving indicator, typically over a background track.
    ProgressMarker {
        /// Whether this meter type is enabled.
        is_enabled: bool,
        /// If true, the value is snapped to discrete steps.
        is_discrete: bool,
        /// The value of each discrete step if `is_discrete` is true.
        discrete_value: f32,
        /// If true, the marker moves vertically.
        is_vertical: bool,
        /// The starting point of the marker's track.
        start_point: Point,
        /// The ending point of the marker's track.
        end_point: Point,
    },

    /// Displays a value by truncating a vector path from 0% to 100% of its
    /// length.
    ProgressVector {
        /// Whether this meter type is enabled.
        is_enabled: bool,
        /// If true, the value is snapped to discrete steps.
        is_discrete: bool,
        /// The value of each discrete step if `is_discrete` is true.
        discrete_value: f32,
    },
}

impl From<&DcMeterData> for MeterData {
    /// Converts a `dc_bundle::meter_data::MeterData` into a `MeterData`.
    fn from(data: &DcMeterData) -> Self {
        let Some(meter_type) = &data.meter_data_type else {
            panic!("MeterData provided but meter data type not set!");
        };

        match meter_type {
            dc_bundle::meter_data::meter_data::Meter_data_type::RotationData(r) => Self::Rotation {
                is_enabled: r.enabled,
                start_angle: r.start,
                end_angle: r.end,
                is_discrete: r.discrete,
                discrete_value: r.discrete_value,
            },
            dc_bundle::meter_data::meter_data::Meter_data_type::ArcData(a) => Self::Arc {
                is_enabled: a.enabled,
                start_angle: a.start,
                end_angle: a.end,
                is_discrete: a.discrete,
                discrete_value: a.discrete_value,
                corner_radius: a.corner_radius,
            },
            dc_bundle::meter_data::meter_data::Meter_data_type::ProgressBarData(p) => {
                Self::ProgressBar {
                    is_enabled: p.enabled,
                    is_discrete: p.discrete,
                    discrete_value: p.discrete_value,
                    is_vertical: p.vertical,
                    end_point: Point { x: p.end_x, y: p.end_y },
                }
            }
            dc_bundle::meter_data::meter_data::Meter_data_type::ProgressMarkerData(p) => {
                Self::ProgressMarker {
                    is_enabled: p.enabled,
                    is_discrete: p.discrete,
                    discrete_value: p.discrete_value,
                    is_vertical: p.vertical,
                    start_point: Point { x: p.start_x, y: p.start_y },
                    end_point: Point { x: p.end_x, y: p.end_y },
                }
            }
            dc_bundle::meter_data::meter_data::Meter_data_type::ProgressVectorData(p) => {
                Self::ProgressVector {
                    is_enabled: p.enabled,
                    is_discrete: p.discrete,
                    discrete_value: p.discrete_value,
                }
            }
            _ => {
                panic!("MeterData provided, but meter data type is unknown!");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_bundle::background::background::ColorStop as DcColorStop;
    use dc_bundle::color::Color as DcColor;
    use dc_bundle::meter_data::meter_data::Meter_data_type;
    use dc_bundle::variable::color_or_var::ColorOrVarType;
    use dc_bundle::variable::variable_value::Value;
    use dc_bundle::variable::ColorOrVar;

    #[test]
    fn test_apply_binding_text_color() {
        let mut style = Style::default();
        let color = Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }; // Red
        let value = VariableValue { Value: Some(Value::Color(color.into())), ..Default::default() };

        style.apply_binding(BindingTarget::TextColor, &value);

        if let Background::Solid(c) = style.text_color {
            assert_eq!(c, color);
        } else {
            panic!("Expected text_color to be Solid");
        }
    }

    #[test]
    fn test_apply_binding_font_size() {
        let mut style = Style::default();
        let value = VariableValue { Value: Some(Value::Number(24.0)), ..Default::default() };

        style.apply_binding(BindingTarget::FontSize, &value);

        assert_eq!(style.font_size, 24.0);
    }

    #[test]
    fn test_apply_binding_width() {
        let mut style = Style::default();
        let value = VariableValue { Value: Some(Value::Number(100.0)), ..Default::default() };

        style.apply_binding(BindingTarget::Width, &value);

        assert_eq!(style.node_size.width, 100.0);
    }

    #[test]
    fn test_apply_binding_background_color() {
        let mut style = Style::default();
        style.background.push(Background::Solid(Color::BLACK)); // Initial background
        let color = Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 }; // Green
        let value = VariableValue { Value: Some(Value::Color(color.into())), ..Default::default() };

        style.apply_binding(BindingTarget::BackgroundColor(0), &value);

        if let Background::Solid(c) = &style.background[0] {
            assert_eq!(*c, color);
        } else {
            panic!("Expected background[0] to be Solid");
        }
    }

    #[test]
    fn test_apply_binding_invalid_index() {
        let mut style = Style::default();
        // No backgrounds initially
        let value =
            VariableValue { Value: Some(Value::Color(Color::RED.into())), ..Default::default() };

        // Should not panic
        style.apply_binding(BindingTarget::BackgroundColor(0), &value);
        assert!(style.background.is_empty());
    }

    #[test]
    fn test_apply_binding_type_mismatch() {
        let mut style = Style { font_size: 10.0, ..Default::default() };
        let value = VariableValue {
            Value: Some(Value::Color(Color::RED.into())), // Wrong type for FontSize
            ..Default::default()
        };

        // Should not update
        style.apply_binding(BindingTarget::FontSize, &value);
        assert_eq!(style.font_size, 10.0);
    }

    #[test]
    fn test_box_shadow_from_dc() {
        let dc_shadow = DcShadow::BoxShadow {
            shadow_box: Some(Shadow_box::Outset(DcShadow::box_shadow::Shadow {
                blur_radius: 1.0,
                spread_radius: 2.0,
                color: Some(ColorOrVar {
                    ColorOrVarType: Some(ColorOrVarType::Color(DcColor {
                        r: 255,
                        g: 0,
                        b: 0,
                        a: 255,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
                .into(),
                offset_x: 3.0,
                offset_y: 4.0,
                ..Default::default()
            })),
            ..Default::default()
        };
        let box_shadow = BoxShadow::from(&dc_shadow);
        if let BoxShadow::Outset(style) = box_shadow {
            assert_eq!(style.blur_radius, 1.0);
            assert_eq!(style.spread_radius, 2.0);
            assert_eq!(style.color, Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 });
            assert_eq!(style.offset_x, 3.0);
            assert_eq!(style.offset_y, 4.0);
        } else {
            panic!("Wrong shadow type");
        }
    }

    #[test]
    fn test_blend_mode_from_dc() {
        assert_eq!(BlendMode::from(DcBlendMode::BLEND_MODE_NORMAL), BlendMode::Normal);
        assert_eq!(BlendMode::from(DcBlendMode::BLEND_MODE_MULTIPLY), BlendMode::Multiply);
    }

    #[test]
    fn test_overflow_from_dc() {
        assert_eq!(Overflow::from(DcOverflow::OVERFLOW_HIDDEN), Overflow::Hidden);
        assert_eq!(Overflow::from(DcOverflow::OVERFLOW_VISIBLE), Overflow::Visible);
    }

    #[test]
    fn test_background_round_trip() {
        let backgrounds = vec![
            Background::None,
            Background::Clear,
            Background::Solid(Color::RED),
            Background::LinearGradient {
                start_x: 0.0,
                start_y: 0.0,
                end_x: 1.0,
                end_y: 1.0,
                color_stops: vec![
                    ColorStop { position: 0.0, color: Color::BLACK },
                    ColorStop { position: 1.0, color: Color::WHITE },
                ],
            },
            Background::AngularGradient {
                center_x: 0.5,
                center_y: 0.5,
                angle: 90.0,
                scale: 1.0,
                color_stops: vec![],
            },
            Background::RadialGradient {
                center_x: 0.5,
                center_y: 0.5,
                angle: 0.0,
                radius_x: 10.0,
                radius_y: 20.0,
                color_stops: vec![],
            },
            Background::Image {
                key: "test_image".to_string(),
                transform: Some(AffineTransform::identity()),
                scale_mode: ScaleMode::Fill,
                opacity: 0.8,
                res_name: Some("test_res".to_string()),
                render_method: RenderMethod::PixelPerfect,
            },
        ];

        for original_bg in backgrounds {
            if let Background::Image { transform, .. } = &original_bg {
                let dc_bg: DcBackground = (&original_bg).into();
                if let Some(Background_type::Image(dc_image)) = dc_bg.background_type {
                    assert_eq!(dc_image.transform.is_some(), transform.is_some());
                } else {
                    panic!("Incorrect background type after conversion");
                }
                // Full round trip comparison is tricky due to transform: None case
            } else {
                let dc_bg: DcBackground = (&original_bg).into();
                let new_bg = Background::from(&dc_bg);
                assert_eq!(original_bg, new_bg);
            }
        }
    }

    #[test]
    fn test_stroke_round_trip() {
        let original_stroke = Stroke {
            stroke_align: StrokeAlign::Center,
            stroke_weight: StrokeWeight::Uniform(2.0),
            strokes: vec![Background::Solid(Color::BLUE)],
        };
        let dc_stroke: DcStroke = (&original_stroke).into();
        let new_stroke = Stroke::from(&dc_stroke);
        assert_eq!(original_stroke, new_stroke);
    }

    #[test]
    fn test_stroke_align_conversion() {
        assert_eq!(StrokeAlign::from(DcStrokeAlign::STROKE_ALIGN_INSIDE), StrokeAlign::Inside);
        let dc_align: DcStrokeAlign = StrokeAlign::Center.into();
        assert_eq!(dc_align, DcStrokeAlign::STROKE_ALIGN_CENTER);
    }

    #[test]
    fn test_stroke_weight_from_dc() {
        let dc_uniform = DcStrokeWeight {
            stroke_weight_type: Some(Stroke_weight_type::Uniform(5.0)),
            ..Default::default()
        };
        assert_eq!(StrokeWeight::from(&dc_uniform), StrokeWeight::Uniform(5.0));

        let dc_individual = DcStrokeWeight {
            stroke_weight_type: Some(Stroke_weight_type::Individual(Individual {
                top: 1.0,
                right: 2.0,
                bottom: 3.0,
                left: 4.0,
                ..Default::default()
            })),
            ..Default::default()
        };
        assert_eq!(
            StrokeWeight::from(&dc_individual),
            StrokeWeight::Individual { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 }
        );
    }

    #[test]
    fn test_color_round_trip() {
        let original_color = Color { r: 0.1, g: 0.2, b: 0.3, a: 0.4 };
        let dc_color: DcColor = (&original_color).into();
        let new_color = Color::from(&dc_color);
        // Allow for significant floating point inaccuracies, since we are
        // quantizing to an 8 bit value.
        assert!((original_color.r - new_color.r).abs() < 0.002);
        assert!((original_color.g - new_color.g).abs() < 0.002);
        assert!((original_color.b - new_color.b).abs() < 0.002);
        assert!((original_color.a - new_color.a).abs() < 0.002);
    }

    #[test]
    fn test_color_from_tuple() {
        let color = Color::from((0.1, 0.2, 0.3, 0.4));
        assert_eq!(color.r, 0.1);
        assert_eq!(color.g, 0.2);
        assert_eq!(color.b, 0.3);
        assert_eq!(color.a, 0.4);
    }

    #[test]
    fn test_color_as_f32_tuple() {
        let color = Color { r: 0.1, g: 0.2, b: 0.3, a: 0.4 };
        assert_eq!(color.as_f32_tuple(), (0.1, 0.2, 0.3, 0.4));
    }

    #[test]
    fn test_color_stop_round_trip() {
        let original_stop = ColorStop { position: 0.5, color: Color::GREEN };
        let dc_stop: DcColorStop = (&original_stop).into();
        let new_stop = ColorStop::from(&dc_stop);
        assert_eq!(original_stop, new_stop);
    }

    #[test]
    fn test_scale_mode_conversion() {
        assert_eq!(ScaleMode::from(DcScaleMode::SCALE_MODE_FILL), ScaleMode::Fill);
        let dc_mode: DcScaleMode = ScaleMode::Fit.into();
        assert_eq!(dc_mode, DcScaleMode::SCALE_MODE_FIT);
    }

    #[test]
    fn test_meter_data_from_dc() {
        let dc_rotation = DcMeterData {
            meter_data_type: Some(Meter_data_type::RotationData(
                dc_bundle::meter_data::RotationMeterData {
                    enabled: true,
                    start: 10.0,
                    end: 20.0,
                    discrete: true,
                    discrete_value: 5.0,
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        assert_eq!(
            MeterData::from(&dc_rotation),
            MeterData::Rotation {
                is_enabled: true,
                start_angle: 10.0,
                end_angle: 20.0,
                is_discrete: true,
                discrete_value: 5.0
            }
        );
    }
}
