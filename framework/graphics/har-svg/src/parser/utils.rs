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

use super::SvgError;
use har_graphics_types::{AffineTransform, PathCommand, Rect, VectorElement, VectorPathElement};
use std::collections::HashMap;
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CapturedElement {
    pub(crate) name: Vec<u8>,
    pub(crate) attributes: Vec<(Vec<u8>, Vec<u8>)>,
    pub(crate) children_xml: Vec<u8>,
}

pub(crate) fn validate_finite(val: f32) -> Result<f32, SvgError> {
    if val.is_finite() {
        Ok(val)
    } else {
        Err(SvgError::InvalidLength(format!("value is not finite: {}", val)))
    }
}

pub(crate) fn parse_polyline_points(points_str: &str) -> Result<kurbo::BezPath, SvgError> {
    for c in points_str.chars() {
        if !c.is_ascii_whitespace()
            && !c.is_ascii_digit()
            && c != '+'
            && c != '-'
            && c != '.'
            && c != ','
            && c != 'e'
            && c != 'E'
        {
            return Err(SvgError::InvalidLength(format!(
                "Invalid character in points string: {:?}",
                c
            )));
        }
    }

    let mut bez_path = kurbo::BezPath::new();
    let mut count = 0;
    for (x, y) in svgtypes::PointsParser::from(points_str) {
        let x = validate_finite(x as f32)?;
        let y = validate_finite(y as f32)?;
        if count == 0 {
            bez_path.move_to((x as f64, y as f64));
        } else {
            bez_path.line_to((x as f64, y as f64));
        }
        count += 1;
    }

    if count == 0 {
        return Err(SvgError::InvalidLength("polyline/polygon has no points".to_string()));
    }

    Ok(bez_path)
}

/// Specifies the coordinate axis context for resolving percentage length units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LengthAxis {
    Horizontal,
    Vertical,
    Diagonal,
}

/// Represents an SVG viewport's dimensions for coordinate space resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Viewport {
    pub width: f32,
    pub height: f32,
}

impl Viewport {
    pub fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    /// Computes the SVG normalized diagonal: sqrt((w^2 + h^2) / 2).
    pub fn diagonal(&self) -> f32 {
        ((self.width * self.width + self.height * self.height) / 2.0).sqrt()
    }
}

impl Default for Viewport {
    fn default() -> Self {
        // Standard SVG user agent fallback viewport when no dimensions are established.
        Self::new(300.0, 150.0)
    }
}

/// Intermediate coordinate representation during gradient attribute parsing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GradientCoord {
    pub raw_val: f32,
    pub is_percentage: bool,
    pub unit: svgtypes::LengthUnit,
}

/// Standard CSS / SVG 1.1 DPI (dots per inch).
///
/// Physical units (`in`, `cm`, `mm`, `pt`, `pc`) are converted to pixels assuming a
/// standard resolution of 96 pixels per inch, as defined by CSS/SVG 1.1 specifications
/// (`1in = 96px`, `1cm = 96/2.54px`, `1mm = 96/25.4px`, `1pt = 96/72px`, `1pc = 16px`).
/// Custom/device DPI mixing is deliberately deferred to avoid additional
/// parameterization complexity when resolving static layouts.
pub(crate) const DEFAULT_DPI: f32 = 96.0;

/// Resolves an SVG length unit and numeric value into standard CSS/SVG pixels.
///
/// Uses [DEFAULT_DPI] (`96.0`) for physical units, standard base font sizes
/// for font-relative units (`1em = 16px`, `1ex = 8px`), and the provided
/// [Viewport] and [LengthAxis] for percentage units.
pub(crate) fn resolve_unit_to_pixels(
    num: f32,
    unit: svgtypes::LengthUnit,
    axis: LengthAxis,
    viewport: &Viewport,
) -> f32 {
    match unit {
        svgtypes::LengthUnit::None | svgtypes::LengthUnit::Px => num,
        svgtypes::LengthUnit::In => num * DEFAULT_DPI,
        svgtypes::LengthUnit::Cm => num * (DEFAULT_DPI / 2.54),
        svgtypes::LengthUnit::Mm => num * (DEFAULT_DPI / 25.4),
        svgtypes::LengthUnit::Pt => num * (DEFAULT_DPI / 72.0),
        svgtypes::LengthUnit::Pc => num * (DEFAULT_DPI / 6.0),
        svgtypes::LengthUnit::Em => num * 16.0,
        svgtypes::LengthUnit::Ex => num * 8.0,
        svgtypes::LengthUnit::Percent => {
            let frac = num / 100.0;
            match axis {
                LengthAxis::Horizontal => frac * viewport.width,
                LengthAxis::Vertical => frac * viewport.height,
                LengthAxis::Diagonal => frac * viewport.diagonal(),
            }
        }
    }
}

pub(crate) fn parse_length(
    val: &str,
    axis: LengthAxis,
    viewport: &Viewport,
) -> Result<f32, SvgError> {
    let len =
        svgtypes::Length::from_str(val).map_err(|e| SvgError::InvalidLength(e.to_string()))?;
    let pixels = resolve_unit_to_pixels(len.number as f32, len.unit, axis, viewport);
    validate_finite(pixels)
}

pub(crate) fn parse_non_negative_length(
    val: &str,
    axis: LengthAxis,
    viewport: &Viewport,
) -> Result<f32, SvgError> {
    let len = parse_length(val, axis, viewport)?;
    if len < 0.0 {
        return Err(SvgError::InvalidLength(format!("negative length: {}", len)));
    }
    Ok(len)
}

pub(crate) fn parse_gradient_coord(val: &str) -> Result<GradientCoord, SvgError> {
    let len =
        svgtypes::Length::from_str(val).map_err(|e| SvgError::InvalidLength(e.to_string()))?;
    Ok(GradientCoord {
        raw_val: len.number as f32,
        is_percentage: len.unit == svgtypes::LengthUnit::Percent,
        unit: len.unit,
    })
}

pub(crate) fn resolve_gradient_coord(
    coord: GradientCoord,
    axis: LengthAxis,
    viewport: &Viewport,
    user_space: bool,
) -> Result<f32, SvgError> {
    if user_space {
        let pixels = resolve_unit_to_pixels(coord.raw_val, coord.unit, axis, viewport);
        validate_finite(pixels)
    } else {
        let res = if coord.is_percentage { coord.raw_val / 100.0 } else { coord.raw_val };
        validate_finite(res)
    }
}

pub(crate) fn parse_opacity(val: &str) -> Result<f32, SvgError> {
    let parsed = val
        .trim()
        .parse::<f32>()
        .map_err(|e| SvgError::InvalidPaint(format!("Invalid opacity float: {}", e)))?;
    if !parsed.is_finite() {
        return Err(SvgError::InvalidPaint(format!("Opacity is not finite: {}", parsed)));
    }
    Ok(parsed.clamp(0.0, 1.0))
}

pub(crate) fn parse_stroke_miterlimit(val: &str) -> Result<f32, SvgError> {
    let parsed = val
        .trim()
        .parse::<f32>()
        .map_err(|e| SvgError::InvalidPaint(format!("Invalid stroke-miterlimit float: {}", e)))?;
    if !parsed.is_finite() || parsed < 1.0 {
        return Err(SvgError::InvalidPaint(format!(
            "stroke-miterlimit must be finite & >= 1.0, got: {}",
            parsed
        )));
    }
    Ok(parsed)
}

pub(crate) fn parse_percentage_or_number(val: &str) -> Result<f32, SvgError> {
    let val = val.trim();
    let num = if let Some(stripped) = val.strip_suffix('%') {
        let pct = stripped.parse::<f32>().map_err(|e| SvgError::InvalidLength(e.to_string()))?;
        pct / 100.0
    } else {
        val.parse::<f32>().map_err(|e| SvgError::InvalidLength(e.to_string()))?
    };
    validate_finite(num)
}

pub(crate) fn affine_to_transform(affine: kurbo::Affine) -> Result<AffineTransform, SvgError> {
    let coeffs = affine.as_coeffs();
    for (i, &c) in coeffs.iter().enumerate() {
        let val = c as f32;
        if !val.is_finite() {
            return Err(SvgError::InvalidTransform(format!(
                "Affine coefficient is not finite: coeffs[{}] = {}",
                i, val
            )));
        }
    }
    Ok(AffineTransform {
        m11: coeffs[0] as f32,
        m12: coeffs[1] as f32,
        m21: coeffs[2] as f32,
        m22: coeffs[3] as f32,
        m31: coeffs[4] as f32,
        m32: coeffs[5] as f32,
    })
}

pub(crate) fn skip_to_end_of_element(
    reader: &mut quick_xml::Reader<&[u8]>,
    name: &[u8],
) -> Result<(), SvgError> {
    let mut depth = 1;
    loop {
        match reader.read_event() {
            Ok(event) => match &event {
                quick_xml::events::Event::Start(e) if e.name().0 == name => depth += 1,
                quick_xml::events::Event::End(e) if e.name().0 == name => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                quick_xml::events::Event::Eof => {
                    return Err(SvgError::MalformedSvg(
                        "Unexpected EOF while skipping element".to_string(),
                    ));
                }
                _ => {}
            },
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
        }
    }
    Ok(())
}

pub(crate) fn read_to_end_of_element(
    reader: &mut quick_xml::Reader<&[u8]>,
    name: &[u8],
) -> Result<Vec<u8>, SvgError> {
    let mut buf = Vec::new();
    let mut writer = quick_xml::Writer::new(&mut buf);
    let mut depth = 1;
    loop {
        match reader.read_event() {
            Ok(event) => {
                match &event {
                    quick_xml::events::Event::Start(e) if e.name().0 == name => depth += 1,
                    quick_xml::events::Event::End(e) if e.name().0 == name => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    quick_xml::events::Event::Eof => {
                        return Err(SvgError::MalformedSvg(
                            "Unexpected EOF while capturing element".to_string(),
                        ));
                    }
                    _ => {}
                }
                writer.write_event(event).map_err(|e| SvgError::XmlError(e.to_string()))?;
            }
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
        }
    }
    Ok(buf)
}

pub(crate) fn get_id_attribute(e: &quick_xml::events::BytesStart) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.0 == b"id" {
            if let Ok(val_str) = std::str::from_utf8(attr.value.as_ref()) {
                return Some(val_str.to_string());
            }
        }
    }
    None
}

pub(crate) fn capture_attributes(e: &quick_xml::events::BytesStart) -> Vec<(Vec<u8>, Vec<u8>)> {
    e.attributes()
        .filter_map(|a| {
            a.ok().map(|attr| {
                let val = attr
                    .unescape_value()
                    .map(|v| v.as_bytes().to_vec())
                    .unwrap_or_else(|_| attr.value.to_vec());
                (attr.key.0.to_vec(), val)
            })
        })
        .collect()
}

pub(crate) fn is_drawable_element(name: &[u8]) -> bool {
    matches!(
        name,
        b"g" | b"rect"
            | b"circle"
            | b"ellipse"
            | b"line"
            | b"polyline"
            | b"polygon"
            | b"path"
            | b"use"
            | b"svg"
    )
}

pub(crate) fn index_nested_ids(
    xml_data: &[u8],
    defs_elements: &mut HashMap<String, CapturedElement>,
) -> Result<(), SvgError> {
    if xml_data.is_empty() {
        return Ok(());
    }
    let mut reader = quick_xml::Reader::from_reader(xml_data);
    reader.config_mut().trim_text(true);

    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(ref e)) => {
                let name = e.name().0;
                if is_drawable_element(name) {
                    if let Some(id) = get_id_attribute(e) {
                        let children_xml = read_to_end_of_element(&mut reader, name)?;
                        let attributes = capture_attributes(e);
                        let captured = CapturedElement {
                            name: name.to_vec(),
                            attributes,
                            children_xml: children_xml.clone(),
                        };
                        defs_elements.insert(id.clone(), captured);
                        index_nested_ids(&children_xml, defs_elements)?;
                    }
                }
            }
            Ok(quick_xml::events::Event::Empty(ref e)) => {
                let name = e.name().0;
                if is_drawable_element(name) {
                    if let Some(id) = get_id_attribute(e) {
                        let attributes = capture_attributes(e);
                        defs_elements.insert(
                            id,
                            CapturedElement {
                                name: name.to_vec(),
                                attributes,
                                children_xml: Vec::new(),
                            },
                        );
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
            _ => {}
        }
    }
    Ok(())
}

/// Computes the SVG 1.1 `viewBox` transformation matrix (`kurbo::Affine`) mapping
/// user space coordinates to viewport coordinates.
///
/// Handles uniform scaling (`meet` and `slice`), non-uniform scaling (`none`),
/// and all nine alignment combinations (`XMin`/`XMid`/`XMax` by
/// `YMin`/`YMid`/`YMax`) according to `preserveAspectRatio`.
///
/// Returns an error if the `viewBox` dimensions are not strictly positive or if
/// any coordinates/dimensions are non-finite.
pub(crate) fn compute_viewbox_transform(
    vb: &svgtypes::ViewBox,
    vp_w: f64,
    vp_h: f64,
    aspect_ratio: svgtypes::AspectRatio,
) -> Result<kurbo::Affine, SvgError> {
    validate_finite(vb.x as f32)?;
    validate_finite(vb.y as f32)?;
    let vw = validate_finite(vb.w as f32)?;
    let vh = validate_finite(vb.h as f32)?;
    validate_finite(vp_w as f32)?;
    validate_finite(vp_h as f32)?;

    if vw <= 0.0 || vh <= 0.0 {
        return Err(SvgError::MalformedSvg(format!(
            "viewBox width/height must be positive: w={}, h={}",
            vb.w, vb.h
        )));
    }
    if vp_w <= 0.0 || vp_h <= 0.0 {
        return Ok(kurbo::Affine::IDENTITY);
    }
    let s_x = vp_w / vb.w;
    let s_y = vp_h / vb.h;

    if aspect_ratio.align == svgtypes::Align::None {
        return Ok(
            kurbo::Affine::scale_non_uniform(s_x, s_y) * kurbo::Affine::translate((-vb.x, -vb.y))
        );
    }

    let s = if aspect_ratio.slice { s_x.max(s_y) } else { s_x.min(s_y) };

    let scaled_w = vb.w * s;
    let scaled_h = vb.h * s;

    let t_x = match aspect_ratio.align {
        svgtypes::Align::XMinYMin | svgtypes::Align::XMinYMid | svgtypes::Align::XMinYMax => 0.0,
        svgtypes::Align::XMidYMin | svgtypes::Align::XMidYMid | svgtypes::Align::XMidYMax => {
            (vp_w - scaled_w) / 2.0
        }
        svgtypes::Align::XMaxYMin | svgtypes::Align::XMaxYMid | svgtypes::Align::XMaxYMax => {
            vp_w - scaled_w
        }
        svgtypes::Align::None => 0.0,
    };

    let t_y = match aspect_ratio.align {
        svgtypes::Align::XMinYMin | svgtypes::Align::XMidYMin | svgtypes::Align::XMaxYMin => 0.0,
        svgtypes::Align::XMinYMid | svgtypes::Align::XMidYMid | svgtypes::Align::XMaxYMid => {
            (vp_h - scaled_h) / 2.0
        }
        svgtypes::Align::XMinYMax | svgtypes::Align::XMidYMax | svgtypes::Align::XMaxYMax => {
            vp_h - scaled_h
        }
        svgtypes::Align::None => 0.0,
    };

    Ok(kurbo::Affine::translate((t_x, t_y))
        * kurbo::Affine::scale(s)
        * kurbo::Affine::translate((-vb.x, -vb.y)))
}

struct GroupBoundsTracker {
    push_index: usize,
    opacity: f32,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

fn expand_path_bounds(
    path_elem: &VectorPathElement,
    min_x: &mut f32,
    min_y: &mut f32,
    max_x: &mut f32,
    max_y: &mut f32,
) {
    let path_for_bounds =
        if path_elem.path.is_empty() { &path_elem.stroke[..] } else { &path_elem.path[..] };
    let stroke_pad = if path_elem.stroke_brush.is_some() || !path_elem.stroke.is_empty() {
        path_elem.stroke_width * 0.5
    } else {
        0.0
    };
    for p in path_for_bounds.iter().chain(path_elem.stroke.iter()) {
        for cmd in &p.commands {
            let mut add_pt = |x: f32, y: f32| {
                let tx = path_elem.transform.m11 * x
                    + path_elem.transform.m21 * y
                    + path_elem.transform.m31;
                let ty = path_elem.transform.m12 * x
                    + path_elem.transform.m22 * y
                    + path_elem.transform.m32;
                *min_x = (*min_x).min(tx - stroke_pad);
                *max_x = (*max_x).max(tx + stroke_pad);
                *min_y = (*min_y).min(ty - stroke_pad);
                *max_y = (*max_y).max(ty + stroke_pad);
            };
            match cmd {
                PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } => {
                    add_pt(*x, *y);
                }
                PathCommand::QuadTo { px, py, x, y } => {
                    add_pt(*px, *py);
                    add_pt(*x, *y);
                }
                PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                    add_pt(*p1_x, *p1_y);
                    add_pt(*p2_x, *p2_y);
                    add_pt(*x, *y);
                }
                PathCommand::Close => {}
            }
        }
    }
}

pub(crate) fn finalize_group_bounds(elements: &mut [VectorElement], canvas_bounds: Option<Rect>) {
    let mut group_stack: Vec<GroupBoundsTracker> = Vec::new();

    for i in 0..elements.len() {
        match &elements[i] {
            VectorElement::PushGroup { opacity, .. } => {
                group_stack.push(GroupBoundsTracker {
                    push_index: i,
                    opacity: *opacity,
                    min_x: f32::MAX,
                    min_y: f32::MAX,
                    max_x: f32::MIN,
                    max_y: f32::MIN,
                });
            }
            VectorElement::Path(path_elem) => {
                if !group_stack.is_empty() {
                    let mut p_min_x = f32::MAX;
                    let mut p_min_y = f32::MAX;
                    let mut p_max_x = f32::MIN;
                    let mut p_max_y = f32::MIN;
                    expand_path_bounds(
                        path_elem,
                        &mut p_min_x,
                        &mut p_min_y,
                        &mut p_max_x,
                        &mut p_max_y,
                    );
                    if p_min_x <= p_max_x && p_min_y <= p_max_y {
                        for tracker in group_stack.iter_mut() {
                            tracker.min_x = tracker.min_x.min(p_min_x);
                            tracker.max_x = tracker.max_x.max(p_max_x);
                            tracker.min_y = tracker.min_y.min(p_min_y);
                            tracker.max_y = tracker.max_y.max(p_max_y);
                        }
                    }
                }
            }
            VectorElement::PopGroup => {
                if let Some(tracker) = group_stack.pop() {
                    let bounds = if tracker.min_x <= tracker.max_x && tracker.min_y <= tracker.max_y
                    {
                        if let Some(cb) = canvas_bounds {
                            let x0 = tracker.min_x.max(cb.x);
                            let y0 = tracker.min_y.max(cb.y);
                            let x1 = tracker.max_x.min(cb.x + cb.width);
                            let y1 = tracker.max_y.min(cb.y + cb.height);
                            if x0 < x1 && y0 < y1 {
                                Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
                            } else {
                                Some(cb)
                            }
                        } else {
                            Some(Rect::new(
                                tracker.min_x,
                                tracker.min_y,
                                tracker.max_x - tracker.min_x,
                                tracker.max_y - tracker.min_y,
                            ))
                        }
                    } else {
                        canvas_bounds
                    };
                    elements[tracker.push_index] =
                        VectorElement::PushGroup { opacity: tracker.opacity, bounds };
                }
            }
        }
    }
}
