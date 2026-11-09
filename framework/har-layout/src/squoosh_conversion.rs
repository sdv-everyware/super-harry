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

use crate::into_taffy::IntoTaffy;
use squoosh::drawable::layout::{
    AlignContent, AlignItems, AlignSelf, Dimension, Display, FlexDirection, FlexWrap,
    JustifyContent, Layout, Overflow as SquooshOverflow, PositionType,
};
use taffy::geometry::{Point, Rect, Size};
use taffy::prelude::{
    AlignContent as TaffyAlignContent, AlignItems as TaffyAlignItems, Display as TaffyDisplay,
    FlexDirection as TaffyFlexDirection, FlexWrap as TaffyFlexWrap,
    JustifyContent as TaffyJustifyContent, LengthPercentage, LengthPercentageAuto,
    Position as TaffyPosition, Style as TaffyStyle,
};
use taffy::style::{Dimension as TaffyDimension, Overflow};

// Implement IntoTaffy instead of From due to orphan rules
impl IntoTaffy<TaffyStyle> for &Layout {
    fn into_taffy(self) -> TaffyStyle {
        TaffyStyle {
            display: self.display.into_taffy(),
            position: self.position_type.into_taffy(),
            flex_direction: self.flex_direction.into_taffy(),
            flex_wrap: self.flex_wrap.into_taffy(),
            overflow: Point { x: self.overflow.into_taffy(), y: self.overflow.into_taffy() },
            align_items: Some(self.align_items.into_taffy()),
            align_self: self.align_self.into_taffy(),
            align_content: Some(self.align_content.into_taffy()),
            justify_content: Some(self.justify_content.into_taffy()),
            inset: Rect {
                left: (&self.position.left).into_taffy(),
                right: (&self.position.right).into_taffy(),
                top: (&self.position.top).into_taffy(),
                bottom: (&self.position.bottom).into_taffy(),
            },
            margin: Rect {
                left: (&self.margin.left).into_taffy(),
                right: (&self.margin.right).into_taffy(),
                top: (&self.margin.top).into_taffy(),
                bottom: (&self.margin.bottom).into_taffy(),
            },
            padding: Rect {
                left: (&self.padding.left).into_taffy(),
                right: (&self.padding.right).into_taffy(),
                top: (&self.padding.top).into_taffy(),
                bottom: (&self.padding.bottom).into_taffy(),
            },
            border: Rect {
                left: (&self.border.left).into_taffy(),
                right: (&self.border.right).into_taffy(),
                top: (&self.border.top).into_taffy(),
                bottom: (&self.border.bottom).into_taffy(),
            },
            flex_grow: self.flex_grow,
            flex_shrink: self.flex_shrink,
            flex_basis: (&self.flex_basis).into_taffy(),
            size: Size {
                width: (&self.size.width).into_taffy(),
                height: (&self.size.height).into_taffy(),
            },
            min_size: Size {
                width: (&self.min_size.width).into_taffy(),
                height: (&self.min_size.height).into_taffy(),
            },
            max_size: Size {
                width: (&self.max_size.width).into_taffy(),
                height: (&self.max_size.height).into_taffy(),
            },
            gap: Size {
                width: (&self.gap.width).into_taffy(),
                height: (&self.gap.height).into_taffy(),
            },
            aspect_ratio: self.aspect_ratio,
            ..Default::default()
        }
    }
}

impl IntoTaffy<TaffyDisplay> for Display {
    fn into_taffy(self) -> TaffyDisplay {
        match self {
            Display::Flex => TaffyDisplay::Flex,
            Display::None => TaffyDisplay::None,
        }
    }
}

impl IntoTaffy<TaffyPosition> for PositionType {
    fn into_taffy(self) -> TaffyPosition {
        match self {
            PositionType::Relative => TaffyPosition::Relative,
            PositionType::Absolute => TaffyPosition::Absolute,
        }
    }
}

impl IntoTaffy<TaffyFlexDirection> for FlexDirection {
    fn into_taffy(self) -> TaffyFlexDirection {
        match self {
            FlexDirection::Row => TaffyFlexDirection::Row,
            FlexDirection::Column => TaffyFlexDirection::Column,
            FlexDirection::RowReverse => TaffyFlexDirection::RowReverse,
            FlexDirection::ColumnReverse => TaffyFlexDirection::ColumnReverse,
        }
    }
}

impl IntoTaffy<TaffyFlexWrap> for FlexWrap {
    fn into_taffy(self) -> TaffyFlexWrap {
        match self {
            FlexWrap::NoWrap => TaffyFlexWrap::NoWrap,
            FlexWrap::Wrap => TaffyFlexWrap::Wrap,
            FlexWrap::WrapReverse => TaffyFlexWrap::WrapReverse,
        }
    }
}

impl IntoTaffy<Overflow> for SquooshOverflow {
    fn into_taffy(self) -> Overflow {
        match self {
            SquooshOverflow::Visible => Overflow::Visible,
            SquooshOverflow::Hidden => Overflow::Hidden,
            SquooshOverflow::Scroll => Overflow::Scroll,
        }
    }
}

impl IntoTaffy<TaffyAlignItems> for AlignItems {
    fn into_taffy(self) -> TaffyAlignItems {
        match self {
            AlignItems::FlexStart => TaffyAlignItems::FlexStart,
            AlignItems::FlexEnd => TaffyAlignItems::FlexEnd,
            AlignItems::Center => TaffyAlignItems::Center,
            AlignItems::Baseline => TaffyAlignItems::Baseline,
            AlignItems::Stretch => TaffyAlignItems::Stretch,
        }
    }
}

impl IntoTaffy<Option<TaffyAlignItems>> for AlignSelf {
    fn into_taffy(self) -> Option<TaffyAlignItems> {
        match self {
            AlignSelf::Auto => None,
            AlignSelf::FlexStart => Some(TaffyAlignItems::FlexStart),
            AlignSelf::FlexEnd => Some(TaffyAlignItems::FlexEnd),
            AlignSelf::Center => Some(TaffyAlignItems::Center),
            AlignSelf::Baseline => Some(TaffyAlignItems::Baseline),
            AlignSelf::Stretch => Some(TaffyAlignItems::Stretch),
        }
    }
}

impl IntoTaffy<TaffyAlignContent> for AlignContent {
    fn into_taffy(self) -> TaffyAlignContent {
        match self {
            AlignContent::FlexStart => TaffyAlignContent::FlexStart,
            AlignContent::FlexEnd => TaffyAlignContent::FlexEnd,
            AlignContent::Center => TaffyAlignContent::Center,
            AlignContent::Stretch => TaffyAlignContent::Stretch,
            AlignContent::SpaceBetween => TaffyAlignContent::SpaceBetween,
            AlignContent::SpaceAround => TaffyAlignContent::SpaceAround,
        }
    }
}

impl IntoTaffy<TaffyJustifyContent> for JustifyContent {
    fn into_taffy(self) -> TaffyJustifyContent {
        match self {
            JustifyContent::FlexStart => TaffyJustifyContent::FlexStart,
            JustifyContent::FlexEnd => TaffyJustifyContent::FlexEnd,
            JustifyContent::Center => TaffyJustifyContent::Center,
            JustifyContent::SpaceBetween => TaffyJustifyContent::SpaceBetween,
            JustifyContent::SpaceAround => TaffyJustifyContent::SpaceAround,
            JustifyContent::SpaceEvenly => TaffyJustifyContent::SpaceEvenly,
        }
    }
}

// Dimensions

impl IntoTaffy<TaffyDimension> for &Dimension {
    fn into_taffy(self) -> TaffyDimension {
        match self {
            Dimension::Points(p) => TaffyDimension::Length(*p),
            Dimension::Percent(p) => TaffyDimension::Percent(*p),
            Dimension::Auto => TaffyDimension::Auto,
            Dimension::Undefined => TaffyDimension::Auto,
        }
    }
}

impl IntoTaffy<LengthPercentageAuto> for &Dimension {
    fn into_taffy(self) -> LengthPercentageAuto {
        match self {
            Dimension::Points(p) => LengthPercentageAuto::Length(*p),
            Dimension::Percent(p) => LengthPercentageAuto::Percent(*p),
            Dimension::Auto => LengthPercentageAuto::Auto,
            Dimension::Undefined => LengthPercentageAuto::Length(0.0),
        }
    }
}

impl IntoTaffy<LengthPercentage> for &Dimension {
    fn into_taffy(self) -> LengthPercentage {
        match self {
            Dimension::Points(p) => LengthPercentage::Length(*p),
            Dimension::Percent(p) => LengthPercentage::Percent(*p),
            _ => LengthPercentage::Length(0.0),
        }
    }
}
