// Copyright (C) 2025 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use super::bounds::Size;
use super::layout::{
    AlignContent, AlignItems, AlignSelf, Dimension, Direction, Display, FlexDirection, FlexWrap,
    JustifyContent, PositionType,
};
use super::style::{Background, BoxShadow, MeterData, Overflow as StyleOverflow, Shader, Stroke};
use super::text::{
    FontStyle, LineHeight, TextAlign, TextAlignVertical, TextDecoration, TextOverflow, TextShadow,
};
use super::transform::Transform;
use dc_bundle::layout_style::LayoutStyle;
use dc_bundle::node_style::NodeStyle;
use dc_bundle::view_style::ViewStyle;
use protobuf::EnumOrUnknown;

/// A struct that mirrors `Layout` but with all fields optional.
/// Used to represent sparse overrides where only specific fields should be updated.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutOverride {
    /// The type of display for the layout, e.g., flex or none.
    pub display: Option<Display>,
    /// The positioning strategy for an element, e.g., absolute or relative.
    pub position_type: Option<PositionType>,
    /// The primary direction in which flex items are laid out.
    pub direction: Option<Direction>,
    /// The direction of the main axis for flex items.
    pub flex_direction: Option<FlexDirection>,
    /// Whether flex items are forced onto a single line or can wrap onto multiple lines.
    pub flex_wrap: Option<FlexWrap>,
    /// How flex items are aligned along the cross axis.
    pub align_items: Option<AlignItems>,
    /// How a single flex item is aligned along the cross axis, overriding the container's `align_items`.
    pub align_self: Option<AlignSelf>,
    /// How flex lines are aligned when there is extra space in the cross axis.
    pub align_content: Option<AlignContent>,
    /// How flex items are distributed along the main axis.
    pub justify_content: Option<JustifyContent>,

    /// The left position of the element.
    pub position_left: Option<Dimension>,
    /// The right position of the element.
    pub position_right: Option<Dimension>,
    /// The top position of the element.
    pub position_top: Option<Dimension>,
    /// The bottom position of the element.
    pub position_bottom: Option<Dimension>,

    /// The margin on the left side of the element.
    pub margin_left: Option<Dimension>,
    /// The margin on the right side of the element.
    pub margin_right: Option<Dimension>,
    /// The margin on the top side of the element.
    pub margin_top: Option<Dimension>,
    /// The margin on the bottom side of the element.
    pub margin_bottom: Option<Dimension>,

    /// The padding on the left side of the element.
    pub padding_left: Option<Dimension>,
    /// The padding on the right side of the element.
    pub padding_right: Option<Dimension>,
    /// The padding on the top side of the element.
    pub padding_top: Option<Dimension>,
    /// The padding on the bottom side of the element.
    pub padding_bottom: Option<Dimension>,

    /// The border width on the left side of the element.
    pub border_left: Option<Dimension>,
    /// The border width on the right side of the element.
    pub border_right: Option<Dimension>,
    /// The border width on the top side of the element.
    pub border_top: Option<Dimension>,
    /// The border width on the bottom side of the element.
    pub border_bottom: Option<Dimension>,

    /// The flex grow factor of the element.
    pub flex_grow: Option<f32>,
    /// The flex shrink factor of the element.
    pub flex_shrink: Option<f32>,
    /// The flex basis of the element.
    pub flex_basis: Option<Dimension>,

    // Flattened Sizes
    /// The width of the element.
    pub width: Option<Dimension>,
    /// The height of the element.
    pub height: Option<Dimension>,

    /// The minimum width of the element.
    pub min_width: Option<Dimension>,
    /// The minimum height of the element.
    pub min_height: Option<Dimension>,

    /// The maximum width of the element.
    pub max_width: Option<Dimension>,
    /// The maximum height of the element.
    pub max_height: Option<Dimension>,

    /// The aspect ratio of the element.
    pub aspect_ratio: Option<f32>,

    /// The gap between flex items along the main axis.
    pub gap_width: Option<Dimension>,
    /// The gap between flex items along the cross axis.
    pub gap_height: Option<Dimension>,
}

/// A struct that mirrors `Style` but with all fields optional.
/// Used to represent sparse overrides where only specific fields should be updated.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleOverride {
    /// The text color.
    pub text_color: Option<Background>,
    /// The font size.
    pub font_size: Option<f32>,
    /// The font family.
    pub font_family: Option<String>,
    /// The font weight.
    pub font_weight: Option<f32>,
    /// The font style.
    pub font_style: Option<FontStyle>,
    /// The letter spacing.
    pub letter_spacing: Option<f32>,
    /// The background fills.
    pub background: Option<Vec<Background>>,
    /// The box shadows.
    pub box_shadow: Option<Vec<BoxShadow>>,
    /// The stroke properties.
    pub stroke: Option<Stroke>,
    /// The opacity of the element.
    pub opacity: Option<f32>,
    /// The transform matrix for the element.
    pub transform: Option<Transform>,
    /// The relative transform matrix for the element.
    pub relative_transform: Option<Transform>,
    /// The horizontal text alignment.
    pub text_align: Option<TextAlign>,
    /// The vertical text alignment.
    pub text_align_vertical: Option<TextAlignVertical>,
    /// The text decoration, e.g., underline or line-through.
    pub text_decoration: Option<TextDecoration>,
    /// How overflowing text is displayed.
    pub text_overflow: Option<TextOverflow>,
    /// The text shadow properties.
    pub text_shadow: Option<TextShadow>,
    /// The size of the node.
    pub node_size: Option<Size>,
    /// The line height.
    pub line_height: Option<LineHeight>,
    /// The maximum number of lines.
    pub line_count: Option<usize>,
    /// The blend mode.
    pub blend_mode: Option<super::style::BlendMode>,
    /// How content overflows within the style.
    pub overflow: Option<StyleOverflow>,
    /// The meter data.
    pub meter_data: Option<MeterData>,
    /// The layout override properties.
    pub layout: Option<LayoutOverride>,
    /// The shader to apply to the element.
    pub shader: Option<Shader>,
}

impl From<&LayoutStyle> for LayoutOverride {
    fn from(proto: &LayoutStyle) -> Self {
        // Helper to convert individual dimensions
        let convert_dim = |d: &protobuf::MessageField<dc_bundle::geometry::DimensionProto>| {
            if d.is_some() {
                let dim: Dimension = d.into();
                if dim == Dimension::Undefined {
                    None
                } else {
                    Some(dim)
                }
            } else {
                None
            }
        };

        // Helper that takes a Dimension and filters Undefined
        let filter_undefined_dim = |dim: Dimension| {
            if dim == Dimension::Undefined {
                None
            } else {
                Some(dim)
            }
        };

        // Helper for DimensionRect (margin/padding)
        let convert_rect_field =
            |rect: &protobuf::MessageField<dc_bundle::geometry::DimensionRect>,
             field_selector: fn(
                &dc_bundle::geometry::DimensionRect,
            )
                -> &protobuf::MessageField<dc_bundle::geometry::DimensionProto>| {
                if let Some(r) = rect.as_ref() {
                    convert_dim(field_selector(r))
                } else {
                    None
                }
            };

        Self {
            display: None,
            position_type: enum_to_option(proto.position_type),
            direction: None,
            flex_direction: filter_default_enum(proto.flex_direction, FlexDirection::Row),
            flex_wrap: None,
            align_items: filter_default_enum(proto.align_items, AlignItems::Stretch),
            align_self: filter_default_enum(proto.align_self, AlignSelf::Auto),
            align_content: filter_default_enum(proto.align_content, AlignContent::Stretch),
            justify_content: filter_default_enum(proto.justify_content, JustifyContent::FlexStart),

            position_left: convert_dim(&proto.left),
            position_right: convert_dim(&proto.right),
            position_top: convert_dim(&proto.top),
            position_bottom: convert_dim(&proto.bottom),

            margin_left: convert_rect_field(&proto.margin, |r| &r.start),
            margin_right: convert_rect_field(&proto.margin, |r| &r.end),
            margin_top: convert_rect_field(&proto.margin, |r| &r.top),
            margin_bottom: convert_rect_field(&proto.margin, |r| &r.bottom),

            padding_left: convert_rect_field(&proto.padding, |r| &r.start),
            padding_right: convert_rect_field(&proto.padding, |r| &r.end),
            padding_top: convert_rect_field(&proto.padding, |r| &r.top),
            padding_bottom: convert_rect_field(&proto.padding, |r| &r.bottom),

            border_left: None, // Border width handled in Stroke usually? Layout::from uses 0.
            border_right: None,
            border_top: None,
            border_bottom: None,

            flex_grow: if proto.flex_grow != 0.0 { Some(proto.flex_grow) } else { None },
            flex_shrink: if proto.flex_shrink != 1.0 { Some(proto.flex_shrink) } else { None },
            flex_basis: convert_dim(&proto.flex_basis),

            width: convert_dim(&proto.width),
            height: convert_dim(&proto.height),

            min_width: convert_dim(&proto.min_width),
            min_height: convert_dim(&proto.min_height),

            max_width: convert_dim(&proto.max_width),
            max_height: convert_dim(&proto.max_height),

            aspect_ratio: None,

            gap_width: if proto.item_spacing.is_some() {
                filter_undefined_dim((&proto.item_spacing).into())
            } else {
                None
            },
            gap_height: if proto.item_spacing.is_some() {
                filter_undefined_dim((&proto.item_spacing).into())
            } else {
                None
            },
        }
    }
}

// Helper to convert EnumOrUnknown to Option, filtering out UNSPECIFIED
fn enum_to_option<E, T>(val: EnumOrUnknown<E>) -> Option<T>
where
    E: protobuf::Enum,
    T: From<E>,
{
    if let Ok(enum_val) = val.enum_value() {
        // We assume 0 is Unspecified. This is standard DC practice.
        if enum_val.value() == 0 {
            None
        } else {
            Some(enum_val.into())
        }
    } else {
        None
    }
}

// Helper to convert EnumOrUnknown to Option, filtering out UNSPECIFIED and a specific default
fn filter_default_enum<E, T>(val: EnumOrUnknown<E>, default: T) -> Option<T>
where
    E: protobuf::Enum,
    T: From<E> + PartialEq,
{
    if let Ok(enum_val) = val.enum_value() {
        if enum_val.value() == 0 {
            None
        } else {
            let converted: T = enum_val.into();
            if converted == default {
                None
            } else {
                Some(converted)
            }
        }
    } else {
        None
    }
}

fn convert_node_size(
    proto_size: &protobuf::MessageField<dc_bundle::geometry::Size>,
) -> Option<Size> {
    if let Some(ns) = proto_size.as_ref() {
        let s: Size = ns.into();
        // Filter out 0x0 size, treating it as unset for overrides
        if s.width == 0.0 && s.height == 0.0 {
            None
        } else {
            Some(s)
        }
    } else {
        None
    }
}

impl From<&NodeStyle> for StyleOverride {
    fn from(proto: &NodeStyle) -> Self {
        Self {
            text_color: proto.font_color.as_ref().map(Into::into),
            font_size: proto.font_size.as_ref().map(super::drawable::get_num_or_die), // get_num_or_die returns f32
            font_family: proto.font_family.clone(),
            font_weight: proto
                .font_weight
                .as_ref()
                .and_then(|w| w.weight.as_ref())
                .map(super::drawable::get_num_or_die),
            font_style: enum_to_option(proto.font_style),
            letter_spacing: proto.letter_spacing,
            background: if !proto.backgrounds.is_empty() {
                Some(proto.backgrounds.iter().map(Into::into).collect())
            } else {
                None
            },
            box_shadow: if !proto.box_shadows.is_empty() {
                Some(proto.box_shadows.iter().map(Into::into).collect())
            } else {
                None
            },
            stroke: proto.stroke.as_ref().map(Into::into),
            opacity: proto.opacity,
            transform: proto.transform.as_ref().map(Into::into),
            relative_transform: proto.relative_transform.as_ref().map(Into::into),
            text_align: enum_to_option(proto.text_align),
            text_align_vertical: enum_to_option(proto.text_align_vertical),
            text_decoration: enum_to_option(proto.text_decoration),
            text_overflow: enum_to_option(proto.text_overflow),
            text_shadow: proto.text_shadow.as_ref().map(Into::into),
            node_size: convert_node_size(&proto.node_size),
            line_height: proto.line_height.as_ref().map(Into::into),
            line_count: proto.line_count.map(|x| x as usize),
            blend_mode: enum_to_option(proto.blend_mode),
            overflow: filter_default_enum(proto.overflow, StyleOverflow::Visible),
            meter_data: proto.meter_data.as_ref().map(Into::into),
            layout: None, // Layout is handled separately in ViewStyle
            shader: proto.shader_data.as_ref().map(Into::into),
        }
    }
}

impl From<&ViewStyle> for StyleOverride {
    fn from(view_style: &ViewStyle) -> Self {
        let mut style = if let Some(node_style) = view_style.node_style.as_ref() {
            StyleOverride::from(node_style)
        } else {
            StyleOverride::default()
        };

        if let Some(layout_style) = view_style.layout_style.as_ref() {
            style.layout = Some(LayoutOverride::from(layout_style));
        }

        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawable::style::Overflow as StyleOverflow;
    use dc_bundle::node_style::NodeStyle;
    use protobuf::EnumOrUnknown;

    #[test]
    fn test_style_override_overflow_filtering() {
        let mut proto = NodeStyle::new();
        // OVERFLOW_VISIBLE is 1.
        proto.overflow = EnumOrUnknown::from_i32(1);

        let ov = StyleOverride::from(&proto);
        assert_eq!(ov.overflow, None, "Visible should be filtered out as it is the default");

        proto.overflow = EnumOrUnknown::from_i32(2); // HIDDEN
        let ov = StyleOverride::from(&proto);
        assert_eq!(ov.overflow, Some(StyleOverflow::Hidden));
    }
}
