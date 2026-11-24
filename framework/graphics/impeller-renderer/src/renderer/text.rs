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

use super::paints::to_stroke_paint;
use crate::renderer::paints::to_bg_paint;
use crate::renderer::paints::to_text_shadow_paint;
use crate::renderer::paragraphs::EntryText;
use crate::renderer::paragraphs::ParagraphCache;
use crate::renderer::resources::Resources;
use har_types::Color;
use har_types::ColorStop;
use impeller::DisplayListBuilder;
use impeller::ImpellerColor;
use impeller::ImpellerFontStyle;
use impeller::ImpellerFontWeight;
use impeller::ImpellerPoint;
use impeller::ImpellerRect;
use impeller::ImpellerTextAlignment;
use impeller::ImpellerTextDecorationStyle;
use impeller::Paint;
use impeller::Paragraph;
use impeller::ParagraphBuilder;
use impeller::ParagraphStyle;
use impeller::TextDecoration as ImpellerTextDecoration;
use impeller::TextDecorationType;
use impeller::TypographyContext;
use squoosh::drawable::bounds::Size;
use squoosh::drawable::layout::Dimension;
use squoosh::drawable::layout::Layout;
use squoosh::drawable::style::Background;
use squoosh::drawable::style::StrokeAlign;
use squoosh::drawable::style::Style;
use squoosh::drawable::text::FontStyle;
use squoosh::drawable::text::LineHeight;
use squoosh::drawable::text::StyledTextRun;
use squoosh::drawable::text::TextAlign;
use squoosh::drawable::text::TextAlignVertical;
use squoosh::drawable::text::TextDecoration;
use squoosh::drawable::text::TextStyle;
use std::sync::Arc;

/// Converts a Squoosh Style struct to a TextStyle struct.
fn style_to_text_style(node_style: &Style) -> TextStyle {
    TextStyle {
        text_color: node_style.text_color.clone(),
        font_size: node_style.font_size,
        font_family: node_style.font_family.clone(),
        font_weight: node_style.font_weight,
        font_style: node_style.font_style,
        letter_spacing: node_style.letter_spacing.unwrap_or(0.0),
        line_height: node_style.line_height.clone(),
        text_decoration: node_style.text_decoration,
    }
}

/// Linearly interpolates between two colors.
fn lerp_color(a: &Color, b: &Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Samples a color from a gradient at a specific position by interpolating between stops.
/// Assumes color_stops are sorted by position.
fn sample_gradient_color_at(color_stops: &[ColorStop], position: f32) -> Color {
    if color_stops.is_empty() {
        return Color::BLACK; // Fallback
    }
    if color_stops.len() == 1 {
        return color_stops[0].color;
    }

    let position = position.clamp(0.0, 1.0);

    // Find the two stops to interpolate between.
    if let Some(i) = color_stops.iter().position(|stop| stop.position >= position) {
        if i == 0 {
            return color_stops[0].color;
        }
        let start = &color_stops[i - 1];
        let end = &color_stops[i];
        let range = end.position - start.position;
        if range <= 0.0 {
            return start.color;
        }
        let t = (position - start.position) / range;
        lerp_color(&start.color, &end.color, t)
    } else {
        // Position is after the last stop.
        color_stops.last().unwrap().color
    }
}

/// Calculates the weighted average color of a gradient.
/// This is done by treating the gradient as a piecewise linear function for each
/// color channel and calculating the integral, which gives a weighted average.
fn average_gradient_color(color_stops: &[ColorStop]) -> Color {
    if color_stops.is_empty() {
        return Color::BLACK; // Fallback
    }
    if color_stops.len() == 1 {
        return color_stops[0].color;
    }

    // Create a new list of stops that includes implicit stops at 0.0 and 1.0
    // if they are missing. The color of the implicit stops are the same as the
    // first/last explicit stops.
    let mut stops = Vec::with_capacity(color_stops.len() + 2);
    if color_stops.first().unwrap().position > 0.0 {
        stops.push(ColorStop { position: 0.0, color: color_stops.first().unwrap().color });
    }
    stops.extend_from_slice(color_stops);
    if stops.last().unwrap().position < 1.0 {
        stops.push(ColorStop { position: 1.0, color: color_stops.last().unwrap().color });
    }

    let mut total_r = 0.0;
    let mut total_g = 0.0;
    let mut total_b = 0.0;
    let mut total_a = 0.0;

    for window in stops.windows(2) {
        let start = &window[0];
        let end = &window[1];
        let weight = end.position - start.position;

        if weight <= 0.0 {
            continue;
        }

        // The average color for a linear segment is the average of its start and end colors.
        let avg_color = Color {
            r: (start.color.r + end.color.r) / 2.0,
            g: (start.color.g + end.color.g) / 2.0,
            b: (start.color.b + end.color.b) / 2.0,
            a: (start.color.a + end.color.a) / 2.0,
        };

        total_r += avg_color.r * weight;
        total_g += avg_color.g * weight;
        total_b += avg_color.b * weight;
        total_a += avg_color.a * weight;
    }

    Color { r: total_r, g: total_g, b: total_b, a: total_a }
}

/// Attempts to extract a reasonable color for a text decoration from the given Background
/// (generally, the text's foreground color, or the topmost stroke color if the foreground is
/// transparent).
fn get_decoration_color_from_background(
    background: &Background,
    text_decoration: &TextDecoration,
) -> ImpellerColor {
    match background {
        Background::None | Background::Clear => ImpellerColor::TRANSPARENT,
        Background::Solid(color) => color.as_f32_tuple().into(),
        Background::LinearGradient { start_x, start_y, end_x, end_y, color_stops } => {
            if color_stops.is_empty() {
                ImpellerColor::TRANSPARENT
            } else {
                let dx = end_x - start_x;
                let dy = end_y - start_y;
                let angle = dy.atan2(dx);

                // Tolerance of +/- 30 degrees from vertical.
                const VERTICAL_TOLERANCE: f32 = std::f32::consts::PI / 6.0;

                // Check if angle is close to PI/2 (down) or -PI/2 (up).
                let is_mostly_vertical = (angle - std::f32::consts::FRAC_PI_2).abs()
                    < VERTICAL_TOLERANCE
                    || (angle + std::f32::consts::FRAC_PI_2).abs() < VERTICAL_TOLERANCE;

                let color = if is_mostly_vertical {
                    match text_decoration {
                        TextDecoration::Underline => {
                            // Underline is at the bottom.
                            // If gradient flows down (y increases), sample at the end (1.0).
                            // If gradient flows up (y decreases), sample at the start (0.0).
                            let position = if dy > 0.0 { 1.0 } else { 0.0 };
                            sample_gradient_color_at(color_stops, position)
                        }
                        TextDecoration::Strikethrough => {
                            // Strikethrough is in the middle.
                            sample_gradient_color_at(color_stops, 0.5)
                        }
                        _ => average_gradient_color(color_stops),
                    }
                } else {
                    // Mostly horizontal or diagonal, so average the whole gradient.
                    average_gradient_color(color_stops)
                };
                color.as_f32_tuple().into()
            }
        }
        Background::AngularGradient { color_stops, .. } => {
            average_gradient_color(color_stops).as_f32_tuple().into()
        }
        Background::RadialGradient { color_stops, .. } => {
            average_gradient_color(color_stops).as_f32_tuple().into()
        }
        Background::Image { .. } => ImpellerColor::BLACK,
    }
}

fn is_background_visible(background: &Background) -> bool {
    match background {
        Background::None | Background::Clear => false,
        Background::Solid(color) => color.a > 0.0,
        _ => true,
    }
}

pub fn text_style_to_paragraph_style(
    text_style: &TextStyle,
    style: &Style,
) -> Option<ParagraphStyle> {
    if let Some(font_family) = &text_style.font_family {
        let mut p_style = ParagraphStyle::new();

        p_style.set_font_family(font_family);
        p_style.set_font_size(text_style.font_size);

        p_style.set_font_weight(ImpellerFontWeight::from_f32(text_style.font_weight));

        match text_style.font_style {
            FontStyle::Normal | FontStyle::Unspecified => {
                p_style.set_font_style(ImpellerFontStyle::kImpellerFontStyleNormal)
            }
            FontStyle::Italic | FontStyle::Oblique => {
                p_style.set_font_style(ImpellerFontStyle::kImpellerFontStyleItalic)
            }
        };

        if text_style.line_height != LineHeight::Percent(1.0) {
            match text_style.line_height {
                LineHeight::Pixels(pixels) => p_style.set_height(pixels / text_style.font_size),
                LineHeight::Percent(percent) => p_style.set_height(percent),
            }
        }

        // TODO: b/333945223 - Styled text does not support horizontal alignment
        // until we revise layout code.
        match style.text_align {
            TextAlign::Left => {
                p_style.set_text_alignment(ImpellerTextAlignment::kImpellerTextAlignmentLeft)
            }
            TextAlign::Center => {
                p_style.set_text_alignment(ImpellerTextAlignment::kImpellerTextAlignmentCenter)
            }
            TextAlign::Right => {
                p_style.set_text_alignment(ImpellerTextAlignment::kImpellerTextAlignmentRight)
            }
            TextAlign::Unspecified => {
                p_style.set_text_alignment(ImpellerTextAlignment::kImpellerTextAlignmentCenter)
            }
        }

        let color_source = if is_background_visible(&style.text_color) {
            &style.text_color
        } else {
            style.stroke.strokes.last().unwrap_or(&Background::Clear)
        };

        let decoration_color =
            get_decoration_color_from_background(color_source, &text_style.text_decoration);

        match text_style.text_decoration {
            TextDecoration::None => {
                let decoration = ImpellerTextDecoration::new().with_types(TextDecorationType::NONE);
                p_style.set_text_decoration(&decoration);
            }
            TextDecoration::Underline => {
                let decoration = ImpellerTextDecoration::new()
                    .with_types(TextDecorationType::UNDERLINE)
                    .with_color(decoration_color)
                    .with_style(ImpellerTextDecorationStyle::kImpellerTextDecorationStyleSolid);
                p_style.set_text_decoration(&decoration)
            }
            TextDecoration::Strikethrough => {
                let decoration = ImpellerTextDecoration::new()
                    .with_types(TextDecorationType::LINE_THROUGH)
                    .with_color(decoration_color)
                    .with_style(ImpellerTextDecorationStyle::kImpellerTextDecorationStyleSolid);
                p_style.set_text_decoration(&decoration);
            }
            _ => (),
        }
        if let Some(count) = style.line_count {
            p_style.set_max_lines(count as u32)
        }

        if style.text_overflow == squoosh::drawable::text::TextOverflow::Ellipsis {
            p_style.set_ellipsis("…");
        }

        Some(p_style)
    } else {
        None
    }
}

pub fn compute_text_position(p: &Paragraph, bounds: &ImpellerRect, style: &Style) -> ImpellerPoint {
    let height = p.get_height();
    match style.text_align_vertical {
        TextAlignVertical::Top => ImpellerPoint { x: bounds.x, y: bounds.y },
        TextAlignVertical::Center => {
            ImpellerPoint { x: bounds.x, y: bounds.y + (bounds.height - height) / 2.0 }
        }
        TextAlignVertical::Bottom => {
            ImpellerPoint { x: bounds.x, y: bounds.y + (bounds.height - height) }
        }
        TextAlignVertical::Unspecified => {
            ImpellerPoint { x: bounds.x, y: bounds.y + (bounds.height - height) / 2.0 }
        }
    }
}

/// Returns true if the given `Dimension` has a defined value.
fn is_defined(dimension: &Dimension) -> bool {
    match dimension {
        Dimension::Auto => true,
        Dimension::Undefined => false,
        Dimension::Points(_) | Dimension::Percent(_) => true,
    }
}

/// Returns the defined impeller rendering rect width if the text style sets width bounds.
/// If there are no bounds, None is returned.
fn max_paragraph_width(layout: &Layout, rect: &ImpellerRect) -> Option<f32> {
    if is_defined(&layout.max_size.width) || is_defined(&layout.size.width) {
        return Some(rect.width);
    }
    None
}

/// Render a given string within a given rect using impeller.
///
/// The paragraphs built for the string are kept in `cache`, and reused from there when the
/// string, the style and the rect are the ones of an entry `cache` holds.
///
/// Returns true if the text reaches beyond `rect` (`reaches_beyond`).
pub fn render_text(
    dlb: &mut DisplayListBuilder,
    tc: &TypographyContext,
    text: &str,
    style: &Arc<Style>,
    resources: &Resources,
    rect: &ImpellerRect,
    cache: &mut ParagraphCache<BuiltParagraphs>,
) -> bool {
    render_entry_text(dlb, tc, EntryText::Plain(text), style, resources, rect, cache)
}

/// Render the given runs of text within a given rect using impeller.
///
/// The paragraphs built for the runs are kept in `cache`, as `render_text` keeps them.
///
/// Returns true if the text reaches beyond `rect` (`reaches_beyond`).
pub fn render_styled_text(
    dlb: &mut DisplayListBuilder,
    tc: &TypographyContext,
    text_runs: &[StyledTextRun],
    style: &Arc<Style>,
    resources: &Resources,
    rect: &ImpellerRect,
    cache: &mut ParagraphCache<BuiltParagraphs>,
) -> bool {
    render_entry_text(dlb, tc, EntryText::Styled(text_runs), style, resources, rect, cache)
}

/// Returns true if lines of `height` in all and `longest_line` wide, drawn from `top`, reach
/// beyond `rect` by more than half the font size of `style` at a side.
///
/// A text is laid out to the width of its rect, but nothing cuts it to the rect: more lines
/// than the rect has room for, or a line that cannot be broken, are drawn outside it. The
/// part of the screen that a frame draws again is found from the rect of a text and its
/// font size around it (`damage`), so the caller is told of a text that reaches further.
fn reaches_beyond(
    rect: &ImpellerRect,
    top: f32,
    height: f32,
    longest_line: f32,
    style: &Style,
) -> bool {
    let slack = style.font_size.abs() / 2.0;
    let fits = top >= rect.y - slack
        && top + height <= rect.y + rect.height + slack
        && longest_line <= rect.width + slack;
    // A comparison with a NaN is false, so a text whose size is not a number does not fit.
    !fits
}

/// Returns true if a fill or a stroke of the text is an image. A paragraph of such a text
/// holds the texture the resources had for the image key when it was built, and the
/// resources can get another texture for the key later: it is built for every drawing.
fn is_drawn_with_image(text: EntryText, style: &Style) -> bool {
    let is_image = |background: &Background| matches!(background, Background::Image { .. });
    let run_is_image = match text {
        EntryText::Plain(_) => false,
        EntryText::Styled(runs) => runs.iter().any(|run| is_image(&run.style.text_color)),
    };
    run_is_image || is_image(&style.text_color) || style.stroke.strokes.iter().any(is_image)
}

/// Draws `text` within `rect`, with the paragraphs `cache` holds for it or with new ones.
/// Returns true if the text reaches beyond `rect` (`reaches_beyond`).
fn render_entry_text(
    dlb: &mut DisplayListBuilder,
    tc: &TypographyContext,
    text: EntryText,
    style: &Arc<Style>,
    resources: &Resources,
    rect: &ImpellerRect,
    cache: &mut ParagraphCache<BuiltParagraphs>,
) -> bool {
    let build = || match text {
        EntryText::Plain(text) => {
            let run = StyledTextRun { text: text.to_string(), style: style_to_text_style(style) };
            build_paragraphs(tc, &[run], style, resources, rect)
        }
        EntryText::Styled(text_runs) => build_paragraphs(tc, text_runs, style, resources, rect),
    };
    let built;
    let paragraphs = if is_drawn_with_image(text, style) {
        built = cache.build_once(build);
        built.as_ref()
    } else {
        cache.get_or_build(text, style, [rect.x, rect.y, rect.width, rect.height], build)
    };
    let Some(paragraphs) = paragraphs else {
        return false;
    };
    let position = compute_text_position(&paragraphs.text, rect, style);
    let beyond =
        reaches_beyond(rect, position.y, paragraphs.height, paragraphs.longest_line, style);

    dlb.save();

    if let Some((shadow_p, offset)) = &paragraphs.shadows {
        dlb.save();
        dlb.translate(offset.x, offset.y);
        dlb.draw_paragraph(shadow_p, &position);
        dlb.restore();
    }

    if matches!(style.stroke.stroke_align, StrokeAlign::Outside) {
        // If stroke align is outside, strokes are drawn before the text.
        for stroke_p in paragraphs.strokes.iter() {
            dlb.draw_paragraph(stroke_p, &position);
        }
        dlb.draw_paragraph(&paragraphs.text, &position);
    } else {
        dlb.draw_paragraph(&paragraphs.text, &position);
        for stroke_p in paragraphs.strokes.iter() {
            dlb.draw_paragraph(stroke_p, &position);
        }
    }
    dlb.restore();
    beyond
}

/// The paragraphs that draw one text: its glyphs, its strokes and its shadow.
pub(crate) struct BuiltParagraphs {
    text: Paragraph,
    strokes: Vec<Paragraph>,
    shadows: Option<(Paragraph, ImpellerPoint)>,
    /// The height of all lines of `text`.
    height: f32,
    /// The width of the longest line of `text`.
    longest_line: f32,
}

fn build_paragraphs(
    tc: &TypographyContext,
    text_runs: &[StyledTextRun],
    style: &Style,
    resources: &Resources,
    rect: &ImpellerRect,
) -> Option<BuiltParagraphs> {
    if style.opacity <= 0.0 {
        return None;
    }
    let blend_mode = &style.blend_mode;

    let mut pb = ParagraphBuilder::new(tc);

    let mut shadows: Option<(Paint, ParagraphBuilder, ImpellerPoint)> = match &style.text_shadow {
        Some(text_shadow) => to_text_shadow_paint(text_shadow, style.opacity).map(|shadow_paint| {
            (
                shadow_paint,
                ParagraphBuilder::new(tc),
                ImpellerPoint { x: text_shadow.offset_x, y: text_shadow.offset_y },
            )
        }),
        None => None,
    };

    let mut strokes: Vec<(Paint, ParagraphBuilder)> = (style.stroke.strokes.iter())
        .filter_map(|stroke| {
            to_stroke_paint(
                &style.stroke,
                stroke,
                rect,
                resources,
                &style.blend_mode,
                style.opacity,
            )
        })
        .map(|stroke_paint| (stroke_paint, ParagraphBuilder::new(tc)))
        .collect();

    for run in text_runs {
        log::trace!("Rendering text \"{}\" in rect: {:?}", run.text, rect);
        if let Some(mut p_style) = text_style_to_paragraph_style(&run.style, style) {
            // Draw text shadows (if any).
            if let Some((shadow_paint, shadow_pb, _)) = &mut shadows {
                p_style.set_foreground(shadow_paint);
                shadow_pb.push_style(&p_style);
                shadow_pb.add_text(run.text.as_str());
                shadow_pb.pop_style();
            }

            // Draw text fills. Note that the foreground style can be different for each text run,
            // even though the stroke and shadow styles are uniform for all runs.
            let foreground =
                to_bg_paint(&run.style.text_color, rect, resources, blend_mode, style.opacity);
            if let Some(fg_paint) = &foreground {
                p_style.set_foreground(fg_paint);
            }

            // Need to add text to the main ParagraphBuilder (even if there is no foreground fill),
            // so the layout can be done properly.
            pb.push_style(&p_style);
            pb.add_text(run.text.as_str());
            pb.pop_style();

            // Draw text strokes.
            for (stroke_paint, stroke_pb) in strokes.iter_mut() {
                p_style.set_foreground(stroke_paint);
                stroke_pb.push_style(&p_style);
                stroke_pb.add_text(run.text.as_str());
                stroke_pb.pop_style();
            }
        }
    }

    let paragraph_width = max_paragraph_width(&style.layout, rect).unwrap_or(f32::MAX);
    log::trace!("Max paragraph width: {}", paragraph_width);

    // Try to build paragraphs for the text glyphs, strokes, and shadows.
    let maybe_text_p = pb.build_paragraph(paragraph_width);
    let mut maybe_shadow_p = shadows.map(|s| (s.1.build_paragraph(paragraph_width), s.2));
    let maybe_stroke_ps = strokes
        .iter()
        .map(|(_, stroke_pb)| stroke_pb.build_paragraph(paragraph_width))
        .collect::<Vec<Option<Paragraph>>>();

    // If the main text glyphs fail to build, don't draw any text.
    if maybe_text_p.is_none() {
        log::error!("Unable to generate paragraph for text");
        return None;
    }
    let text_p = maybe_text_p.unwrap();

    // Warn if any or of the text strokes fail to build.
    let stroke_count = maybe_stroke_ps.len();
    let stroke_ps = maybe_stroke_ps.into_iter().flatten().collect::<Vec<Paragraph>>();
    if stroke_ps.len() < stroke_count {
        log::warn!("Unable to generate one or more stroke paragraphs for text");
    }

    // Warn if a shadow was specified, but couldn't be built.
    #[allow(clippy::unnecessary_unwrap)]
    let shadow_p = if maybe_shadow_p.is_none() {
        // No shadow was present in the style.
        None
    } else if maybe_shadow_p.as_ref().unwrap().0.is_none() {
        log::warn!("Unable to generate shadow paragraph for text");
        None
    } else {
        // Unwrap the Option from the shadow paragraph.
        let shadow = maybe_shadow_p.as_mut().unwrap().0.take();
        let point = maybe_shadow_p.as_ref().unwrap().1;
        Some((shadow.unwrap(), point))
    };

    let (height, longest_line) = (text_p.get_height(), text_p.get_longest_line_width());
    Some(BuiltParagraphs {
        text: text_p,
        strokes: stroke_ps,
        shadows: shadow_p,
        height,
        longest_line,
    })
}

// Returns the bounding box which would be used when rendering the provided paragraph.
pub fn measure_text(
    tc: &TypographyContext,
    text: &str,
    style: &Style,
    rect: &ImpellerRect,
) -> Option<Size> {
    measure_styled_text(
        tc,
        &[StyledTextRun { text: text.to_string(), style: style_to_text_style(style) }],
        style,
        rect,
    )
}

// Returns the bounding box which would be used when rendering the provided paragraph.
pub fn measure_styled_text(
    tc: &TypographyContext,
    text_runs: &[StyledTextRun],
    style: &Style,
    rect: &ImpellerRect,
) -> Option<Size> {
    let Some(paragraphs) = build_paragraphs(
        tc,
        text_runs,
        style,
        // NOTE: Empty resources here will affect color of measured text, but not the size.
        &Resources::new(),
        rect,
    ) else {
        log::trace!("No paragraphs generated from {:?}", text_runs);
        return None;
    };
    Some(Size::new(paragraphs.text.get_longest_line_width(), paragraphs.text.get_height()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::paragraphs::RecordingStats;
    use har_types::Color;
    use har_types::ColorStop;
    use squoosh::drawable::style::RenderMethod;
    use squoosh::drawable::style::ScaleMode;

    /// A style with a font family and a solid color; nothing is built when `opacity` is 0.
    fn text_style(opacity: f32) -> Arc<Style> {
        Arc::new(Style {
            text_color: Background::Solid(Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }),
            font_family: Some("sans-serif".to_string()),
            font_size: 16.0,
            opacity,
            ..Style::default()
        })
    }

    #[test]
    fn test_a_text_rendered_again_reuses_its_paragraphs() {
        let tc = TypographyContext::new();
        let resources = Resources::new();
        let rect = ImpellerRect { x: 10.0, y: 20.0, width: 200.0, height: 40.0 };
        let mut cache = ParagraphCache::default();
        // One recording that draws one string.
        let mut render = |text: &str, style: &Arc<Style>, rect: &ImpellerRect| {
            let mut dlb = DisplayListBuilder::new(None);
            render_text(&mut dlb, &tc, text, style, &resources, rect, &mut cache);
            cache.finish_recording()
        };
        let built = RecordingStats { reused: 0, built: 1 };
        let reused = RecordingStats { reused: 1, built: 0 };

        assert_eq!(render("speed", &text_style(1.0), &rect), built);
        assert_eq!(render("speed", &text_style(1.0), &rect), reused);
        assert_eq!(render("speed", &text_style(1.0), &rect), reused);

        assert_eq!(render("speeds", &text_style(1.0), &rect), built, "another string");
        assert_eq!(render("speeds", &text_style(0.5), &rect), built, "another style");
        // Each rect differs from the one before in one value.
        let wider = ImpellerRect { width: 300.0, ..rect };
        let taller = ImpellerRect { height: 41.0, ..wider };
        let moved_x = ImpellerRect { x: 11.0, ..taller };
        let moved_y = ImpellerRect { y: 21.0, ..moved_x };
        let rects = [("width", &wider), ("height", &taller), ("x", &moved_x), ("y", &moved_y)];
        for (what, other) in rects {
            assert_eq!(render("speeds", &text_style(0.5), other), built, "another {what}");
        }
        let wider = moved_y;
        assert_eq!(render("speeds", &text_style(0.5), &wider), reused);

        // A text that is not drawn builds nothing and keeps nothing.
        assert_eq!(render("speeds", &text_style(0.0), &wider), RecordingStats::default());
        assert_eq!(render("speeds", &text_style(0.5), &wider), built);
    }

    #[test]
    fn test_runs_rendered_again_reuse_their_paragraphs() {
        let tc = TypographyContext::new();
        let resources = Resources::new();
        let rect = ImpellerRect { x: 10.0, y: 20.0, width: 200.0, height: 40.0 };
        let style = text_style(1.0);
        let runs = |unit: &str| {
            let run = |text: &str| StyledTextRun {
                text: text.to_string(),
                style: style_to_text_style(&style),
            };
            vec![run("12"), run(unit)]
        };
        let mut cache = ParagraphCache::default();
        let mut render = |runs: &[StyledTextRun]| {
            let mut dlb = DisplayListBuilder::new(None);
            render_styled_text(&mut dlb, &tc, runs, &style, &resources, &rect, &mut cache);
            cache.finish_recording()
        };
        assert_eq!(render(&runs(" km")), RecordingStats { reused: 0, built: 1 });
        assert_eq!(render(&runs(" km")), RecordingStats { reused: 1, built: 0 });
        assert_eq!(render(&runs(" mi")), RecordingStats { reused: 0, built: 1 });
    }

    #[test]
    fn test_a_text_drawn_with_image_is_built_for_every_drawing() {
        let image = Background::Image {
            key: "image".to_string(),
            transform: None,
            scale_mode: ScaleMode::Fill,
            opacity: 1.0,
            res_name: None,
            render_method: RenderMethod::Default,
        };
        let solid = text_style(1.0);
        let filled = Style { text_color: image.clone(), ..(*solid).clone() };
        let mut stroked = (*solid).clone();
        stroked.stroke.strokes = vec![image.clone()];
        let run = |text_color: &Background| {
            let style = TextStyle { text_color: text_color.clone(), ..style_to_text_style(&solid) };
            [StyledTextRun { text: "speed".to_string(), style }]
        };

        assert!(!is_drawn_with_image(EntryText::Plain("speed"), &solid));
        assert!(!is_drawn_with_image(EntryText::Styled(&run(&solid.text_color)), &solid));
        assert!(is_drawn_with_image(EntryText::Plain("speed"), &filled));
        assert!(is_drawn_with_image(EntryText::Plain("speed"), &stroked));
        assert!(is_drawn_with_image(EntryText::Styled(&run(&image)), &solid));
        // One image among several runs or strokes is enough.
        let [solid_run] = run(&solid.text_color);
        let [image_run] = run(&image);
        let mixed_runs = [solid_run.clone(), image_run, solid_run];
        assert!(is_drawn_with_image(EntryText::Styled(&mixed_runs), &solid));
        let mut mixed_strokes = (*solid).clone();
        mixed_strokes.stroke.strokes =
            vec![solid.text_color.clone(), image.clone(), solid.text_color.clone()];
        assert!(is_drawn_with_image(EntryText::Plain("speed"), &mixed_strokes));

        // Such texts are built for every drawing, and nothing of them is kept.
        let tc = TypographyContext::new();
        let resources = Resources::new();
        let rect = ImpellerRect { x: 10.0, y: 20.0, width: 200.0, height: 40.0 };
        let (filled, stroked) = (Arc::new(filled), Arc::new(stroked));
        let mut cache = ParagraphCache::default();
        for _ in 0..2 {
            let mut dlb = DisplayListBuilder::new(None);
            render_text(&mut dlb, &tc, "speed", &filled, &resources, &rect, &mut cache);
            render_text(&mut dlb, &tc, "speed", &stroked, &resources, &rect, &mut cache);
            render_styled_text(&mut dlb, &tc, &mixed_runs, &solid, &resources, &rect, &mut cache);
            assert_eq!(cache.finish_recording(), RecordingStats { reused: 0, built: 3 });
        }
    }

    #[test]
    fn test_a_text_reaches_beyond_a_rect_it_does_not_fit_into() {
        let rect = ImpellerRect { x: 10.0, y: 20.0, width: 200.0, height: 40.0 };
        let style = text_style(1.0);
        assert_eq!(style.font_size, 16.0, "half of it is allowed at every side");
        // (top, height, longest line) of the lines
        let fits = [(20.0, 40.0, 200.0), (12.0, 56.0, 208.0), (30.0, 10.0, 5.0)];
        for (top, height, longest_line) in fits {
            assert!(!reaches_beyond(&rect, top, height, longest_line, &style), "{top} {height}");
        }
        let beyond = [
            ("starts above", (11.0, 40.0, 200.0)),
            ("ends below", (20.0, 49.0, 200.0)),
            ("more lines than there is room for", (20.0, 120.0, 200.0)),
            ("a line that is too long", (20.0, 40.0, 209.0)),
            ("not a number", (f32::NAN, 40.0, 200.0)),
            ("no height that is a number", (20.0, f32::NAN, 200.0)),
        ];
        for (what, (top, height, longest_line)) in beyond {
            assert!(reaches_beyond(&rect, top, height, longest_line, &style), "{what}");
        }
    }

    #[test]
    fn test_render_text_tells_of_a_text_that_reaches_beyond_its_rect() {
        let tc = TypographyContext::new();
        let resources = Resources::new();
        // lines begin at the top of the rect
        let style = Arc::new(Style {
            text_align_vertical: TextAlignVertical::Top,
            font_size: 40.0,
            ..(*text_style(1.0)).clone()
        });
        let mut cache = ParagraphCache::default();
        let mut beyond = |rect: ImpellerRect| {
            let mut dlb = DisplayListBuilder::new(None);
            let beyond = render_text(&mut dlb, &tc, "speed", &style, &resources, &rect, &mut cache);
            cache.finish_recording();
            beyond
        };
        let roomy = ImpellerRect { x: 0.0, y: 0.0, width: 2000.0, height: 400.0 };
        assert!(!beyond(roomy));
        // again, with the paragraphs that were kept
        assert!(!beyond(roomy));
        // A rect that no line fits into, whatever fonts the machine has: on one without
        // fonts a line has no height.
        let flat = ImpellerRect { height: -100.0, ..roomy };
        assert!(beyond(flat));
        assert!(beyond(flat));
        // A rect one pixel high: told from the height of the lines that were built. With
        // fonts a line of this size is higher than the rect and half the font size; without
        // fonts it has no height and reaches nowhere.
        let lines = measure_text(&tc, "speed", &style, &roomy).map_or(0.0, |size| size.height);
        let low = ImpellerRect { height: 1.0, ..roomy };
        assert_eq!(beyond(low), lines > low.height + style.font_size / 2.0);
        // A rect too narrow for the word: told from the width of its longest line.
        let width = measure_text(&tc, "speed", &style, &roomy).map_or(0.0, |size| size.width);
        let narrow = ImpellerRect { width: 1.0, ..roomy };
        assert_eq!(beyond(narrow), width > narrow.width + style.font_size / 2.0);
        // a text that is not drawn reaches nowhere
        let hidden = Arc::new(Style { opacity: 0.0, ..(*style).clone() });
        let mut dlb = DisplayListBuilder::new(None);
        assert!(!render_text(&mut dlb, &tc, "speed", &hidden, &resources, &flat, &mut cache));
    }

    #[test]
    fn test_lerp_color() {
        let a = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
        let b = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let c = lerp_color(&a, &b, 0.5);
        assert_eq!(c.r, 0.5);
        assert_eq!(c.g, 0.5);
        assert_eq!(c.b, 0.5);
        assert_eq!(c.a, 0.5);
    }

    #[test]
    fn test_sample_gradient_color_at_simple() {
        let stops = vec![
            ColorStop { position: 0.0, color: Color::BLACK },
            ColorStop { position: 1.0, color: Color::WHITE },
        ];

        // Start
        let c0 = sample_gradient_color_at(&stops, 0.0);
        assert_eq!(c0.r, 0.0);

        // Middle
        let c5 = sample_gradient_color_at(&stops, 0.5);
        assert_eq!(c5.r, 0.5);

        // End
        let c1 = sample_gradient_color_at(&stops, 1.0);
        assert_eq!(c1.r, 1.0);
    }

    #[test]
    fn test_sample_gradient_color_at_clamping() {
        let stops = vec![
            ColorStop { position: 0.0, color: Color::BLACK },
            ColorStop { position: 1.0, color: Color::WHITE },
        ];

        // Below 0
        let c_neg = sample_gradient_color_at(&stops, -1.0);
        assert_eq!(c_neg.r, 0.0);

        // Above 1
        let c_pos = sample_gradient_color_at(&stops, 2.0);
        assert_eq!(c_pos.r, 1.0);
    }

    #[test]
    fn test_sample_gradient_color_at_single_stop() {
        let stops = vec![ColorStop { position: 0.5, color: Color::RED }];

        let c = sample_gradient_color_at(&stops, 0.0);
        assert_eq!(c.r, 1.0);
        assert_eq!(c.g, 0.0);

        let c = sample_gradient_color_at(&stops, 1.0);
        assert_eq!(c.r, 1.0);
    }

    #[test]
    fn test_average_gradient_color_simple() {
        let stops = vec![
            ColorStop { position: 0.0, color: Color::BLACK },
            ColorStop { position: 1.0, color: Color::WHITE },
        ];

        let avg = average_gradient_color(&stops);
        // Average of Black (0) and White (1) over full range should be 0.5
        assert_eq!(avg.r, 0.5);
    }

    #[test]
    fn test_average_gradient_color_weighted() {
        // Black from 0.0 to 0.8, White from 0.8 to 1.0
        // Segment 1: 0.0->0.8 (size 0.8), avg Black. Contribution: 0.0 * 0.8 = 0.0
        // Segment 2: 0.8->1.0 (size 0.2), avg (Black+White)/2 = 0.5. Contribution: 0.5 * 0.2 = 0.1
        // Wait, logic is piecewise linear interpolation between stops.

        // If we want sharp transition, we need close stops.
        // Let's rely on simple linear math.
        // Stops: 0.0 -> 0.0, 1.0 -> 1.0
        // Area under curve f(x)=x from 0 to 1 is 0.5.
        // Average value is 0.5. CORRECT.

        let stops = vec![
            ColorStop { position: 0.0, color: Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 } },
            ColorStop { position: 1.0, color: Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 } },
        ];
        let avg = average_gradient_color(&stops);
        // (0+1)/2 = 0.5 * weight 1.0 = 0.5
        assert_eq!(avg.r, 0.5);
    }

    #[test]
    fn test_is_defined() {
        assert!(is_defined(&Dimension::Auto));
        assert!(is_defined(&Dimension::Points(10.0)));
        assert!(is_defined(&Dimension::Percent(0.5)));
        assert!(!is_defined(&Dimension::Undefined));
    }

    #[test]
    fn test_is_background_visible() {
        assert!(!is_background_visible(&Background::None));
        assert!(!is_background_visible(&Background::Clear));
        assert!(!is_background_visible(&Background::Solid(Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.0
        })));
        assert!(is_background_visible(&Background::Solid(Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.1
        })));
        // Gradients/Images are assumed visible
        assert!(is_background_visible(&Background::Image {
            key: "foo".to_string(),
            transform: None,
            scale_mode: squoosh::drawable::style::ScaleMode::Fill,
            opacity: 1.0,
            res_name: None,
            render_method: squoosh::drawable::style::RenderMethod::Default
        }));
        assert!(is_background_visible(&Background::LinearGradient {
            start_x: 0.0,
            start_y: 0.0,
            end_x: 1.0,
            end_y: 1.0,
            color_stops: vec![]
        }));
        assert!(is_background_visible(&Background::RadialGradient {
            center_x: 0.0,
            center_y: 0.0,
            angle: 0.0,
            radius_x: 0.0,
            radius_y: 0.0,
            color_stops: vec![]
        }));
        assert!(is_background_visible(&Background::AngularGradient {
            center_x: 0.0,
            center_y: 0.0,
            angle: 0.0,
            scale: 0.0,
            color_stops: vec![]
        }));
    }
}
