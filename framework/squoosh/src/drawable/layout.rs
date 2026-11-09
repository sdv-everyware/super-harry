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

use dc_bundle::geometry as DcElement;
use dc_bundle::layout_style::LayoutStyle;
use dc_bundle::positioning as DcLayout;
use protobuf::MessageField;

/// Layout settings used for dynamic sizing of items.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// The display type of the element (e.g., Flex, None).
    pub display: Display,
    /// The positioning strategy (Relative or Absolute).
    pub position_type: PositionType,
    /// The layout direction (Inherit, LTR, RTL).
    pub direction: Direction,
    /// The axis of the flex container (Row, Column, etc.).
    pub flex_direction: FlexDirection,
    /// Whether flex items should wrap or not.
    pub flex_wrap: FlexWrap,
    /// How to handle content that overflows the element's box.
    pub overflow: Overflow,
    /// How to align children along the cross axis.
    pub align_items: AlignItems,
    /// How this item aligns itself along the cross axis.
    pub align_self: AlignSelf,
    /// How to align lines of content along the cross axis.
    pub align_content: AlignContent,
    /// How to align children along the main axis.
    pub justify_content: JustifyContent,
    /// The position of the element (Left, Right, Top, Bottom).
    pub position: Rect<Dimension>,
    /// The margin around the element.
    pub margin: Rect<Dimension>,
    /// The padding inside the element.
    pub padding: Rect<Dimension>,
    /// The border width around the element.
    pub border: Rect<Dimension>,
    /// The flex grow factor.
    pub flex_grow: f32,
    /// The flex shrink factor.
    pub flex_shrink: f32,
    /// The initial main size of the flex item.
    pub flex_basis: Dimension,
    /// The size of the element.
    pub size: LayoutSize<Dimension>,
    /// The minimum size of the element.
    pub min_size: LayoutSize<Dimension>,
    /// The maximum size of the element.
    pub max_size: LayoutSize<Dimension>,
    /// The aspect ratio of the element.
    pub aspect_ratio: Option<f32>,
    /// The gap between items in the flex container.
    pub gap: LayoutSize<Dimension>,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            display: Display::Flex,
            position_type: PositionType::Relative,
            direction: Direction::Inherit,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            overflow: Overflow::Visible,
            align_items: AlignItems::Stretch,
            align_self: AlignSelf::Auto,
            align_content: AlignContent::Stretch,
            justify_content: JustifyContent::FlexStart,
            position: Rect::auto(),
            margin: Rect::zero(),
            padding: Rect::zero(),
            border: Rect::zero(),
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::Auto,
            size: LayoutSize::auto(),
            min_size: LayoutSize::auto(),
            max_size: LayoutSize::auto(),
            aspect_ratio: None,
            gap: LayoutSize::zero(),
        }
    }
}

impl From<&LayoutStyle> for Layout {
    fn from(proto: &LayoutStyle) -> Self {
        let mut layout = Layout {
            display: Display::Flex, // Default for Figma/DC
            position_type: proto.position_type.enum_value_or_default().into(),
            direction: Direction::Inherit, // Not in Proto
            flex_direction: proto.flex_direction.enum_value_or_default().into(),
            flex_wrap: FlexWrap::NoWrap, // Not in Proto, implies NoWrap
            overflow: Overflow::Visible, // Handled in Style?
            align_items: proto.align_items.enum_value_or_default().into(),
            align_self: proto.align_self.enum_value_or_default().into(),
            align_content: proto.align_content.enum_value_or_default().into(),
            justify_content: proto.justify_content.enum_value_or_default().into(),
            position: Rect {
                left: (&proto.left).into(),
                right: (&proto.right).into(),
                top: (&proto.top).into(),
                bottom: (&proto.bottom).into(),
            },
            margin: (&proto.margin).into(),
            padding: (&proto.padding).into(),
            border: Rect::zero(), // Border width handled in Stroke?
            flex_grow: proto.flex_grow,
            flex_shrink: proto.flex_shrink,
            flex_basis: (&proto.flex_basis).into(),
            size: LayoutSize { width: (&proto.width).into(), height: (&proto.height).into() },
            min_size: LayoutSize {
                width: (&proto.min_width).into(),
                height: (&proto.min_height).into(),
            },
            max_size: LayoutSize {
                width: (&proto.max_width).into(),
                height: (&proto.max_height).into(),
            },
            aspect_ratio: None,
            gap: LayoutSize {
                width: (&proto.item_spacing).into(), // Gap width/height usually same for item_spacing?
                height: (&proto.item_spacing).into(),
            },
        };

        // Apply bounding box logic:
        // If we have a fixed size, use the bounding box since that takes into
        // account scale and rotation, and disregard min/max sizes.
        if let Some(bbox) = proto.bounding_box.as_ref() {
            if is_points(&proto.width) {
                layout.size.width = Dimension::Points(bbox.width);
                layout.min_size.width = Dimension::Auto;
                layout.max_size.width = Dimension::Auto;
            }
            // Legacy dc_layout applied height fix too, but removing it might fix the vertical shift if height should be Auto.
            if is_points(&proto.height) {
                layout.size.height = Dimension::Points(bbox.height);
                layout.min_size.height = Dimension::Auto;
                layout.max_size.height = Dimension::Auto;
            }
        }

        layout
    }
}

fn is_points(dim: &MessageField<DcElement::DimensionProto>) -> bool {
    if let Some(d) = dim.as_ref() {
        matches!(d.Dimension, Some(DcElement::dimension_proto::Dimension::Points(_)))
    } else {
        false
    }
}

/// A rectangle defined by left, right, top, and bottom values.
#[derive(Debug, Clone, PartialEq)]
pub struct Rect<T> {
    /// The value for the left edge.
    pub left: T,
    /// The value for the right edge.
    pub right: T,
    /// The value for the top edge.
    pub top: T,
    /// The value for the bottom edge.
    pub bottom: T,
}

impl<T> Rect<T> {
    /// Creates a new Rect with the specified values.
    pub fn new(left: T, right: T, top: T, bottom: T) -> Self {
        Self { left, right, top, bottom }
    }
}

impl Rect<Dimension> {
    /// Returns a Rect with all dimensions set to zero points.
    pub fn zero() -> Self {
        Self {
            left: Dimension::Points(0.0),
            right: Dimension::Points(0.0),
            top: Dimension::Points(0.0),
            bottom: Dimension::Points(0.0),
        }
    }
    /// Returns a Rect with all dimensions set to Auto.
    pub fn auto() -> Self {
        Self {
            left: Dimension::Auto,
            right: Dimension::Auto,
            top: Dimension::Auto,
            bottom: Dimension::Auto,
        }
    }
}

impl From<&MessageField<DcElement::DimensionRect>> for Rect<Dimension> {
    fn from(proto: &MessageField<DcElement::DimensionRect>) -> Self {
        if let Some(rect) = proto.as_ref() {
            Rect {
                left: (&rect.start).into(),
                right: (&rect.end).into(),
                top: (&rect.top).into(),
                bottom: (&rect.bottom).into(),
            }
        } else {
            Rect::zero()
        }
    }
}

/// A 2D size defined by width and height.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSize<T> {
    /// The width value.
    pub width: T,
    /// The height value.
    pub height: T,
}

impl LayoutSize<Dimension> {
    /// Returns a LayoutSize with width and height set to Auto.
    pub fn auto() -> Self {
        Self { width: Dimension::Auto, height: Dimension::Auto }
    }
    /// Returns a LayoutSize with width and height set to zero points.
    pub fn zero() -> Self {
        Self { width: Dimension::Points(0.0), height: Dimension::Points(0.0) }
    }
}

/// A single dimension setting as part of a Layout.
#[derive(Debug, Copy, Clone, PartialEq, PartialOrd)]
pub enum Dimension {
    /// The dimension is not defined.
    Undefined,
    /// The dimension is calculated automatically.
    Auto,
    /// The dimension is a specific number of points.
    Points(f32),
    /// The dimension is a percentage of the parent's size.
    Percent(f32),
}

impl From<&MessageField<DcElement::DimensionProto>> for Dimension {
    fn from(proto: &MessageField<DcElement::DimensionProto>) -> Self {
        if let Some(proto) = proto.as_ref() {
            Self::from(proto)
        } else {
            Self::Undefined
        }
    }
}

impl From<&DcElement::DimensionProto> for Dimension {
    fn from(proto: &DcElement::DimensionProto) -> Self {
        if let Some(dimension) = &proto.Dimension {
            match dimension {
                DcElement::dimension_proto::Dimension::Undefined(_) => Dimension::Undefined,
                DcElement::dimension_proto::Dimension::Auto(_) => Dimension::Auto,
                DcElement::dimension_proto::Dimension::Points(p) => Dimension::Points(*p),
                DcElement::dimension_proto::Dimension::Percent(p) => Dimension::Percent(*p),
                &_ => Dimension::Undefined,
            }
        } else {
            Dimension::Undefined
        }
    }
}

// Conversion for ItemSpacing (which acts as Gap)
impl From<&MessageField<DcLayout::ItemSpacing>> for Dimension {
    fn from(proto: &MessageField<DcLayout::ItemSpacing>) -> Self {
        if let Some(item_spacing) = proto.as_ref() {
            if let Some(item_spacing_type) = &item_spacing.ItemSpacingType {
                match item_spacing_type {
                    DcLayout::item_spacing::ItemSpacingType::Fixed(s) => {
                        Dimension::Points(*s as f32)
                    }
                    DcLayout::item_spacing::ItemSpacingType::Auto(_) => Dimension::Auto,
                    _ => Dimension::Undefined,
                }
            } else {
                Dimension::Undefined
            }
        } else {
            Dimension::Points(0.0)
        }
    }
}

// Enums

/// Defines how the element should be displayed.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Display {
    /// The element is displayed as a flex container.
    Flex,
    /// The element is not displayed.
    None,
}

/// Defines how the element is positioned within its parent.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum PositionType {
    /// The element is positioned relative to its normal flow.
    Relative,
    /// The element is positioned absolutely relative to its nearest positioned ancestor.
    Absolute,
}

impl From<DcLayout::PositionType> for PositionType {
    fn from(val: DcLayout::PositionType) -> Self {
        match val {
            DcLayout::PositionType::POSITION_TYPE_RELATIVE => PositionType::Relative,
            DcLayout::PositionType::POSITION_TYPE_ABSOLUTE => PositionType::Absolute,
            DcLayout::PositionType::POSITION_TYPE_UNSPECIFIED => PositionType::Relative,
        }
    }
}

/// Defines the layout direction for text and flex items.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Direction {
    /// Inherit the direction from the parent.
    Inherit,
    /// Left-to-right direction.
    LTR,
    /// Right-to-left direction.
    RTL,
}

/// Defines the direction of the main axis.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum FlexDirection {
    /// Items are placed in a row (left to right).
    Row,
    /// Items are placed in a column (top to bottom).
    Column,
    /// Items are placed in a row in reverse order (right to left).
    RowReverse,
    /// Items are placed in a column in reverse order (bottom to top).
    ColumnReverse,
}

impl From<DcLayout::FlexDirection> for FlexDirection {
    fn from(val: DcLayout::FlexDirection) -> Self {
        match val {
            DcLayout::FlexDirection::FLEX_DIRECTION_ROW => FlexDirection::Row,
            DcLayout::FlexDirection::FLEX_DIRECTION_COLUMN => FlexDirection::Column,
            DcLayout::FlexDirection::FLEX_DIRECTION_ROW_REVERSE => FlexDirection::RowReverse,
            DcLayout::FlexDirection::FLEX_DIRECTION_COLUMN_REVERSE => FlexDirection::ColumnReverse,
            DcLayout::FlexDirection::FLEX_DIRECTION_NONE => FlexDirection::Row, // Default
            DcLayout::FlexDirection::FLEX_DIRECTION_UNSPECIFIED => FlexDirection::Row,
        }
    }
}

/// Defines whether flex items are forced onto one line or can wrap onto multiple lines.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum FlexWrap {
    /// Items are forced onto one line.
    NoWrap,
    /// Items are allowed to wrap onto multiple lines.
    Wrap,
    /// Items are allowed to wrap onto multiple lines in reverse order.
    WrapReverse,
}

/// Defines how content that overflows the element's box is handled.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Overflow {
    /// Content is not clipped and may be rendered outside the element's box.
    Visible,
    /// Content is clipped and the rest of the content is hidden.
    Hidden,
    /// Content is clipped and a scrollbar is added to see the rest of the content.
    Scroll,
}

/// Defines how flex items are aligned along the cross axis of the current line.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum AlignItems {
    /// Items are aligned to the start of the cross axis.
    FlexStart,
    /// Items are aligned to the end of the cross axis.
    FlexEnd,
    /// Items are centered along the cross axis.
    Center,
    /// Items are aligned such that their baselines align.
    Baseline,
    /// Items are stretched to fill the container.
    Stretch,
}

impl From<DcLayout::AlignItems> for AlignItems {
    fn from(val: DcLayout::AlignItems) -> Self {
        match val {
            DcLayout::AlignItems::ALIGN_ITEMS_FLEX_START => AlignItems::FlexStart,
            DcLayout::AlignItems::ALIGN_ITEMS_FLEX_END => AlignItems::FlexEnd,
            DcLayout::AlignItems::ALIGN_ITEMS_CENTER => AlignItems::Center,
            DcLayout::AlignItems::ALIGN_ITEMS_BASELINE => AlignItems::Baseline,
            DcLayout::AlignItems::ALIGN_ITEMS_STRETCH => AlignItems::Stretch,
            DcLayout::AlignItems::ALIGN_ITEMS_UNSPECIFIED => AlignItems::FlexStart,
        }
    }
}

/// Defines how a single flex item is aligned along the cross axis, overriding `align_items`.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum AlignSelf {
    /// Inherits the alignment from the parent's `align_items`.
    Auto,
    /// The item is aligned to the start of the cross axis.
    FlexStart,
    /// The item is aligned to the end of the cross axis.
    FlexEnd,
    /// The item is centered along the cross axis.
    Center,
    /// The item is aligned such that its baseline aligns with other baseline-aligned items.
    Baseline,
    /// The item is stretched to fill the container.
    Stretch,
}

impl From<DcLayout::AlignSelf> for AlignSelf {
    fn from(val: DcLayout::AlignSelf) -> Self {
        match val {
            DcLayout::AlignSelf::ALIGN_SELF_AUTO => AlignSelf::Auto,
            DcLayout::AlignSelf::ALIGN_SELF_FLEX_START => AlignSelf::FlexStart,
            DcLayout::AlignSelf::ALIGN_SELF_FLEX_END => AlignSelf::FlexEnd,
            DcLayout::AlignSelf::ALIGN_SELF_CENTER => AlignSelf::Center,
            DcLayout::AlignSelf::ALIGN_SELF_BASELINE => AlignSelf::Baseline,
            DcLayout::AlignSelf::ALIGN_SELF_STRETCH => AlignSelf::Stretch,
            DcLayout::AlignSelf::ALIGN_SELF_UNSPECIFIED => AlignSelf::Auto,
        }
    }
}

/// Defines how lines of content are aligned along the cross axis.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum AlignContent {
    /// Lines are packed to the start of the container.
    FlexStart,
    /// Lines are packed to the end of the container.
    FlexEnd,
    /// Lines are packed to the center of the container.
    Center,
    /// Lines are stretched to take up the remaining space.
    Stretch,
    /// Lines are evenly distributed; the first line is at the start and the last line is at the end.
    SpaceBetween,
    /// Lines are evenly distributed with equal space around them.
    SpaceAround,
}

impl From<DcLayout::AlignContent> for AlignContent {
    fn from(val: DcLayout::AlignContent) -> Self {
        match val {
            DcLayout::AlignContent::ALIGN_CONTENT_FLEX_START => AlignContent::FlexStart,
            DcLayout::AlignContent::ALIGN_CONTENT_FLEX_END => AlignContent::FlexEnd,
            DcLayout::AlignContent::ALIGN_CONTENT_CENTER => AlignContent::Center,
            DcLayout::AlignContent::ALIGN_CONTENT_STRETCH => AlignContent::Stretch,
            DcLayout::AlignContent::ALIGN_CONTENT_SPACE_BETWEEN => AlignContent::SpaceBetween,
            DcLayout::AlignContent::ALIGN_CONTENT_SPACE_AROUND => AlignContent::SpaceAround,
            DcLayout::AlignContent::ALIGN_CONTENT_UNSPECIFIED => AlignContent::FlexStart,
        }
    }
}

/// Defines how flex items are aligned along the main axis.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum JustifyContent {
    /// Items are packed toward the start of the flex-direction.
    FlexStart,
    /// Items are packed toward the end of the flex-direction.
    FlexEnd,
    /// Items are centered along the line.
    Center,
    /// Items are evenly distributed; the first item is on the start line, the last item on the end line.
    SpaceBetween,
    /// Items are evenly distributed with equal space around them.
    SpaceAround,
    /// Items are distributed so that the spacing between any two items (and the space to the edges) is equal.
    SpaceEvenly,
}

impl From<DcLayout::JustifyContent> for JustifyContent {
    fn from(val: DcLayout::JustifyContent) -> Self {
        match val {
            DcLayout::JustifyContent::JUSTIFY_CONTENT_FLEX_START => JustifyContent::FlexStart,
            DcLayout::JustifyContent::JUSTIFY_CONTENT_FLEX_END => JustifyContent::FlexEnd,
            DcLayout::JustifyContent::JUSTIFY_CONTENT_CENTER => JustifyContent::Center,
            DcLayout::JustifyContent::JUSTIFY_CONTENT_SPACE_BETWEEN => JustifyContent::SpaceBetween,
            DcLayout::JustifyContent::JUSTIFY_CONTENT_SPACE_AROUND => JustifyContent::SpaceAround,
            DcLayout::JustifyContent::JUSTIFY_CONTENT_SPACE_EVENLY => JustifyContent::SpaceEvenly,
            DcLayout::JustifyContent::JUSTIFY_CONTENT_UNSPECIFIED => JustifyContent::FlexStart,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_bundle::geometry::dimension_proto::Dimension as DcDimensionType;
    use protobuf::MessageField;

    #[test]
    fn test_layout_default() {
        let layout = Layout::default();
        assert_eq!(layout.size.width, Dimension::Auto);
        assert_eq!(layout.size.height, Dimension::Auto);
        assert_eq!(layout.max_size.width, Dimension::Auto);
        assert_eq!(layout.max_size.height, Dimension::Auto);
    }

    #[test]
    fn test_layout_from_dc_layout_style() {
        let dc_layout_style = LayoutStyle {
            width: MessageField::some(DcElement::DimensionProto {
                Dimension: Some(DcDimensionType::Points(10.0)),
                ..Default::default()
            }),
            height: MessageField::some(DcElement::DimensionProto {
                Dimension: Some(DcDimensionType::Percent(50.0)),
                ..Default::default()
            }),
            max_width: MessageField::some(DcElement::DimensionProto {
                Dimension: Some(DcDimensionType::Auto(().into())),
                ..Default::default()
            }),
            max_height: MessageField::some(DcElement::DimensionProto {
                Dimension: Some(DcDimensionType::Undefined(().into())),
                ..Default::default()
            }),
            ..Default::default()
        };
        let layout = Layout::from(&dc_layout_style);
        assert_eq!(layout.size.width, Dimension::Points(10.0));
        assert_eq!(layout.size.height, Dimension::Percent(50.0));
        assert_eq!(layout.max_size.width, Dimension::Auto);
        assert_eq!(layout.max_size.height, Dimension::Undefined);
    }

    #[test]
    fn test_dimension_from_dc_dimension_proto() {
        let dc_dim_points = DcElement::DimensionProto {
            Dimension: Some(DcDimensionType::Points(20.0)),
            ..Default::default()
        };
        assert_eq!(Dimension::from(&dc_dim_points), Dimension::Points(20.0));

        let dc_dim_percent = DcElement::DimensionProto {
            Dimension: Some(DcDimensionType::Percent(75.0)),
            ..Default::default()
        };
        assert_eq!(Dimension::from(&dc_dim_percent), Dimension::Percent(75.0));

        let dc_dim_auto = DcElement::DimensionProto {
            Dimension: Some(DcDimensionType::Auto(().into())),
            ..Default::default()
        };
        assert_eq!(Dimension::from(&dc_dim_auto), Dimension::Auto);

        let dc_dim_undefined = DcElement::DimensionProto {
            Dimension: Some(DcDimensionType::Undefined(().into())),
            ..Default::default()
        };
        assert_eq!(Dimension::from(&dc_dim_undefined), Dimension::Undefined);

        let dc_dim_none: MessageField<DcElement::DimensionProto> = MessageField::none();
        assert_eq!(Dimension::from(&dc_dim_none), Dimension::Undefined);
    }
}
