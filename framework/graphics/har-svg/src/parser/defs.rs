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
use super::shapes::{
    parse_circle, parse_ellipse, parse_line, parse_path, parse_polyline, parse_rect,
};
use super::style::PresentationStyle;
use super::utils::{
    capture_attributes, get_id_attribute, index_nested_ids, read_to_end_of_element,
    skip_to_end_of_element, CapturedElement,
};
use super::{DrawState, ParseContext, SvgError};
use har_graphics_types::VectorElement;

const MAX_RECURSION_DEPTH: usize = 16;

pub(crate) fn parse_captured_element(
    captured: &CapturedElement,
    state: &DrawState,
    context: &ParseContext,
    depth: usize,
) -> Result<Vec<VectorElement>, SvgError> {
    if depth > MAX_RECURSION_DEPTH {
        return Err(SvgError::MalformedSvg(
            "Maximum recursion depth exceeded in <use>".to_string(),
        ));
    }

    // Reconstruct the start tag with attributes
    let mut element_xml = Vec::new();
    element_xml.extend_from_slice(b"<");
    element_xml.extend_from_slice(&captured.name);
    for (k, v) in &captured.attributes {
        element_xml.extend_from_slice(b" ");
        element_xml.extend_from_slice(k);
        element_xml.extend_from_slice(b"=\"");
        let val_str = std::str::from_utf8(v).map_err(|e| SvgError::Utf8Error(e.to_string()))?;
        let escaped = quick_xml::escape::escape(val_str);
        element_xml.extend_from_slice(escaped.as_bytes());
        element_xml.extend_from_slice(b"\"");
    }
    if captured.children_xml.is_empty() {
        element_xml.extend_from_slice(b"/>");
    } else {
        element_xml.extend_from_slice(b">");
        element_xml.extend_from_slice(&captured.children_xml);
        element_xml.extend_from_slice(b"</");
        element_xml.extend_from_slice(&captured.name);
        element_xml.extend_from_slice(b">");
    }

    // Now parse this snippet using a nested parser loop
    let mut reader = quick_xml::Reader::from_reader(element_xml.as_slice());
    reader.config_mut().trim_text(true);

    let mut elements = Vec::new();
    let mut group_layer_stack: Vec<bool> = Vec::new();
    let mut svg_layer_stack: Vec<bool> = Vec::new();
    let mut state_stack = vec![DrawState {
        transform: state.transform,
        opacity: 1.0,
        fill: state.fill.clone(),
        stroke_brush: state.stroke_brush.clone(),
        stroke_width: state.stroke_width,
        winding_rule: state.winding_rule,
        line_cap: state.line_cap,
        line_join: state.line_join,
        miter_limit: state.miter_limit,
    }];

    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(ref e)) => match e.name().0 {
                b"svg" => {
                    let attrs =
                        super::SvgViewportAttributes::from_element(e, &context.current_viewport())?;
                    let (vp_w, vp_h) = attrs.resolve_viewport_size();
                    let mut m = match attrs.view_box {
                        Some(vb) => super::utils::compute_viewbox_transform(
                            &vb,
                            vp_w,
                            vp_h,
                            attrs.preserve_aspect_ratio,
                        )?,
                        None => kurbo::Affine::IDENTITY,
                    };
                    m = kurbo::Affine::translate((attrs.x as f64, attrs.y as f64)) * m;
                    let parent = state_stack.last().unwrap();
                    let style = PresentationStyle::from_element(e, parent, context)?;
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
                }
                b"g" => {
                    if state_stack.len() > 64 {
                        return Err(SvgError::MalformedSvg(
                            "Maximum group nesting depth exceeded".to_string(),
                        ));
                    }
                    let parent = state_stack.last().unwrap();
                    let style = PresentationStyle::from_element(e, parent, context)?;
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
                b"rect" => {
                    let elem = parse_rect(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                    skip_to_end_of_element(&mut reader, b"rect")?;
                }
                b"circle" => {
                    let elem = parse_circle(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                    skip_to_end_of_element(&mut reader, b"circle")?;
                }
                b"ellipse" => {
                    let elem = parse_ellipse(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                    skip_to_end_of_element(&mut reader, b"ellipse")?;
                }
                b"line" => {
                    let elem = parse_line(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                    skip_to_end_of_element(&mut reader, b"line")?;
                }
                b"polyline" => {
                    let elem = parse_polyline(e, state_stack.last().unwrap(), context, false)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                    skip_to_end_of_element(&mut reader, b"polyline")?;
                }
                b"polygon" => {
                    let elem = parse_polyline(e, state_stack.last().unwrap(), context, true)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                    skip_to_end_of_element(&mut reader, b"polygon")?;
                }
                b"path" => {
                    let elem = parse_path(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                    skip_to_end_of_element(&mut reader, b"path")?;
                }
                b"use" => {
                    let parent_state = state_stack.last().unwrap();
                    let (href, mut use_state) =
                        super::parse_use_attributes(e, parent_state, context)?;
                    let use_opacity = use_state.opacity;
                    use_state.opacity = 1.0;
                    skip_to_end_of_element(&mut reader, b"use")?;

                    if !href.is_empty() {
                        if let Some(c) = context.defs_elements.get(&href).cloned() {
                            let mut use_elements =
                                parse_captured_element(&c, &use_state, context, depth + 1)?;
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
                _ => {}
            },
            Ok(quick_xml::events::Event::Empty(ref e)) => match e.name().0 {
                b"rect" => {
                    let elem = parse_rect(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                }
                b"circle" => {
                    let elem = parse_circle(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                }
                b"ellipse" => {
                    let elem = parse_ellipse(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                }
                b"line" => {
                    let elem = parse_line(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                }
                b"polyline" => {
                    let elem = parse_polyline(e, state_stack.last().unwrap(), context, false)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                }
                b"polygon" => {
                    let elem = parse_polyline(e, state_stack.last().unwrap(), context, true)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                }
                b"path" => {
                    let elem = parse_path(e, state_stack.last().unwrap(), context)?;
                    elements.push(VectorElement::Path(Box::new(elem)));
                }
                b"use" => {
                    let parent_state = state_stack.last().unwrap();
                    let (href, mut use_state) =
                        super::parse_use_attributes(e, parent_state, context)?;
                    let use_opacity = use_state.opacity;
                    use_state.opacity = 1.0;

                    if !href.is_empty() {
                        if let Some(c) = context.defs_elements.get(&href).cloned() {
                            let mut use_elements =
                                parse_captured_element(&c, &use_state, context, depth + 1)?;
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
                _ => {}
            },
            Ok(quick_xml::events::Event::End(ref e)) => {
                if e.name().0 == b"g" {
                    if let Some(is_layer) = group_layer_stack.pop() {
                        if is_layer {
                            elements.push(VectorElement::PopGroup);
                        }
                    }
                    if state_stack.len() > 1 {
                        state_stack.pop();
                    }
                } else if e.name().0 == b"svg" {
                    if let Some(is_layer) = svg_layer_stack.pop() {
                        if is_layer {
                            elements.push(VectorElement::PopGroup);
                        }
                    }
                    if state_stack.len() > 1 {
                        state_stack.pop();
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
            _ => {}
        }
    }

    super::utils::finalize_group_bounds(&mut elements, None);

    Ok(elements)
}

pub(crate) fn parse_defs(
    reader: &mut quick_xml::Reader<&[u8]>,
    context: &mut ParseContext,
) -> Result<(), SvgError> {
    let mut depth = 1;
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(ref e)) => match e.name().0 {
                b"defs" => {
                    depth += 1;
                }
                b"linearGradient" => {
                    let (id, grad) = super::gradient::parse_linear_gradient(reader, e, context)?;
                    context.gradients.insert(id, SvgGradient::Linear(grad));
                }
                b"radialGradient" => {
                    let (id, grad) = super::gradient::parse_radial_gradient(reader, e, context)?;
                    context.gradients.insert(id, SvgGradient::Radial(grad));
                }
                name => {
                    if let Some(id) = get_id_attribute(e) {
                        let attributes = capture_attributes(e);
                        let children_xml = read_to_end_of_element(reader, name)?;
                        let captured =
                            CapturedElement { name: name.to_vec(), attributes, children_xml };
                        context.defs_elements.insert(id.clone(), captured.clone());
                        index_nested_ids(&captured.children_xml, &mut context.defs_elements)?;
                    } else {
                        // Skip element if it doesn't have an ID
                        let _ = read_to_end_of_element(reader, name)?;
                    }
                }
            },
            Ok(quick_xml::events::Event::Empty(ref e)) => match e.name().0 {
                b"linearGradient" => {
                    let (id, grad) = super::gradient::parse_linear_gradient_empty(e, context)?;
                    context.gradients.insert(id, SvgGradient::Linear(grad));
                }
                b"radialGradient" => {
                    let (id, grad) = super::gradient::parse_radial_gradient_empty(e, context)?;
                    context.gradients.insert(id, SvgGradient::Radial(grad));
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
            },
            Ok(quick_xml::events::Event::End(ref e)) => {
                if e.name().0 == b"defs" {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => {
                return Err(SvgError::MalformedSvg("Unexpected EOF in defs".to_string()))
            }
            Err(e) => return Err(SvgError::XmlError(e.to_string())),
            _ => {}
        }
    }
    Ok(())
}
