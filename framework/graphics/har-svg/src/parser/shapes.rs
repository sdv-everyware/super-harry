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

use super::style::{resolve_paint, PresentationStyle};
use super::utils::{
    affine_to_transform, parse_length, parse_non_negative_length, parse_polyline_points,
    validate_finite, LengthAxis,
};
use super::{DrawState, ParseContext, SvgError};
use har_graphics_types::{
    AffineTransform, PathCommand, PathElement, VectorPathElement, WindingRule,
};
use kurbo::Shape;

pub(crate) fn parse_rect(
    e: &quick_xml::events::BytesStart,
    state: &DrawState,
    context: &ParseContext,
) -> Result<VectorPathElement, SvgError> {
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut w = 0.0f32;
    let mut h = 0.0f32;
    let mut rx = 0.0f32;
    let mut ry = 0.0f32;
    let mut style = PresentationStyle::new(state);

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"x" => x = parse_length(val_str, LengthAxis::Horizontal, &context.current_viewport())?,
            b"y" => y = parse_length(val_str, LengthAxis::Vertical, &context.current_viewport())?,
            b"width" => {
                w = parse_non_negative_length(
                    val_str,
                    LengthAxis::Horizontal,
                    &context.current_viewport(),
                )?
            }
            b"height" => {
                h = parse_non_negative_length(
                    val_str,
                    LengthAxis::Vertical,
                    &context.current_viewport(),
                )?
            }
            b"rx" => {
                rx = parse_non_negative_length(
                    val_str,
                    LengthAxis::Horizontal,
                    &context.current_viewport(),
                )?
            }
            b"ry" => {
                ry = parse_non_negative_length(
                    val_str,
                    LengthAxis::Vertical,
                    &context.current_viewport(),
                )?
            }
            key => {
                style.parse_attr(key, val_str, context)?;
            }
        }
    }
    style.finish();

    if w == 0.0 || h == 0.0 {
        return Ok(VectorPathElement {
            path: Vec::new(),
            stroke: Vec::new(),
            fill: None,
            stroke_brush: None,
            stroke_width: 0.0,
            transform: AffineTransform::identity(),
            opacity: 0.0,
        });
    }

    let bez_path = if rx > 0.0 || ry > 0.0 {
        // TODO(534592759): Support elliptical corners. Currently we only use one radius (rx)
        // because kurbo::RoundedRect only supports circular corners (single radius per corner).
        // To support elliptical corners (different rx and ry), we would need to construct
        // the path manually using lines and arcs (kurbo::BezPath).
        let rx = if rx > 0.0 { rx } else { ry };
        kurbo::Rect::new(x as f64, y as f64, x as f64 + w as f64, y as f64 + h as f64)
            .to_rounded_rect(rx as f64)
            .to_path(0.1)
    } else {
        kurbo::Rect::new(x as f64, y as f64, x as f64 + w as f64, y as f64 + h as f64).to_path(0.1)
    };

    let bbox = kurbo::Shape::bounding_box(&bez_path);
    let fill = resolve_paint(&style.fill, bbox);
    let stroke_brush = resolve_paint(&style.stroke_brush, bbox);

    let mut path_el = convert_bezpath_to_path_element(bez_path)?;
    path_el.winding_rule = style.winding_rule;

    let final_transform = state.transform * style.transform;
    let final_opacity = state.opacity * style.opacity;

    let stroke_path = if stroke_brush.is_some() {
        stroke_path(
            std::slice::from_ref(&path_el),
            style.stroke_width,
            style.line_cap,
            style.line_join,
            style.miter_limit,
        )
    } else {
        Vec::new()
    };

    Ok(VectorPathElement {
        path: if fill.is_some() { vec![path_el] } else { Vec::new() },
        stroke: stroke_path,
        fill,
        stroke_brush,
        stroke_width: style.stroke_width,
        transform: affine_to_transform(final_transform)?,
        opacity: final_opacity,
    })
}

pub(crate) fn parse_circle(
    e: &quick_xml::events::BytesStart,
    state: &DrawState,
    context: &ParseContext,
) -> Result<VectorPathElement, SvgError> {
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut r = 0.0f32;
    let mut style = PresentationStyle::new(state);

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"cx" => {
                cx = parse_length(val_str, LengthAxis::Horizontal, &context.current_viewport())?
            }
            b"cy" => cy = parse_length(val_str, LengthAxis::Vertical, &context.current_viewport())?,
            b"r" => {
                r = parse_non_negative_length(
                    val_str,
                    LengthAxis::Diagonal,
                    &context.current_viewport(),
                )?
            }
            key => {
                style.parse_attr(key, val_str, context)?;
            }
        }
    }
    style.finish();

    if r == 0.0 {
        return Ok(VectorPathElement {
            path: Vec::new(),
            stroke: Vec::new(),
            fill: None,
            stroke_brush: None,
            stroke_width: 0.0,
            transform: AffineTransform::identity(),
            opacity: 0.0,
        });
    }

    let bez_path = kurbo::Circle::new((cx as f64, cy as f64), r as f64).to_path(0.1);
    let bbox = kurbo::Shape::bounding_box(&bez_path);
    let fill = resolve_paint(&style.fill, bbox);
    let stroke_brush = resolve_paint(&style.stroke_brush, bbox);

    let mut path_el = convert_bezpath_to_path_element(bez_path)?;
    path_el.winding_rule = style.winding_rule;

    let final_transform = state.transform * style.transform;
    let final_opacity = state.opacity * style.opacity;

    let stroke_path = if stroke_brush.is_some() {
        stroke_path(
            std::slice::from_ref(&path_el),
            style.stroke_width,
            style.line_cap,
            style.line_join,
            style.miter_limit,
        )
    } else {
        Vec::new()
    };

    Ok(VectorPathElement {
        path: if fill.is_some() { vec![path_el] } else { Vec::new() },
        stroke: stroke_path,
        fill,
        stroke_brush,
        stroke_width: style.stroke_width,
        transform: affine_to_transform(final_transform)?,
        opacity: final_opacity,
    })
}

pub(crate) fn parse_ellipse(
    e: &quick_xml::events::BytesStart,
    state: &DrawState,
    context: &ParseContext,
) -> Result<VectorPathElement, SvgError> {
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut rx = 0.0f32;
    let mut ry = 0.0f32;
    let mut style = PresentationStyle::new(state);

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"cx" => {
                cx = parse_length(val_str, LengthAxis::Horizontal, &context.current_viewport())?
            }
            b"cy" => cy = parse_length(val_str, LengthAxis::Vertical, &context.current_viewport())?,
            b"rx" => {
                rx = parse_non_negative_length(
                    val_str,
                    LengthAxis::Horizontal,
                    &context.current_viewport(),
                )?
            }
            b"ry" => {
                ry = parse_non_negative_length(
                    val_str,
                    LengthAxis::Vertical,
                    &context.current_viewport(),
                )?
            }
            key => {
                style.parse_attr(key, val_str, context)?;
            }
        }
    }
    style.finish();

    if rx == 0.0 || ry == 0.0 {
        return Ok(VectorPathElement {
            path: Vec::new(),
            stroke: Vec::new(),
            fill: None,
            stroke_brush: None,
            stroke_width: 0.0,
            transform: AffineTransform::identity(),
            opacity: 0.0,
        });
    }

    let bez_path =
        kurbo::Ellipse::new((cx as f64, cy as f64), (rx as f64, ry as f64), 0.0).to_path(0.1);
    let bbox = kurbo::Shape::bounding_box(&bez_path);
    let fill = resolve_paint(&style.fill, bbox);
    let stroke_brush = resolve_paint(&style.stroke_brush, bbox);

    let mut path_el = convert_bezpath_to_path_element(bez_path)?;
    path_el.winding_rule = style.winding_rule;

    let final_transform = state.transform * style.transform;
    let final_opacity = state.opacity * style.opacity;

    let stroke_path = if stroke_brush.is_some() {
        stroke_path(
            std::slice::from_ref(&path_el),
            style.stroke_width,
            style.line_cap,
            style.line_join,
            style.miter_limit,
        )
    } else {
        Vec::new()
    };

    Ok(VectorPathElement {
        path: if fill.is_some() { vec![path_el] } else { Vec::new() },
        stroke: stroke_path,
        fill,
        stroke_brush,
        stroke_width: style.stroke_width,
        transform: affine_to_transform(final_transform)?,
        opacity: final_opacity,
    })
}

pub(crate) fn parse_line(
    e: &quick_xml::events::BytesStart,
    state: &DrawState,
    context: &ParseContext,
) -> Result<VectorPathElement, SvgError> {
    let mut x1 = 0.0f32;
    let mut y1 = 0.0f32;
    let mut x2 = 0.0f32;
    let mut y2 = 0.0f32;
    let mut style = PresentationStyle::new(state);

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"x1" => {
                x1 = parse_length(val_str, LengthAxis::Horizontal, &context.current_viewport())?
            }
            b"y1" => y1 = parse_length(val_str, LengthAxis::Vertical, &context.current_viewport())?,
            b"x2" => {
                x2 = parse_length(val_str, LengthAxis::Horizontal, &context.current_viewport())?
            }
            b"y2" => y2 = parse_length(val_str, LengthAxis::Vertical, &context.current_viewport())?,
            key => {
                style.parse_attr(key, val_str, context)?;
            }
        }
    }
    style.finish();

    let bez_path = kurbo::Line::new((x1 as f64, y1 as f64), (x2 as f64, y2 as f64)).to_path(0.1);
    let bbox = kurbo::Shape::bounding_box(&bez_path);
    let stroke_brush = resolve_paint(&style.stroke_brush, bbox);

    let path_el = convert_bezpath_to_path_element(bez_path)?;

    let final_transform = state.transform * style.transform;
    let final_opacity = state.opacity * style.opacity;

    let stroke_path = if stroke_brush.is_some() {
        stroke_path(
            std::slice::from_ref(&path_el),
            style.stroke_width,
            style.line_cap,
            style.line_join,
            style.miter_limit,
        )
    } else {
        Vec::new()
    };

    Ok(VectorPathElement {
        path: Vec::new(),
        stroke: stroke_path,
        fill: None,
        stroke_brush,
        stroke_width: style.stroke_width,
        transform: affine_to_transform(final_transform)?,
        opacity: final_opacity,
    })
}

pub(crate) fn parse_polyline(
    e: &quick_xml::events::BytesStart,
    state: &DrawState,
    context: &ParseContext,
    close: bool,
) -> Result<VectorPathElement, SvgError> {
    let mut points_str = String::new();
    let mut style = PresentationStyle::new(state);

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"points" => points_str = val_str.to_string(),
            key => {
                style.parse_attr(key, val_str, context)?;
            }
        }
    }
    style.finish();

    let mut bez_path = parse_polyline_points(&points_str)?;
    if close {
        bez_path.close_path();
    }

    let bbox = kurbo::Shape::bounding_box(&bez_path);
    let fill = resolve_paint(&style.fill, bbox);
    let stroke_brush = resolve_paint(&style.stroke_brush, bbox);

    let mut path_el = convert_bezpath_to_path_element(bez_path)?;
    path_el.winding_rule = style.winding_rule;

    let final_transform = state.transform * style.transform;
    let final_opacity = state.opacity * style.opacity;

    let stroke_path = if stroke_brush.is_some() {
        stroke_path(
            std::slice::from_ref(&path_el),
            style.stroke_width,
            style.line_cap,
            style.line_join,
            style.miter_limit,
        )
    } else {
        Vec::new()
    };

    Ok(VectorPathElement {
        path: if fill.is_some() { vec![path_el.clone()] } else { Vec::new() },
        stroke: stroke_path,
        fill,
        stroke_brush,
        stroke_width: style.stroke_width,
        transform: affine_to_transform(final_transform)?,
        opacity: final_opacity,
    })
}

pub(crate) fn parse_path(
    e: &quick_xml::events::BytesStart,
    state: &DrawState,
    context: &ParseContext,
) -> Result<VectorPathElement, SvgError> {
    let mut d_str = String::new();
    let mut style = PresentationStyle::new(state);

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"d" => d_str = val_str.to_string(),
            key => {
                style.parse_attr(key, val_str, context)?;
            }
        }
    }
    style.finish();

    if d_str.trim().is_empty() {
        let final_transform = state.transform * style.transform;
        let final_opacity = state.opacity * style.opacity;
        return Ok(VectorPathElement {
            path: Vec::new(),
            stroke: Vec::new(),
            fill: None,
            stroke_brush: None,
            stroke_width: style.stroke_width,
            transform: affine_to_transform(final_transform)?,
            opacity: final_opacity,
        });
    }

    let bez_path =
        kurbo::BezPath::from_svg(&d_str).map_err(|e| SvgError::PathError(e.to_string()))?;
    let bbox = kurbo::Shape::bounding_box(&bez_path);
    let fill = resolve_paint(&style.fill, bbox);
    let stroke_brush = resolve_paint(&style.stroke_brush, bbox);

    let mut path_el = convert_bezpath_to_path_element(bez_path)?;
    path_el.winding_rule = style.winding_rule;

    let final_transform = state.transform * style.transform;
    let final_opacity = state.opacity * style.opacity;

    let stroke_path = if stroke_brush.is_some() {
        stroke_path(
            std::slice::from_ref(&path_el),
            style.stroke_width,
            style.line_cap,
            style.line_join,
            style.miter_limit,
        )
    } else {
        Vec::new()
    };

    Ok(VectorPathElement {
        path: if fill.is_some() { vec![path_el.clone()] } else { Vec::new() },
        stroke: stroke_path,
        fill,
        stroke_brush,
        stroke_width: style.stroke_width,
        transform: affine_to_transform(final_transform)?,
        opacity: final_opacity,
    })
}

pub(crate) fn convert_bezpath_to_path_element(
    bez_path: kurbo::BezPath,
) -> Result<PathElement, SvgError> {
    let mut commands = Vec::new();
    for el in bez_path.iter() {
        match el {
            kurbo::PathEl::MoveTo(p) => {
                let x = validate_finite(p.x as f32)?;
                let y = validate_finite(p.y as f32)?;
                commands.push(PathCommand::MoveTo { x, y });
            }
            kurbo::PathEl::LineTo(p) => {
                let x = validate_finite(p.x as f32)?;
                let y = validate_finite(p.y as f32)?;
                commands.push(PathCommand::LineTo { x, y });
            }
            kurbo::PathEl::QuadTo(p1, p) => {
                let px = validate_finite(p1.x as f32)?;
                let py = validate_finite(p1.y as f32)?;
                let x = validate_finite(p.x as f32)?;
                let y = validate_finite(p.y as f32)?;
                commands.push(PathCommand::QuadTo { px, py, x, y });
            }
            kurbo::PathEl::CurveTo(p1, p2, p) => {
                let p1_x = validate_finite(p1.x as f32)?;
                let p1_y = validate_finite(p1.y as f32)?;
                let p2_x = validate_finite(p2.x as f32)?;
                let p2_y = validate_finite(p2.y as f32)?;
                let x = validate_finite(p.x as f32)?;
                let y = validate_finite(p.y as f32)?;
                commands.push(PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y });
            }
            kurbo::PathEl::ClosePath => {
                commands.push(PathCommand::Close);
            }
        }
    }
    Ok(PathElement { commands, winding_rule: WindingRule::NonZero })
}

pub(crate) fn stroke_path(
    path_els: &[PathElement],
    stroke_width: f32,
    line_cap: kurbo::Cap,
    line_join: kurbo::Join,
    miter_limit: f32,
) -> Vec<PathElement> {
    let mut bez_path = kurbo::BezPath::new();
    for path_el in path_els {
        for command in &path_el.commands {
            match command {
                PathCommand::MoveTo { x, y } => {
                    bez_path.move_to(kurbo::Point::new(*x as f64, *y as f64));
                }
                PathCommand::LineTo { x, y } => {
                    bez_path.line_to(kurbo::Point::new(*x as f64, *y as f64));
                }
                PathCommand::QuadTo { px, py, x, y } => {
                    bez_path.quad_to(
                        kurbo::Point::new(*px as f64, *py as f64),
                        kurbo::Point::new(*x as f64, *y as f64),
                    );
                }
                PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                    bez_path.curve_to(
                        kurbo::Point::new(*p1_x as f64, *p1_y as f64),
                        kurbo::Point::new(*p2_x as f64, *p2_y as f64),
                        kurbo::Point::new(*x as f64, *y as f64),
                    );
                }
                PathCommand::Close => {
                    bez_path.close_path();
                }
            }
        }
    }

    let stroke_style = kurbo::Stroke {
        width: stroke_width as f64,
        join: line_join,
        start_cap: line_cap,
        end_cap: line_cap,
        miter_limit: miter_limit as f64,
        ..Default::default()
    };

    let stroked_path = kurbo::stroke(&bez_path, &stroke_style, &kurbo::StrokeOpts::default(), 0.1);

    let mut commands = Vec::new();
    for el in stroked_path.elements() {
        match el {
            kurbo::PathEl::MoveTo(p) => {
                commands.push(PathCommand::MoveTo { x: p.x as f32, y: p.y as f32 });
            }
            kurbo::PathEl::LineTo(p) => {
                commands.push(PathCommand::LineTo { x: p.x as f32, y: p.y as f32 });
            }
            kurbo::PathEl::QuadTo(p0, p1) => {
                commands.push(PathCommand::QuadTo {
                    px: p0.x as f32,
                    py: p0.y as f32,
                    x: p1.x as f32,
                    y: p1.y as f32,
                });
            }
            kurbo::PathEl::CurveTo(p0, p1, p2) => {
                commands.push(PathCommand::CubicTo {
                    p1_x: p0.x as f32,
                    p1_y: p0.y as f32,
                    p2_x: p1.x as f32,
                    p2_y: p1.y as f32,
                    x: p2.x as f32,
                    y: p2.y as f32,
                });
            }
            kurbo::PathEl::ClosePath => {
                commands.push(PathCommand::Close);
            }
        }
    }

    vec![PathElement { commands, winding_rule: WindingRule::NonZero }]
}
