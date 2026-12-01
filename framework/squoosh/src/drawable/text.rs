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

use dc_bundle::font as DcFont;
use dc_bundle::font::FontWeight;
use dc_bundle::path as DcPath;
use dc_bundle::shadow as DcShadow;
use dc_bundle::text as DcText;
use dc_bundle::text_style as DcTextStyle;
use dc_bundle::variable::num_or_var::NumOrVarType;
use dc_bundle::variable::NumOrVar;

use har_graphics_types::Color;

use super::drawable::get_num_or_die;
use super::style::Background;

/// Text content combined with style information.
///
/// This allows multiple runs of text with different style information in the same paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct StyledTextRun {
    /// The text content of this run.
    pub text: String,
    /// The style applied to this run of text.
    pub style: TextStyle,
}

impl From<&dc_bundle::text_style::StyledTextRun> for StyledTextRun {
    fn from(run: &dc_bundle::text_style::StyledTextRun) -> Self {
        let Some(style) = run.style.as_ref() else {
            panic!("TextStyle missing in StyledTextRun");
        };
        StyledTextRun { text: run.text.clone(), style: TextStyle::from(style) }
    }
}

/// Whether to draw the text normally, or in italic or oblique style.
///
/// Note that HAR does not currently distinguish between Italic and Oblique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FontStyle {
    /// Font style is not specified.
    Unspecified = 0,
    /// Normal font style.
    Normal = 1,
    /// Italic font style.
    Italic = 2,
    /// Oblique font style.
    Oblique = 3,
}

impl From<DcFont::FontStyle> for FontStyle {
    fn from(value: DcFont::FontStyle) -> Self {
        match value {
            DcFont::FontStyle::FONT_STYLE_NORMAL => FontStyle::Normal,
            DcFont::FontStyle::FONT_STYLE_ITALIC => FontStyle::Italic,
            DcFont::FontStyle::FONT_STYLE_OBLIQUE => FontStyle::Oblique,
            // Protobuf enums are not exhaustive.
            DcFont::FontStyle::FONT_STYLE_UNSPECIFIED => FontStyle::Unspecified,
        }
    }
}

impl From<i32> for FontStyle {
    fn from(value: i32) -> Self {
        match value {
            val if val == DcFont::FontStyle::FONT_STYLE_UNSPECIFIED as i32 => {
                FontStyle::Unspecified
            }
            val if val == DcFont::FontStyle::FONT_STYLE_NORMAL as i32 => FontStyle::Normal,
            val if val == DcFont::FontStyle::FONT_STYLE_ITALIC as i32 => FontStyle::Italic,
            val if val == DcFont::FontStyle::FONT_STYLE_OBLIQUE as i32 => FontStyle::Oblique,
            // Protobuf enums are not exhaustive.
            _ => FontStyle::Unspecified,
        }
    }
}

/// Style settings for a StyledTextRun.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    /// The color of the text.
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
    pub letter_spacing: f32,
    /// The height of each line of text.
    pub line_height: LineHeight,
    /// The decorations applied to the text.
    pub text_decoration: TextDecoration,
}

impl From<&DcTextStyle::TextStyle> for TextStyle {
    fn from(style: &DcTextStyle::TextStyle) -> Self {
        let Some(NumOrVar { NumOrVarType: font_size_type, .. }) = style.font_size.as_ref() else {
            panic!("Font size is missing in TextStyle definition");
        };
        let Some(NumOrVarType::Num(font_size)) = &font_size_type else {
            panic!("Font size variable was not properly resolved");
        };
        let Some(FontWeight { weight: font_weight_opt, .. }) = style.font_weight.as_ref() else {
            panic!("Font weight is missing in TextStyle definition");
        };
        let Some(font_weight) = font_weight_opt.as_ref() else {
            panic!("Font weight is missing in TextStyle definition");
        };
        let text_color = if let Some(text_color) = style.text_color.as_ref() {
            Background::from(text_color)
        } else {
            Background::None
        };
        let line_height = if let Some(line_height) = style.line_height.as_ref() {
            LineHeight::from(line_height)
        } else {
            LineHeight::Percent(1.0)
        };
        TextStyle {
            text_color,
            font_size: *font_size,
            font_family: style.font_family.clone(),
            font_weight: get_num_or_die(font_weight),
            font_style: style.font_style.enum_value_or_default().into(),
            letter_spacing: style.letter_spacing,
            line_height,
            text_decoration: style.text_decoration.enum_value_or_default().into(),
        }
    }
}

/// How to align text horizontally within the available space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TextAlign {
    /// Horizontal text alignment is not specified.
    Unspecified = 0,
    /// Align text to the left.
    Left = 1,
    /// Align text to the center.
    Center = 2,
    /// Align text to the right.
    Right = 3,
}

impl From<DcText::TextAlign> for TextAlign {
    fn from(value: DcText::TextAlign) -> Self {
        match value {
            DcText::TextAlign::TEXT_ALIGN_UNSPECIFIED => TextAlign::Unspecified,
            DcText::TextAlign::TEXT_ALIGN_LEFT => TextAlign::Left,
            DcText::TextAlign::TEXT_ALIGN_CENTER => TextAlign::Center,
            DcText::TextAlign::TEXT_ALIGN_RIGHT => TextAlign::Right,
        }
    }
}

impl From<i32> for TextAlign {
    fn from(value: i32) -> Self {
        match value {
            val if val == DcText::TextAlign::TEXT_ALIGN_UNSPECIFIED as i32 => {
                TextAlign::Unspecified
            }
            val if val == DcText::TextAlign::TEXT_ALIGN_LEFT as i32 => TextAlign::Left,
            val if val == DcText::TextAlign::TEXT_ALIGN_CENTER as i32 => TextAlign::Center,
            val if val == DcText::TextAlign::TEXT_ALIGN_RIGHT as i32 => TextAlign::Right,
            _ => TextAlign::Unspecified,
        }
    }
}

/// How to align text vertically within the available space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TextAlignVertical {
    /// Vertical text alignment is not specified.
    Unspecified = 0,
    /// Align text to the top.
    Top = 1,
    /// Align text to the center.
    Center = 2,
    /// Align text to the bottom.
    Bottom = 3,
    /// Align text to the typographic baseline.
    Baseline = 4,
}

impl From<DcText::TextAlignVertical> for TextAlignVertical {
    fn from(value: DcText::TextAlignVertical) -> Self {
        match value {
            DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_UNSPECIFIED => {
                TextAlignVertical::Unspecified
            }
            DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_TOP => TextAlignVertical::Top,
            DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_CENTER => TextAlignVertical::Center,
            DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_BOTTOM => TextAlignVertical::Bottom,
        }
    }
}

impl From<i32> for TextAlignVertical {
    fn from(value: i32) -> Self {
        match value {
            val if val == DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_UNSPECIFIED as i32 => {
                TextAlignVertical::Unspecified
            }
            val if val == DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_TOP as i32 => {
                TextAlignVertical::Top
            }
            val if val == DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_CENTER as i32 => {
                TextAlignVertical::Center
            }
            val if val == DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_BOTTOM as i32 => {
                TextAlignVertical::Bottom
            }
            _ => TextAlignVertical::Unspecified,
        }
    }
}

/// Decorations that can be applied to text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TextDecoration {
    /// Text decoration is not specified.
    Unspecified = 0,
    /// No text decoration.
    None = 1,
    /// Underline text.
    Underline = 2,
    /// Strikethrough text.
    Strikethrough = 3,
}

impl From<DcFont::TextDecoration> for TextDecoration {
    fn from(value: DcFont::TextDecoration) -> Self {
        match value {
            DcFont::TextDecoration::TEXT_DECORATION_UNSPECIFIED => TextDecoration::Unspecified,
            DcFont::TextDecoration::TEXT_DECORATION_NONE => TextDecoration::None,
            DcFont::TextDecoration::TEXT_DECORATION_UNDERLINE => TextDecoration::Underline,
            DcFont::TextDecoration::TEXT_DECORATION_STRIKETHROUGH => TextDecoration::Strikethrough,
        }
    }
}

impl From<i32> for TextDecoration {
    fn from(value: i32) -> Self {
        match value {
            val if val == DcFont::TextDecoration::TEXT_DECORATION_UNSPECIFIED as i32 => {
                TextDecoration::Unspecified
            }
            val if val == DcFont::TextDecoration::TEXT_DECORATION_NONE as i32 => {
                TextDecoration::None
            }
            val if val == DcFont::TextDecoration::TEXT_DECORATION_UNDERLINE as i32 => {
                TextDecoration::Underline
            }
            val if val == DcFont::TextDecoration::TEXT_DECORATION_STRIKETHROUGH as i32 => {
                TextDecoration::Strikethrough
            }
            _ => TextDecoration::Unspecified,
        }
    }
}

/// How to handle text that exceeds the space available.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TextOverflow {
    /// Text overflow handling is not specified.
    Unspecified = 0,
    /// Clip the text that overflows.
    Clip = 1,
    /// Display an ellipsis (...) to indicate overflow.
    Ellipsis = 2,
}

impl From<DcText::TextOverflow> for TextOverflow {
    fn from(value: DcText::TextOverflow) -> Self {
        match value {
            DcText::TextOverflow::TEXT_OVERFLOW_UNSPECIFIED => TextOverflow::Unspecified,
            DcText::TextOverflow::TEXT_OVERFLOW_CLIP => TextOverflow::Clip,
            DcText::TextOverflow::TEXT_OVERFLOW_ELLIPSIS => TextOverflow::Ellipsis,
        }
    }
}

impl From<i32> for TextOverflow {
    fn from(value: i32) -> Self {
        match value {
            val if val == DcText::TextOverflow::TEXT_OVERFLOW_UNSPECIFIED as i32 => {
                TextOverflow::Unspecified
            }
            val if val == DcText::TextOverflow::TEXT_OVERFLOW_CLIP as i32 => TextOverflow::Clip,
            val if val == DcText::TextOverflow::TEXT_OVERFLOW_ELLIPSIS as i32 => {
                TextOverflow::Ellipsis
            }
            _ => TextOverflow::Unspecified,
        }
    }
}

/// Settings for a shadow to be drawn below the actual text.
#[derive(Debug, Clone, PartialEq)]
pub struct TextShadow {
    /// The radius of the blur effect for the shadow.
    pub blur_radius: f32,
    /// The color of the shadow.
    pub color: Color,
    /// The horizontal offset of the shadow.
    pub offset_x: f32,
    /// The vertical offset of the shadow.
    pub offset_y: f32,
}

impl From<&DcShadow::TextShadow> for TextShadow {
    fn from(shadow: &DcShadow::TextShadow) -> Self {
        let color = shadow.color.as_ref().map(Into::into).unwrap_or_else(|| {
            log::warn!("Color not provided in BoxShadow definition");
            Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }
        });

        TextShadow {
            blur_radius: shadow.blur_radius,
            color,
            offset_x: shadow.offset_x,
            offset_y: shadow.offset_y,
        }
    }
}

/// An override settings for the height of each line of text (normally, font
/// metrics are used to size the line).
#[derive(Debug, Clone, PartialEq)]
pub enum LineHeight {
    /// Line height specified in pixels.
    Pixels(f32),
    /// Line height specified as a percentage of the font size.
    Percent(f32),
}

impl From<&DcPath::LineHeight> for LineHeight {
    fn from(line_height: &DcPath::LineHeight) -> Self {
        match &line_height.line_height_type {
            Some(DcPath::line_height::Line_height_type::Pixels(n)) => LineHeight::Pixels(*n),
            Some(DcPath::line_height::Line_height_type::Percent(n)) => LineHeight::Percent(*n),
            // Protobuf enums are non-exhaustive
            None => LineHeight::Percent(1.0),
            _ => LineHeight::Percent(1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_bundle::font::FontWeight;
    use dc_bundle::path::line_height::Line_height_type;
    use dc_bundle::variable::num_or_var::NumVar;
    use protobuf::{EnumOrUnknown, MessageField};

    #[test]
    fn test_styled_text_run_from_dc() {
        let dc_run = dc_bundle::text_style::StyledTextRun {
            text: "Hello".to_string(),
            style: MessageField::some(DcTextStyle::TextStyle {
                font_size: MessageField::some(NumOrVar {
                    NumOrVarType: Some(NumOrVarType::Num(12.0)),
                    ..Default::default()
                }),
                font_weight: MessageField::some(FontWeight {
                    weight: MessageField::some(NumOrVar {
                        NumOrVarType: Some(NumOrVarType::Num(400.0)),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                // Missing line_height should default to Percent(1.0)
                ..Default::default()
            }),
            ..Default::default()
        };
        let run = StyledTextRun::from(&dc_run);
        assert_eq!(run.text, "Hello");
        assert_eq!(run.style.font_size, 12.0);
        assert_eq!(run.style.font_weight, 400.0);
        assert_eq!(run.style.line_height, LineHeight::Percent(1.0));
    }

    #[test]
    #[should_panic]
    fn test_styled_text_run_from_dc_unresolved() {
        let dc_run = dc_bundle::text_style::StyledTextRun {
            text: "Hello".to_string(),
            style: MessageField::some(DcTextStyle::TextStyle {
                font_size: MessageField::some(NumOrVar {
                    NumOrVarType: Some(NumOrVarType::Num(12.0)),
                    ..Default::default()
                }),
                font_weight: MessageField::some(FontWeight {
                    weight: MessageField::some(NumOrVar {
                        NumOrVarType: Some(NumOrVarType::Var(NumVar {
                            id: "weight_var".to_string(),
                            ..Default::default()
                        })),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        // This test will panic because the variable isn't resolved.
        let _run = StyledTextRun::from(&dc_run);
    }

    #[test]
    fn test_font_style_from_dc() {
        assert_eq!(FontStyle::from(DcFont::FontStyle::FONT_STYLE_NORMAL), FontStyle::Normal);
        assert_eq!(FontStyle::from(DcFont::FontStyle::FONT_STYLE_ITALIC), FontStyle::Italic);
    }

    #[test]
    fn test_text_style_from_dc() {
        let dc_style = DcTextStyle::TextStyle {
            font_size: MessageField::some(NumOrVar {
                NumOrVarType: Some(NumOrVarType::Num(16.0)),
                ..Default::default()
            }),
            font_weight: MessageField::some(FontWeight {
                weight: MessageField::some(NumOrVar {
                    NumOrVarType: Some(NumOrVarType::Num(700.0)),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            font_style: EnumOrUnknown::new(DcFont::FontStyle::FONT_STYLE_ITALIC),
            letter_spacing: 1.5,
            line_height: MessageField::some(DcPath::LineHeight {
                line_height_type: Some(Line_height_type::Pixels(20.0)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let style = TextStyle::from(&dc_style);
        assert_eq!(style.font_size, 16.0);
        assert_eq!(style.font_weight, 700.0);
        assert_eq!(style.font_style, FontStyle::Italic);
        assert_eq!(style.letter_spacing, 1.5);
        assert_eq!(style.line_height, LineHeight::Pixels(20.0));
    }

    #[test]
    fn test_text_align_from_dc() {
        assert_eq!(TextAlign::from(DcText::TextAlign::TEXT_ALIGN_LEFT), TextAlign::Left);
        assert_eq!(TextAlign::from(DcText::TextAlign::TEXT_ALIGN_CENTER), TextAlign::Center);
    }

    #[test]
    fn test_text_align_vertical_from_dc() {
        assert_eq!(
            TextAlignVertical::from(DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_TOP),
            TextAlignVertical::Top
        );
        assert_eq!(
            TextAlignVertical::from(DcText::TextAlignVertical::TEXT_ALIGN_VERTICAL_BOTTOM),
            TextAlignVertical::Bottom
        );
    }

    #[test]
    fn test_text_overflow_from_dc() {
        assert_eq!(
            TextOverflow::from(DcText::TextOverflow::TEXT_OVERFLOW_CLIP),
            TextOverflow::Clip
        );
        assert_eq!(
            TextOverflow::from(DcText::TextOverflow::TEXT_OVERFLOW_ELLIPSIS),
            TextOverflow::Ellipsis
        );
    }

    #[test]
    fn test_text_shadow_from_dc() {
        let dc_shadow = DcShadow::TextShadow {
            blur_radius: 5.0,
            offset_x: 2.0,
            offset_y: 3.0,
            ..Default::default()
        };
        let shadow = TextShadow::from(&dc_shadow);
        assert_eq!(shadow.blur_radius, 5.0);
        assert_eq!(shadow.offset_x, 2.0);
        assert_eq!(shadow.offset_y, 3.0);
    }

    #[test]
    fn test_line_height_from_dc() {
        let dc_pixels = DcPath::LineHeight {
            line_height_type: Some(Line_height_type::Pixels(20.0)),
            ..Default::default()
        };
        assert_eq!(LineHeight::from(&dc_pixels), LineHeight::Pixels(20.0));

        let dc_percent = DcPath::LineHeight {
            line_height_type: Some(Line_height_type::Percent(1.2)),
            ..Default::default()
        };
        assert_eq!(LineHeight::from(&dc_percent), LineHeight::Percent(1.2));

        // Test default/auto
        let dc_default = DcPath::LineHeight { line_height_type: None, ..Default::default() };
        assert_eq!(LineHeight::from(&dc_default), LineHeight::Percent(1.0));
    }
}
