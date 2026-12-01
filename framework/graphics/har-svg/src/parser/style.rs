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

use super::gradient::SvgGradient;
use super::transform::parse_kurbo_transform;
use super::utils::{parse_non_negative_length, parse_opacity, parse_stroke_miterlimit, LengthAxis};
use super::{DrawState, ParseContext, SvgError};
use har_graphics_types::{Background, Color, ColorStop, WindingRule};

use std::str::FromStr;

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum SvgPaint {
    Solid {
        color: Color,
        opacity: f32,
    },
    LinearGradient {
        start_x: f32,
        start_y: f32,
        end_x: f32,
        end_y: f32,
        color_stops: Vec<ColorStop>,
        user_space: bool,
    },
    RadialGradient {
        center_x: f32,
        center_y: f32,
        radius: f32,
        color_stops: Vec<ColorStop>,
        user_space: bool,
    },
}

pub(crate) struct PresentationStyle {
    pub(crate) fill: Option<SvgPaint>,
    pub(crate) stroke_brush: Option<SvgPaint>,
    pub(crate) stroke_width: f32,
    pub(crate) winding_rule: WindingRule,
    pub(crate) transform: kurbo::Affine,
    pub(crate) opacity: f32,
    pub(crate) fill_opacity: f32,
    pub(crate) stroke_opacity: f32,
    pub(crate) line_cap: kurbo::Cap,
    pub(crate) line_join: kurbo::Join,
    pub(crate) miter_limit: f32,
}

impl PresentationStyle {
    pub(crate) fn new(state: &DrawState) -> Self {
        Self {
            fill: state.fill.clone(),
            stroke_brush: state.stroke_brush.clone(),
            stroke_width: state.stroke_width,
            winding_rule: state.winding_rule,
            transform: kurbo::Affine::IDENTITY,
            opacity: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            line_cap: state.line_cap,
            line_join: state.line_join,
            miter_limit: state.miter_limit,
        }
    }

    pub(crate) fn parse_attr(
        &mut self,
        key: &[u8],
        val_str: &str,
        context: &ParseContext,
    ) -> Result<bool, SvgError> {
        match key {
            b"fill" => self.fill = parse_svg_paint(val_str, context)?,
            b"stroke" => self.stroke_brush = parse_svg_paint(val_str, context)?,
            b"stroke-width" => {
                self.stroke_width = parse_non_negative_length(
                    val_str,
                    LengthAxis::Diagonal,
                    &context.current_viewport(),
                )?
            }
            b"fill-opacity" => self.fill_opacity = parse_opacity(val_str)?,
            b"stroke-opacity" => self.stroke_opacity = parse_opacity(val_str)?,
            b"fill-rule" => {
                self.winding_rule = match val_str {
                    "nonzero" => WindingRule::NonZero,
                    "evenodd" => WindingRule::EvenOdd,
                    _ => self.winding_rule,
                };
            }
            b"stroke-linecap" => {
                self.line_cap = match val_str {
                    "butt" => kurbo::Cap::Butt,
                    "round" => kurbo::Cap::Round,
                    "square" => kurbo::Cap::Square,
                    _ => self.line_cap,
                };
            }
            b"stroke-linejoin" => {
                self.line_join = match val_str {
                    "miter" => kurbo::Join::Miter,
                    "round" => kurbo::Join::Round,
                    "bevel" => kurbo::Join::Bevel,
                    _ => self.line_join,
                };
            }
            b"transform" => self.transform = parse_kurbo_transform(val_str)?,
            b"opacity" => self.opacity = parse_opacity(val_str)?,
            b"stroke-miterlimit" => {
                self.miter_limit = parse_stroke_miterlimit(val_str)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) fn finish(&mut self) {
        apply_paint_opacity(&mut self.fill, self.fill_opacity);
        apply_paint_opacity(&mut self.stroke_brush, self.stroke_opacity);
    }

    pub(crate) fn from_element(
        e: &quick_xml::events::BytesStart,
        state: &DrawState,
        context: &ParseContext,
    ) -> Result<Self, SvgError> {
        let mut style = Self::new(state);
        for attr in e.attributes() {
            let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
            let val_str = std::str::from_utf8(attr.value.as_ref())
                .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
            style.parse_attr(attr.key.0, val_str, context)?;
        }
        style.finish();
        Ok(style)
    }

    pub(crate) fn to_draw_state(&self, parent: &DrawState) -> DrawState {
        DrawState {
            transform: parent.transform * self.transform,
            opacity: parent.opacity,
            fill: self.fill.clone(),
            stroke_brush: self.stroke_brush.clone(),
            stroke_width: self.stroke_width,
            winding_rule: self.winding_rule,
            line_cap: self.line_cap,
            line_join: self.line_join,
            miter_limit: self.miter_limit,
        }
    }
}

pub(crate) fn apply_paint_opacity(paint: &mut Option<SvgPaint>, paint_opacity: f32) {
    if paint_opacity == 1.0 {
        return;
    }
    if let Some(bg) = paint {
        match bg {
            SvgPaint::Solid { opacity, .. } => {
                *opacity *= paint_opacity;
            }
            SvgPaint::LinearGradient { color_stops, .. } => {
                for stop in color_stops {
                    stop.opacity *= paint_opacity;
                }
            }
            SvgPaint::RadialGradient { color_stops, .. } => {
                for stop in color_stops {
                    stop.opacity *= paint_opacity;
                }
            }
        }
    }
}

pub(crate) fn parse_svg_paint(
    paint_str: &str,
    context: &ParseContext,
) -> Result<Option<SvgPaint>, SvgError> {
    let paint_str = paint_str.trim();
    if paint_str == "none" || paint_str.is_empty() {
        return Ok(None);
    }
    if let Some(id) = extract_url_id(paint_str) {
        if let Some(gradient) = context.gradients.get(id) {
            match gradient {
                SvgGradient::Linear(linear) => {
                    return Ok(Some(SvgPaint::LinearGradient {
                        start_x: linear.x1,
                        start_y: linear.y1,
                        end_x: linear.x2,
                        end_y: linear.y2,
                        color_stops: linear.stops.clone(),
                        user_space: linear.user_space,
                    }));
                }
                SvgGradient::Radial(radial) => {
                    if radial.r <= 0.0 {
                        // Fallback to Solid color of the last stop
                        if let Some(last_stop) = radial.stops.last() {
                            return Ok(Some(SvgPaint::Solid {
                                color: last_stop.color,
                                opacity: last_stop.opacity,
                            }));
                        } else {
                            return Ok(None);
                        }
                    }
                    return Ok(Some(SvgPaint::RadialGradient {
                        center_x: radial.cx,
                        center_y: radial.cy,
                        radius: radial.r,
                        color_stops: radial.stops.clone(),
                        user_space: radial.user_space,
                    }));
                }
            }
        }
        return Err(SvgError::GradientNotFound(id.to_string()));
    }
    let color =
        svgtypes::Color::from_str(paint_str).map_err(|e| SvgError::InvalidPaint(e.to_string()))?;
    let alpha = color.alpha as f32 / 255.0;
    Ok(Some(SvgPaint::Solid {
        color: Color {
            r: color.red as f32 / 255.0,
            g: color.green as f32 / 255.0,
            b: color.blue as f32 / 255.0,
            a: alpha,
        },
        opacity: 1.0,
    }))
}

pub(crate) fn resolve_paint(paint: &Option<SvgPaint>, bbox: kurbo::Rect) -> Option<Background> {
    let Some(paint) = paint else {
        return None;
    };
    match paint {
        SvgPaint::Solid { color, opacity } => {
            Some(Background::Solid { color: *color, opacity: *opacity })
        }
        SvgPaint::LinearGradient { start_x, start_y, end_x, end_y, color_stops, user_space } => {
            let (sx, sy, ex, ey) = if *user_space {
                let w = bbox.width() as f32;
                let h = bbox.height() as f32;
                if w > 0.0 && h > 0.0 {
                    (
                        (*start_x - bbox.x0 as f32) / w,
                        (*start_y - bbox.y0 as f32) / h,
                        (*end_x - bbox.x0 as f32) / w,
                        (*end_y - bbox.y0 as f32) / h,
                    )
                } else {
                    (*start_x, *start_y, *end_x, *end_y)
                }
            } else {
                (*start_x, *start_y, *end_x, *end_y)
            };
            Some(Background::LinearGradient {
                start_x: sx,
                start_y: sy,
                end_x: ex,
                end_y: ey,
                color_stops: color_stops.clone(),
            })
        }
        SvgPaint::RadialGradient { center_x, center_y, radius, color_stops, user_space } => {
            let (cx, cy, rx, ry) = if *user_space {
                let w = bbox.width() as f32;
                let h = bbox.height() as f32;
                if w > 0.0 && h > 0.0 {
                    (
                        (*center_x - bbox.x0 as f32) / w,
                        (*center_y - bbox.y0 as f32) / h,
                        *radius / w,
                        *radius / h,
                    )
                } else {
                    (*center_x, *center_y, *radius, *radius)
                }
            } else {
                (*center_x, *center_y, *radius, *radius)
            };
            Some(Background::RadialGradient {
                center_x: cx,
                center_y: cy,
                angle: 0.0,
                radius_x: rx,
                radius_y: ry,
                color_stops: color_stops.clone(),
            })
        }
    }
}

fn extract_url_id(paint_str: &str) -> Option<&str> {
    let paint_str = paint_str.trim();
    if !paint_str.starts_with("url(") || !paint_str.ends_with(')') {
        return None;
    }
    let inner = paint_str[4..paint_str.len() - 1].trim();
    let inner = if (inner.starts_with('\'') && inner.ends_with('\''))
        || (inner.starts_with('"') && inner.ends_with('"'))
    {
        if inner.len() < 2 {
            return None;
        }
        &inner[1..inner.len() - 1]
    } else {
        inner
    };
    let inner = inner.trim();
    inner.strip_prefix('#')
}
