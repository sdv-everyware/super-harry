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

//! SVG parser implementation.

use std::collections::HashMap;
use std::str::FromStr;
use thiserror::Error;

use har_graphics_types::{Color, VectorElement, VectorImage, WindingRule};

/// Definitions and <use> element parsing logic.
pub mod defs;
/// Gradient parsing logic and structs.
pub mod gradient;
/// Parsing logic for SVG shape elements and path stroke generation.
pub mod shapes;
/// Style and paint parsing logic.
pub mod style;
/// Transform parsing logic.
pub mod transform;
/// Coordinate, length, and XML navigation helpers.
pub mod utils;

#[cfg(test)]
mod tests;

use defs::parse_captured_element;
use gradient::SvgGradient;
use shapes::{parse_circle, parse_ellipse, parse_line, parse_path, parse_polyline, parse_rect};
use style::{apply_paint_opacity, parse_svg_paint, PresentationStyle, SvgPaint};
use transform::parse_kurbo_transform;
use utils::{
    capture_attributes, get_id_attribute, index_nested_ids, is_drawable_element, parse_length,
    parse_non_negative_length, parse_opacity, parse_stroke_miterlimit, read_to_end_of_element,
    skip_to_end_of_element, CapturedElement, LengthAxis, Viewport,
};

/// Error type representing failures that can occur during SVG parsing.
#[derive(Debug, Error)]
pub enum SvgError {
    /// An error occurred while parsing the XML document using quick-xml.
    #[error("XML parsing error: {0}")]
    XmlError(String),

    /// A string attribute contained invalid UTF-8 bytes.
    #[error("UTF-8 decoding error: {0}")]
    Utf8Error(String),

    /// Failed to parse a numeric length value or percentage.
    #[error("Invalid SVG length value: {0}")]
    InvalidLength(String),

    /// Failed to parse an affine 2D transform list.
    #[error("Invalid SVG transform: {0}")]
    InvalidTransform(String),

    /// Failed to parse a color or paint attribute (e.g. invalid hex color).
    #[error("Invalid SVG paint: {0}")]
    InvalidPaint(String),

    /// A paint attribute referenced a gradient ID that was not defined in `<defs>`.
    #[error("Gradient not found: {0}")]
    GradientNotFound(String),

    /// Failed to parse path geometry or Bezier curve commands.
    #[error("Path parser/geometry error: {0}")]
    PathError(String),

    /// The SVG structure is malformed (e.g. missing elements, unexpected EOF).
    #[error("Malformed SVG structure: {0}")]
    MalformedSvg(String),
}

/// Parsed SVG viewport attributes (`width`, `height`, `x`, `y`, `viewBox`, and
/// `preserveAspectRatio`) for an XML element.
#[derive(Debug, Clone)]
pub(crate) struct SvgViewportAttributes {
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) view_box: Option<svgtypes::ViewBox>,
    pub(crate) preserve_aspect_ratio: svgtypes::AspectRatio,
}

impl SvgViewportAttributes {
    /// Parses SVG viewport attributes from an XML element `BytesStart` attributes
    /// in an order-insensitive manner.
    ///
    /// Validates that numeric lengths and coordinates are finite, and enforces that
    /// `viewBox` width and height dimensions are strictly positive.
    pub(crate) fn from_element(
        e: &quick_xml::events::BytesStart,
        viewport: &Viewport,
    ) -> Result<Self, SvgError> {
        let mut width = None;
        let mut height = None;
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut view_box = None;
        let mut preserve_aspect_ratio = svgtypes::AspectRatio::default();

        for attr in e.attributes() {
            let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
            let val_str = std::str::from_utf8(attr.value.as_ref())
                .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
            match attr.key.0 {
                b"width" => {
                    width = Some(utils::parse_non_negative_length(
                        val_str,
                        LengthAxis::Horizontal,
                        viewport,
                    )?);
                }
                b"height" => {
                    height = Some(utils::parse_non_negative_length(
                        val_str,
                        LengthAxis::Vertical,
                        viewport,
                    )?);
                }
                b"x" => x = utils::parse_length(val_str, LengthAxis::Horizontal, viewport)?,
                b"y" => y = utils::parse_length(val_str, LengthAxis::Vertical, viewport)?,
                b"viewBox" => {
                    let vb = svgtypes::ViewBox::from_str(val_str)
                        .map_err(|e| SvgError::MalformedSvg(format!("Invalid viewBox: {}", e)))?;
                    utils::validate_finite(vb.x as f32)?;
                    utils::validate_finite(vb.y as f32)?;
                    let vw = utils::validate_finite(vb.w as f32)?;
                    let vh = utils::validate_finite(vb.h as f32)?;
                    if vw <= 0.0 || vh <= 0.0 {
                        return Err(SvgError::MalformedSvg(format!(
                            "viewBox width/height must be positive: w={}, h={}",
                            vw, vh
                        )));
                    }
                    view_box = Some(vb);
                }
                b"preserveAspectRatio" => {
                    preserve_aspect_ratio =
                        svgtypes::AspectRatio::from_str(val_str).map_err(|e| {
                            SvgError::MalformedSvg(format!("Invalid preserveAspectRatio: {}", e))
                        })?;
                }
                _ => {}
            }
        }

        Ok(Self { width, height, x, y, view_box, preserve_aspect_ratio })
    }

    /// Resolves the effective SVG viewport dimensions (`width`, `height`) in user units.
    ///
    /// Following SVG 1.1 sizing rules, if either `width` or `height` is omitted on the
    /// element, its value is inferred from the intrinsic aspect ratio of `viewBox`
    /// when available. Missing dimensions default to 0.0 if no intrinsic aspect
    /// ratio can be inferred.
    pub(crate) fn resolve_viewport_size(&self) -> (f64, f64) {
        match (self.width, self.height, self.view_box) {
            (Some(w), Some(h), _) => (w as f64, h as f64),
            (Some(w), None, Some(vb)) => {
                let h = w as f64 * (vb.h / vb.w);
                (w as f64, h)
            }
            (None, Some(h), Some(vb)) => {
                let w = h as f64 * (vb.w / vb.h);
                (w, h as f64)
            }
            (None, None, Some(vb)) => (vb.w, vb.h),
            (Some(w), None, None) => (w as f64, 0.0),
            (None, Some(h), None) => (0.0, h as f64),
            (None, None, None) => (0.0, 0.0),
        }
    }

    pub(crate) fn child_viewport(&self, parent_vp: &Viewport) -> Viewport {
        let (vp_w, vp_h) = self.resolve_viewport_size();
        let w = match self.view_box {
            Some(vb) => vb.w as f32,
            None => {
                if vp_w != 0.0 {
                    vp_w as f32
                } else {
                    parent_vp.width
                }
            }
        };
        let h = match self.view_box {
            Some(vb) => vb.h as f32,
            None => {
                if vp_h != 0.0 {
                    vp_h as f32
                } else {
                    parent_vp.height
                }
            }
        };
        Viewport::new(w, h)
    }
}

pub(crate) struct ParseContext {
    pub(crate) gradients: HashMap<String, SvgGradient>,
    pub(crate) defs_elements: HashMap<String, CapturedElement>,
    pub(crate) viewport_stack: Vec<Viewport>,
}

impl ParseContext {
    pub(crate) fn current_viewport(&self) -> Viewport {
        self.viewport_stack.last().copied().unwrap_or_default()
    }
}

#[derive(Clone)]
pub(crate) struct DrawState {
    pub(crate) transform: kurbo::Affine,
    pub(crate) opacity: f32,
    pub(crate) fill: Option<SvgPaint>,
    pub(crate) stroke_brush: Option<SvgPaint>,
    pub(crate) stroke_width: f32,
    pub(crate) winding_rule: WindingRule,
    pub(crate) line_cap: kurbo::Cap,
    pub(crate) line_join: kurbo::Join,
    pub(crate) miter_limit: f32,
}

/// Parses raw SVG byte data into a structured `VectorImage` representation.
///
/// # Limitations
/// - **Single-pass parser**: Forward references to gradients or `<defs>` are not supported.
///   Gradients and other definition elements must appear in the XML before they are referenced.
pub fn parse_svg(svg_data: &[u8]) -> Result<VectorImage, SvgError> {
    let mut reader = quick_xml::Reader::from_reader(svg_data);
    reader.config_mut().trim_text(true);

    let mut context = ParseContext {
        gradients: HashMap::new(),
        defs_elements: HashMap::new(),
        viewport_stack: vec![Viewport::default()],
    };

    let mut width = 0.0f32;
    let mut height = 0.0f32;
    let mut svg_nesting_depth = 0usize;

    let mut elements = Vec::new();
    let mut group_layer_stack: Vec<bool> = Vec::new();
    let mut svg_layer_stack: Vec<bool> = Vec::new();
    let mut state_stack = vec![DrawState {
        transform: kurbo::Affine::IDENTITY,
        opacity: 1.0,
        fill: Some(SvgPaint::Solid {
            color: Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
            opacity: 1.0,
        }),
        stroke_brush: None,
        stroke_width: 1.0,
        winding_rule: WindingRule::NonZero,
        line_cap: kurbo::Cap::Butt,
        line_join: kurbo::Join::Miter,
        miter_limit: 4.0,
    }];

    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(ref e)) => {
                let name = e.name().0;
                if is_drawable_element(name) && (name != b"svg" || svg_nesting_depth > 0) {
                    if let Some(id) = get_id_attribute(e) {
                        let children_xml = read_to_end_of_element(&mut reader, name)?;
                        let attributes = capture_attributes(e);
                        let captured =
                            CapturedElement { name: name.to_vec(), attributes, children_xml };
                        context.defs_elements.insert(id.clone(), captured.clone());
                        index_nested_ids(&captured.children_xml, &mut context.defs_elements)?;

                        let parent_state = state_stack.last().unwrap();
                        let mut parsed_elems =
                            parse_captured_element(&captured, parent_state, &context, 0)?;
                        elements.append(&mut parsed_elems);
                        continue;
                    }
                }
                match name {
                    b"svg" => {
                        let current_vp = context.current_viewport();
                        let attrs = SvgViewportAttributes::from_element(e, &current_vp)?;
                        let (vp_w, vp_h) = attrs.resolve_viewport_size();
                        if svg_nesting_depth == 0 {
                            width = vp_w as f32;
                            height = vp_h as f32;
                        }
                        let mut m = match attrs.view_box {
                            Some(vb) => utils::compute_viewbox_transform(
                                &vb,
                                vp_w,
                                vp_h,
                                attrs.preserve_aspect_ratio,
                            )?,
                            None => kurbo::Affine::IDENTITY,
                        };
                        if svg_nesting_depth > 0 {
                            m = kurbo::Affine::translate((attrs.x as f64, attrs.y as f64)) * m;
                        }
                        let parent = state_stack.last().unwrap();
                        let style = PresentationStyle::from_element(e, parent, &context)?;
                        let is_layer = style.opacity < 1.0;
                        if is_layer {
                            elements.push(VectorElement::PushGroup {
                                opacity: style.opacity,
                                bounds: None,
                            });
                        }
                        svg_layer_stack.push(is_layer);

                        let mut new_state = style.to_draw_state(parent);
                        new_state.transform = parent.transform * m;
                        state_stack.push(new_state);

                        context.viewport_stack.push(attrs.child_viewport(&current_vp));
                        svg_nesting_depth += 1;
                    }
                    b"g" => {
                        if state_stack.len() > 64 {
                            return Err(SvgError::MalformedSvg(
                                "Maximum group nesting depth exceeded".to_string(),
                            ));
                        }
                        let parent = state_stack.last().unwrap();
                        let style = PresentationStyle::from_element(e, parent, &context)?;
                        let is_layer = style.opacity < 1.0;
                        if is_layer {
                            elements.push(VectorElement::PushGroup {
                                opacity: style.opacity,
                                bounds: None,
                            });
                        }
                        group_layer_stack.push(is_layer);
                        state_stack.push(style.to_draw_state(parent));
                    }
                    b"defs" => {
                        defs::parse_defs(&mut reader, &mut context)?;
                    }
                    b"rect" => {
                        let elem = parse_rect(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                        skip_to_end_of_element(&mut reader, b"rect")?;
                    }
                    b"circle" => {
                        let elem = parse_circle(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                        skip_to_end_of_element(&mut reader, b"circle")?;
                    }
                    b"ellipse" => {
                        let elem = parse_ellipse(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                        skip_to_end_of_element(&mut reader, b"ellipse")?;
                    }
                    b"line" => {
                        let elem = parse_line(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                        skip_to_end_of_element(&mut reader, b"line")?;
                    }
                    b"polyline" => {
                        let elem = parse_polyline(e, state_stack.last().unwrap(), &context, false)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                        skip_to_end_of_element(&mut reader, b"polyline")?;
                    }
                    b"polygon" => {
                        let elem = parse_polyline(e, state_stack.last().unwrap(), &context, true)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                        skip_to_end_of_element(&mut reader, b"polygon")?;
                    }
                    b"path" => {
                        let elem = parse_path(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                        skip_to_end_of_element(&mut reader, b"path")?;
                    }
                    b"use" => {
                        let parent_state = state_stack.last().unwrap();
                        let (href, mut use_state) =
                            parse_use_attributes(e, parent_state, &context)?;
                        let use_opacity = use_state.opacity;
                        use_state.opacity = 1.0;

                        // Skip children of <use>
                        skip_to_end_of_element(&mut reader, b"use")?;

                        if !href.is_empty() {
                            if let Some(captured) = context.defs_elements.get(&href).cloned() {
                                let mut use_elements =
                                    parse_captured_element(&captured, &use_state, &context, 0)?;
                                if use_opacity < 1.0 {
                                    elements.push(VectorElement::PushGroup {
                                        opacity: use_opacity,
                                        bounds: None,
                                    });
                                    elements.append(&mut use_elements);
                                    elements.push(VectorElement::PopGroup);
                                } else {
                                    elements.append(&mut use_elements);
                                }
                            }
                        }
                    }
                    name => {
                        if let Some(id) = get_id_attribute(e) {
                            let attributes = capture_attributes(e);
                            let children_xml = read_to_end_of_element(&mut reader, name)?;
                            let captured =
                                CapturedElement { name: name.to_vec(), attributes, children_xml };
                            context.defs_elements.insert(id.clone(), captured.clone());
                            index_nested_ids(&captured.children_xml, &mut context.defs_elements)?;
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::Empty(ref e)) => {
                let name = e.name().0;
                if is_drawable_element(name) && (name != b"svg" || svg_nesting_depth > 0) {
                    if let Some(id) = get_id_attribute(e) {
                        let attributes = capture_attributes(e);
                        context.defs_elements.insert(
                            id,
                            CapturedElement {
                                name: name.to_vec(),
                                attributes,
                                children_xml: Vec::new(),
                            },
                        );
                    }
                }
                match name {
                    b"rect" => {
                        let elem = parse_rect(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                    }
                    b"circle" => {
                        let elem = parse_circle(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                    }
                    b"ellipse" => {
                        let elem = parse_ellipse(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                    }
                    b"line" => {
                        let elem = parse_line(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                    }
                    b"polyline" => {
                        let elem = parse_polyline(e, state_stack.last().unwrap(), &context, false)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                    }
                    b"polygon" => {
                        let elem = parse_polyline(e, state_stack.last().unwrap(), &context, true)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                    }
                    b"path" => {
                        let elem = parse_path(e, state_stack.last().unwrap(), &context)?;
                        elements.push(VectorElement::Path(Box::new(elem)));
                    }
                    b"use" => {
                        let parent_state = state_stack.last().unwrap();
                        let (href, mut use_state) =
                            parse_use_attributes(e, parent_state, &context)?;
                        let use_opacity = use_state.opacity;
                        use_state.opacity = 1.0;

                        if !href.is_empty() {
                            if let Some(captured) = context.defs_elements.get(&href).cloned() {
                                let mut use_elements =
                                    parse_captured_element(&captured, &use_state, &context, 0)?;
                                if use_opacity < 1.0 {
                                    elements.push(VectorElement::PushGroup {
                                        opacity: use_opacity,
                                        bounds: None,
                                    });
                                    elements.append(&mut use_elements);
                                    elements.push(VectorElement::PopGroup);
                                } else {
                                    elements.append(&mut use_elements);
                                }
                            }
                        }
                    }
                    name => {
                        if let Some(id) = get_id_attribute(e) {
                            let attributes = capture_attributes(e);
                            context.defs_elements.insert(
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
            }
            Ok(quick_xml::events::Event::End(ref e)) => match e.name().0 {
                b"g" => {
                    if let Some(is_layer) = group_layer_stack.pop() {
                        if is_layer {
                            elements.push(VectorElement::PopGroup);
                        }
                    }
                    if state_stack.len() > 1 {
                        state_stack.pop();
                    }
                }
                b"svg" => {
                    if let Some(is_layer) = svg_layer_stack.pop() {
                        if is_layer {
                            elements.push(VectorElement::PopGroup);
                        }
                    }
                    if context.viewport_stack.len() > 1 {
                        context.viewport_stack.pop();
                    }
                    svg_nesting_depth = svg_nesting_depth.saturating_sub(1);
                    if state_stack.len() > 1 {
                        state_stack.pop();
                    }
                }
                _ => {}
            },
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
            _ => {}
        }
    }

    let canvas_bounds = if width > 0.0 && height > 0.0 {
        Some(har_graphics_types::Rect::new(0.0, 0.0, width, height))
    } else {
        None
    };
    utils::finalize_group_bounds(&mut elements, canvas_bounds);

    Ok(VectorImage { width, height, elements })
}

pub(crate) fn parse_use_attributes(
    e: &quick_xml::events::BytesStart,
    parent_state: &DrawState,
    context: &ParseContext,
) -> Result<(String, DrawState), SvgError> {
    let mut href = String::new();
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut transform = kurbo::Affine::IDENTITY;

    let mut fill = parent_state.fill.clone();
    let mut stroke_brush = parent_state.stroke_brush.clone();
    let mut stroke_width = parent_state.stroke_width;
    let mut winding_rule = parent_state.winding_rule;
    let mut fill_opacity = 1.0f32;
    let mut stroke_opacity = 1.0f32;
    let mut opacity = 1.0f32;
    let mut line_cap = parent_state.line_cap;
    let mut line_join = parent_state.line_join;
    let mut miter_limit = parent_state.miter_limit;

    for attr in e.attributes() {
        let attr = attr.map_err(|err| SvgError::XmlError(err.to_string()))?;
        let val_str = std::str::from_utf8(attr.value.as_ref())
            .map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        match attr.key.0 {
            b"href" | b"xlink:href" => {
                href = val_str.trim_start_matches('#').to_string();
            }
            b"x" => x = parse_length(val_str, LengthAxis::Horizontal, &context.current_viewport())?,
            b"y" => y = parse_length(val_str, LengthAxis::Vertical, &context.current_viewport())?,
            b"transform" => transform = parse_kurbo_transform(val_str)?,
            b"fill" => fill = parse_svg_paint(val_str, context)?,
            b"stroke" => stroke_brush = parse_svg_paint(val_str, context)?,
            b"stroke-width" => {
                stroke_width = parse_non_negative_length(
                    val_str,
                    LengthAxis::Diagonal,
                    &context.current_viewport(),
                )?
            }
            b"fill-opacity" => fill_opacity = parse_opacity(val_str)?,
            b"stroke-opacity" => stroke_opacity = parse_opacity(val_str)?,
            b"opacity" => opacity = parse_opacity(val_str)?,
            b"fill-rule" => {
                winding_rule = match val_str {
                    "nonzero" => WindingRule::NonZero,
                    "evenodd" => WindingRule::EvenOdd,
                    _ => parent_state.winding_rule,
                };
            }
            b"stroke-linecap" => {
                line_cap = match val_str {
                    "butt" => kurbo::Cap::Butt,
                    "round" => kurbo::Cap::Round,
                    "square" => kurbo::Cap::Square,
                    _ => parent_state.line_cap,
                };
            }
            b"stroke-linejoin" => {
                line_join = match val_str {
                    "miter" => kurbo::Join::Miter,
                    "round" => kurbo::Join::Round,
                    "bevel" => kurbo::Join::Bevel,
                    _ => parent_state.line_join,
                };
            }
            b"stroke-miterlimit" => {
                miter_limit = parse_stroke_miterlimit(val_str)?;
            }
            _ => {}
        }
    }

    apply_paint_opacity(&mut fill, fill_opacity);
    apply_paint_opacity(&mut stroke_brush, stroke_opacity);

    let use_transform =
        parent_state.transform * transform * kurbo::Affine::translate((x as f64, y as f64));

    let use_state = DrawState {
        transform: use_transform,
        opacity: parent_state.opacity * opacity,
        fill,
        stroke_brush,
        stroke_width,
        winding_rule,
        line_cap,
        line_join,
        miter_limit,
    };

    Ok((href, use_state))
}
