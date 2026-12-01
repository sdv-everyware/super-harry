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

use super::utils::{
    parse_gradient_coord, parse_opacity, parse_percentage_or_number, resolve_gradient_coord,
    GradientCoord, LengthAxis,
};
use super::{ParseContext, SvgError};
use har_graphics_types::{Color, ColorStop};
use std::str::FromStr;

pub(crate) enum SvgGradient {
    Linear(LinearGradient),
    Radial(RadialGradient),
}

pub(crate) struct LinearGradient {
    pub(crate) x1: f32,
    pub(crate) y1: f32,
    pub(crate) x2: f32,
    pub(crate) y2: f32,
    pub(crate) stops: Vec<ColorStop>,
    pub(crate) user_space: bool,
}

pub(crate) struct RadialGradient {
    pub(crate) cx: f32,
    pub(crate) cy: f32,
    pub(crate) r: f32,
    pub(crate) stops: Vec<ColorStop>,
    pub(crate) user_space: bool,
}

pub(crate) fn parse_linear_gradient(
    reader: &mut quick_xml::Reader<&[u8]>,
    e: &quick_xml::events::BytesStart,
    context: &ParseContext,
) -> Result<(String, LinearGradient), SvgError> {
    let mut id = String::new();
    let mut c_x1 =
        GradientCoord { raw_val: 0.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_y1 =
        GradientCoord { raw_val: 0.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_x2 =
        GradientCoord { raw_val: 100.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_y2 =
        GradientCoord { raw_val: 0.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };

    let mut user_space = false;

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"id" => id = val_str.to_string(),
            b"x1" => c_x1 = parse_gradient_coord(val_str)?,
            b"y1" => c_y1 = parse_gradient_coord(val_str)?,
            b"x2" => c_x2 = parse_gradient_coord(val_str)?,
            b"y2" => c_y2 = parse_gradient_coord(val_str)?,
            b"gradientUnits" => user_space = val_str == "userSpaceOnUse",
            _ => {}
        }
    }

    let viewport = &context.current_viewport();
    let x1 = resolve_gradient_coord(c_x1, LengthAxis::Horizontal, viewport, user_space)?;
    let y1 = resolve_gradient_coord(c_y1, LengthAxis::Vertical, viewport, user_space)?;
    let x2 = resolve_gradient_coord(c_x2, LengthAxis::Horizontal, viewport, user_space)?;
    let y2 = resolve_gradient_coord(c_y2, LengthAxis::Vertical, viewport, user_space)?;

    let mut depth = 1;
    let mut stops = Vec::new();
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(ref stop_e)) => {
                if stop_e.name().0 == b"linearGradient" {
                    depth += 1;
                } else if stop_e.name().0 == b"stop" {
                    let stop = parse_stop(stop_e)?;
                    stops.push(stop);
                }
            }
            Ok(quick_xml::events::Event::Empty(ref stop_e)) => {
                if stop_e.name().0 == b"stop" {
                    let stop = parse_stop(stop_e)?;
                    stops.push(stop);
                }
            }
            Ok(quick_xml::events::Event::End(ref end_e)) => {
                if end_e.name().0 == b"linearGradient" {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => {
                return Err(SvgError::MalformedSvg("Unexpected EOF in linearGradient".to_string()))
            }
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
            _ => {}
        }
    }

    sanitize_stops(&mut stops);
    Ok((id, LinearGradient { x1, y1, x2, y2, stops, user_space }))
}

pub(crate) fn parse_linear_gradient_empty(
    e: &quick_xml::events::BytesStart,
    context: &ParseContext,
) -> Result<(String, LinearGradient), SvgError> {
    let mut id = String::new();
    let mut c_x1 =
        GradientCoord { raw_val: 0.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_y1 =
        GradientCoord { raw_val: 0.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_x2 =
        GradientCoord { raw_val: 100.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_y2 =
        GradientCoord { raw_val: 0.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };

    let mut user_space = false;

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"id" => id = val_str.to_string(),
            b"x1" => c_x1 = parse_gradient_coord(val_str)?,
            b"y1" => c_y1 = parse_gradient_coord(val_str)?,
            b"x2" => c_x2 = parse_gradient_coord(val_str)?,
            b"y2" => c_y2 = parse_gradient_coord(val_str)?,
            b"gradientUnits" => user_space = val_str == "userSpaceOnUse",
            _ => {}
        }
    }

    let viewport = &context.current_viewport();
    let x1 = resolve_gradient_coord(c_x1, LengthAxis::Horizontal, viewport, user_space)?;
    let y1 = resolve_gradient_coord(c_y1, LengthAxis::Vertical, viewport, user_space)?;
    let x2 = resolve_gradient_coord(c_x2, LengthAxis::Horizontal, viewport, user_space)?;
    let y2 = resolve_gradient_coord(c_y2, LengthAxis::Vertical, viewport, user_space)?;

    Ok((id, LinearGradient { x1, y1, x2, y2, stops: Vec::new(), user_space }))
}

pub(crate) fn parse_radial_gradient(
    reader: &mut quick_xml::Reader<&[u8]>,
    e: &quick_xml::events::BytesStart,
    context: &ParseContext,
) -> Result<(String, RadialGradient), SvgError> {
    let mut id = String::new();
    let mut c_cx =
        GradientCoord { raw_val: 50.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_cy =
        GradientCoord { raw_val: 50.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_r =
        GradientCoord { raw_val: 50.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };

    let mut user_space = false;

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"id" => id = val_str.to_string(),
            b"cx" => c_cx = parse_gradient_coord(val_str)?,
            b"cy" => c_cy = parse_gradient_coord(val_str)?,
            b"r" => c_r = parse_gradient_coord(val_str)?,
            b"gradientUnits" => user_space = val_str == "userSpaceOnUse",
            _ => {}
        }
    }

    let viewport = &context.current_viewport();
    let cx = resolve_gradient_coord(c_cx, LengthAxis::Horizontal, viewport, user_space)?;
    let cy = resolve_gradient_coord(c_cy, LengthAxis::Vertical, viewport, user_space)?;
    let r = resolve_gradient_coord(c_r, LengthAxis::Diagonal, viewport, user_space)?;

    let mut depth = 1;
    let mut stops = Vec::new();
    if r < 0.0 {
        return Err(SvgError::InvalidLength(format!("negative radial gradient radius: {}", r)));
    }
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(ref stop_e)) => {
                if stop_e.name().0 == b"radialGradient" {
                    depth += 1;
                } else if stop_e.name().0 == b"stop" {
                    let stop = parse_stop(stop_e)?;
                    stops.push(stop);
                }
            }
            Ok(quick_xml::events::Event::Empty(ref stop_e)) => {
                if stop_e.name().0 == b"stop" {
                    let stop = parse_stop(stop_e)?;
                    stops.push(stop);
                }
            }
            Ok(quick_xml::events::Event::End(ref end_e)) => {
                if end_e.name().0 == b"radialGradient" {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => {
                return Err(SvgError::MalformedSvg("Unexpected EOF in radialGradient".to_string()))
            }
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
            _ => {}
        }
    }

    sanitize_stops(&mut stops);
    Ok((id, RadialGradient { cx, cy, r, stops, user_space }))
}

pub(crate) fn sanitize_stops(stops: &mut [ColorStop]) {
    let mut max_pos = 0.0f32;
    for stop in stops.iter_mut() {
        let pos = stop.position.max(max_pos).min(1.0);
        max_pos = pos;
        stop.position = pos;
    }
}

pub(crate) fn parse_radial_gradient_empty(
    e: &quick_xml::events::BytesStart,
    context: &ParseContext,
) -> Result<(String, RadialGradient), SvgError> {
    let mut id = String::new();
    let mut c_cx =
        GradientCoord { raw_val: 50.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_cy =
        GradientCoord { raw_val: 50.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };
    let mut c_r =
        GradientCoord { raw_val: 50.0, is_percentage: true, unit: svgtypes::LengthUnit::Percent };

    let mut user_space = false;

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"id" => id = val_str.to_string(),
            b"cx" => c_cx = parse_gradient_coord(val_str)?,
            b"cy" => c_cy = parse_gradient_coord(val_str)?,
            b"r" => c_r = parse_gradient_coord(val_str)?,
            b"gradientUnits" => user_space = val_str == "userSpaceOnUse",
            _ => {}
        }
    }

    let viewport = &context.current_viewport();
    let cx = resolve_gradient_coord(c_cx, LengthAxis::Horizontal, viewport, user_space)?;
    let cy = resolve_gradient_coord(c_cy, LengthAxis::Vertical, viewport, user_space)?;
    let r = resolve_gradient_coord(c_r, LengthAxis::Diagonal, viewport, user_space)?;
    if r < 0.0 {
        return Err(SvgError::InvalidLength(format!("negative radial gradient radius: {}", r)));
    }

    Ok((id, RadialGradient { cx, cy, r, stops: Vec::new(), user_space }))
}

pub(crate) fn parse_stop(e: &quick_xml::events::BytesStart) -> Result<ColorStop, SvgError> {
    let mut position = 0.0f32;
    let mut color = Color::BLACK;
    let mut opacity = 1.0f32;

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"offset" => position = parse_percentage_or_number(val_str)?,
            b"stop-color" => {
                let parsed_color = svgtypes::Color::from_str(val_str)
                    .map_err(|e| SvgError::InvalidPaint(e.to_string()))?;
                color = Color {
                    r: parsed_color.red as f32 / 255.0,
                    g: parsed_color.green as f32 / 255.0,
                    b: parsed_color.blue as f32 / 255.0,
                    a: parsed_color.alpha as f32 / 255.0,
                };
            }
            b"stop-opacity" => opacity = parse_opacity(val_str)?,
            b"style" => {
                for item in val_str.split(';') {
                    if let Some((k, v)) = item.split_once(':') {
                        let k = k.trim();
                        let v = v.trim();
                        match k {
                            "stop-color" => {
                                let parsed_color = svgtypes::Color::from_str(v)
                                    .map_err(|e| SvgError::InvalidPaint(e.to_string()))?;
                                color = Color {
                                    r: parsed_color.red as f32 / 255.0,
                                    g: parsed_color.green as f32 / 255.0,
                                    b: parsed_color.blue as f32 / 255.0,
                                    a: parsed_color.alpha as f32 / 255.0,
                                };
                            }
                            "stop-opacity" => opacity = parse_opacity(v)?,
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
    color.a *= opacity;
    Ok(ColorStop { position, color, opacity: 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_stops_clamping_and_monotonicity() {
        let mut stops = vec![
            ColorStop { position: -0.5, color: Color::BLACK, opacity: 1.0 },
            ColorStop { position: 0.6, color: Color::WHITE, opacity: 1.0 },
            ColorStop { position: 0.4, color: Color::RED, opacity: 1.0 },
            ColorStop { position: 1.5, color: Color::BLUE, opacity: 1.0 },
        ];
        sanitize_stops(&mut stops);
        assert_eq!(stops[0].position, 0.0);
        assert_eq!(stops[1].position, 0.6);
        assert_eq!(stops[2].position, 0.6);
        assert_eq!(stops[3].position, 1.0);
    }
}
