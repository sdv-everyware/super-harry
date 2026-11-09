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

use impeller_rs_bindgen::ImpellerColor;
use impeller_rs_bindgen::ImpellerTextDecorationStyle;
use impeller_rs_bindgen::ImpellerTextDecorationType as ImpellerTextDecorationTypeFFI;

/// A bitmask of text decorations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextDecorationType(u32);

impl TextDecorationType {
    /// No decoration.
    pub const NONE: TextDecorationType =
        TextDecorationType(ImpellerTextDecorationTypeFFI::kImpellerTextDecorationTypeNone as u32);
    /// A line drawn below the text.
    pub const UNDERLINE: TextDecorationType = TextDecorationType(
        ImpellerTextDecorationTypeFFI::kImpellerTextDecorationTypeUnderline as u32,
    );
    /// A line drawn above the text.
    pub const OVERLINE: TextDecorationType = TextDecorationType(
        ImpellerTextDecorationTypeFFI::kImpellerTextDecorationTypeOverline as u32,
    );
    /// A line drawn through the text.
    pub const LINE_THROUGH: TextDecorationType = TextDecorationType(
        ImpellerTextDecorationTypeFFI::kImpellerTextDecorationTypeLineThrough as u32,
    );
}

impl std::ops::BitOr for TextDecorationType {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

/// Describes a decoration to be applied to a run of text.
#[derive(Clone)]
pub struct TextDecoration {
    types: TextDecorationType,
    color: ImpellerColor,
    style: ImpellerTextDecorationStyle,
    thickness_multiplier: f32,
}

impl Default for TextDecoration {
    /// Creates a new `TextDecoration` with default values (no decoration).
    fn default() -> Self {
        Self {
            types: TextDecorationType::NONE,
            color: ImpellerColor::TRANSPARENT,
            style: ImpellerTextDecorationStyle::kImpellerTextDecorationStyleSolid,
            thickness_multiplier: 1.0,
        }
    }
}

impl TextDecoration {
    /// Creates a new `TextDecoration` with default values (no decoration).
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the types of decorations to apply.
    pub fn with_types(mut self, types: TextDecorationType) -> Self {
        self.types = types;
        self
    }

    /// Sets the color of the decoration.
    pub fn with_color(mut self, color: ImpellerColor) -> Self {
        self.color = color;
        self
    }

    /// Sets the style of the decoration.
    pub fn with_style(mut self, style: ImpellerTextDecorationStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets the thickness of the decoration as a multiplier of the font's
    /// default thickness.
    pub fn with_thickness_multiplier(mut self, multiplier: f32) -> Self {
        self.thickness_multiplier = multiplier;
        self
    }

    /// Returns the raw `ImpellerTextDecoration` struct from this `TextDecoration`.
    pub fn as_impeller_text_decoration(&self) -> impeller_rs_bindgen::ImpellerTextDecoration {
        impeller_rs_bindgen::ImpellerTextDecoration {
            types: self.types.0 as i32,
            color: self.color,
            style: self.style,
            thickness_multiplier: self.thickness_multiplier,
        }
    }
}
