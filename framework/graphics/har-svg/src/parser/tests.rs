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

use super::*;
use har_graphics_types::{Background, PathCommand, VectorElement, VectorPathElement};

fn as_path(elem: &VectorElement) -> &VectorPathElement {
    match elem {
        VectorElement::Path(p) => p,
        _ => panic!("Expected VectorElement::Path, got {:?}", elem),
    }
}

#[test]
fn test_parse_simple_svg() {
    let svg_data = r##"
        <svg width="100" height="200" viewBox="0 0 100 200">
            <rect x="10" y="20" width="80" height="160" fill="#ff0000" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.width, 100.0);
    assert_eq!(img.height, 200.0);
    assert_eq!(img.elements.len(), 1);

    let path = as_path(&img.elements[0]);
    if let Some(Background::Solid { color, .. }) = &path.fill {
        assert_eq!(color.r, 1.0);
        assert_eq!(color.g, 0.0);
        assert_eq!(color.b, 0.0);
        assert_eq!(color.a, 1.0);
    } else {
        panic!("Expected solid color fill");
    }
}

#[test]
fn test_parse_gradients() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <linearGradient id="grad1" x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#ff0000" stop-opacity="1" />
                    <stop offset="100%" stop-color="#0000ff" stop-opacity="0.5" />
                </linearGradient>
            </defs>
            <circle cx="50" cy="50" r="40" fill="url(#grad1)" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
    let path = as_path(&img.elements[0]);
    if let Some(Background::LinearGradient { start_x, start_y, end_x, end_y, color_stops }) =
        &path.fill
    {
        assert_eq!(*start_x, 0.0);
        assert_eq!(*start_y, 0.0);
        assert_eq!(*end_x, 1.0);
        assert_eq!(*end_y, 1.0);
        assert_eq!(color_stops.len(), 2);
        assert_eq!(color_stops[0].position, 0.0);
        assert_eq!(color_stops[0].color.r, 1.0);
        assert_eq!(color_stops[0].color.a, 1.0);
        assert_eq!(color_stops[1].position, 1.0);
        assert_eq!(color_stops[1].color.b, 1.0);
        assert_eq!(color_stops[1].color.a, 0.5);
    } else {
        panic!("Expected linear gradient fill");
    }
}

#[test]
fn test_malformed_xml_unmatched_tags() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10" y="20" width="80" height="80">
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for unmatched tags, got {:?}", result);
}

#[test]
fn test_malformed_xml_unclosed_attributes() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10 y="20" width="80" height="80" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for unclosed attributes, got {:?}", result);
}

#[test]
fn test_invalid_length_nan() {
    let svg_data = r##"
        <svg width="NaN" height="100">
            <rect x="10" y="20" width="80" height="80" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for NaN width, got {:?}", result);
}

#[test]
fn test_invalid_length_negative() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10" y="20" width="-10" height="80" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for negative width, got {:?}", result);
}

#[test]
fn test_invalid_opacity_nan() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10" y="20" width="80" height="80" opacity="NaN" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for NaN opacity, got {:?}", result);
}

#[test]
fn test_invalid_paint_nonexistent_gradient() {
    let svg_data = r##"
        <svg width="100" height="100">
            <circle cx="50" cy="50" r="40" fill="url(#nonexistent)" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(
        matches!(result, Err(SvgError::GradientNotFound(_))),
        "Expected Err(SvgError::GradientNotFound), got {:?}",
        result
    );
}

#[test]
fn test_invalid_paint_color() {
    let svg_data = r##"
        <svg width="100" height="100">
            <circle cx="50" cy="50" r="40" fill="not-a-color" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for invalid color name, got {:?}", result);
}

#[test]
fn test_forward_gradient_reference() {
    let svg_data = r##"
        <svg width="100" height="100">
            <circle cx="50" cy="50" r="40" fill="url(#grad2)" />
            <defs>
                <linearGradient id="grad2" x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#ff0000" stop-opacity="1" />
                    <stop offset="100%" stop-color="#0000ff" stop-opacity="0.5" />
                </linearGradient>
            </defs>
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(
        result.is_err(),
        "Expected Err(SvgError) due to forward gradient reference, got {:?}",
        result
    );
}

#[test]
fn test_deep_group_nesting() {
    let mut svg_data = String::from(r##"<svg width="100" height="100">"##);
    for _ in 0..25 {
        svg_data.push_str("<g>");
    }
    svg_data.push_str(r##"<rect x="0" y="0" width="10" height="10" />"##);
    for _ in 0..25 {
        svg_data.push_str("</g>");
    }
    svg_data.push_str("</svg>");
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_ok() || result.is_err(), "Parse should not panic on depth 25");
}

#[test]
fn test_very_deep_group_nesting() {
    let mut svg_data = String::from(r##"<svg width="100" height="100">"##);
    for _ in 0..1000 {
        svg_data.push_str("<g>");
    }
    svg_data.push_str(r##"<rect x="0" y="0" width="10" height="10" />"##);
    for _ in 0..1000 {
        svg_data.push_str("</g>");
    }
    svg_data.push_str("</svg>");
    let result = parse_svg(svg_data.as_bytes());
    assert!(
        result.is_err(),
        "Expected error for exceeding group nesting limit of 64, got {:?}",
        result
    );
}

#[test]
fn test_invalid_stroke_width_negative() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10" y="20" width="80" height="80" stroke="#000000" stroke-width="-5" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for negative stroke-width, got {:?}", result);
}

#[test]
fn test_invalid_stroke_width_nan() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10" y="20" width="80" height="80" stroke="#000000" stroke-width="NaN" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected Err(SvgError) for NaN stroke-width, got {:?}", result);
}

#[test]
fn test_clamped_opacity_negative_and_overflow() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10" y="20" width="80" height="80" opacity="-0.5" />
            <circle cx="50" cy="50" r="40" opacity="1.5" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 2);
    assert_eq!(as_path(&img.elements[0]).opacity, 0.0);
    assert_eq!(as_path(&img.elements[1]).opacity, 1.0);
}

#[test]
fn test_nan_viewbox() {
    let svg_data = r##"
        <svg width="100" height="100" viewBox="0 0 NaN 100">
            <rect x="0" y="0" width="10" height="10" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for NaN viewBox");
}

#[test]
fn test_zero_or_negative_viewbox() {
    let svg_data = r##"
        <svg width="100" height="100" viewBox="0 0 0 100">
            <rect x="0" y="0" width="10" height="10" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for zero viewBox width");
}

#[test]
fn test_skew_ninety_degrees_is_rejected() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="0" y="0" width="10" height="10" transform="skewX(90)" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for skewX(90) causing infinite tangent");
}

#[test]
fn test_group_nesting_exhaustion() {
    let mut svg_data = String::from(r##"<svg width="100" height="100">"##);
    for _ in 0..70 {
        svg_data.push_str("<g>");
    }
    svg_data.push_str(r##"<rect x="0" y="0" width="10" height="10" />"##);
    for _ in 0..70 {
        svg_data.push_str("</g>");
    }
    svg_data.push_str("</svg>");
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for group nesting depth > 64");
}

#[test]
fn test_clamp_gradient_stop_offset() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <linearGradient id="grad_clamp" x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="-50%" stop-color="#ff0000" />
                    <stop offset="150%" stop-color="#0000ff" />
                </linearGradient>
            </defs>
            <circle cx="50" cy="50" r="40" fill="url(#grad_clamp)" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    let path = as_path(&img.elements[0]);
    if let Some(Background::LinearGradient { color_stops, .. }) = &path.fill {
        assert_eq!(color_stops[0].position, 0.0);
        assert_eq!(color_stops[1].position, 1.0);
    } else {
        panic!("Expected linear gradient fill");
    }
}

#[test]
fn test_zero_dimension_shapes_disable_rendering() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="10" y="10" width="0" height="10" fill="#000000" />
            <circle cx="50" cy="50" r="0" fill="#000000" />
            <ellipse cx="50" cy="50" rx="10" ry="0" fill="#000000" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 3);
    for elem in &img.elements {
        assert!(as_path(elem).path.is_empty());
        assert!(as_path(elem).stroke.is_empty());
    }
}

#[test]
fn test_points_parser_errors() {
    let svg_data = r##"
        <svg width="100" height="100">
            <polyline points="   " />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for empty polyline points");

    let svg_data2 = r##"
        <svg width="100" height="100">
            <polygon points="10,20 30,invalid" />
        </svg>
    "##;
    let result2 = parse_svg(svg_data2.as_bytes());
    assert!(result2.is_err(), "Expected error for invalid characters in points list");
}

#[test]
fn test_nested_defs_gradients() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <defs>
                    <linearGradient id="grad_nested" x1="0%" y1="0%" x2="100%" y2="100%">
                        <stop offset="0%" stop-color="#ff0000" />
                        <stop offset="100%" stop-color="#0000ff" />
                    </linearGradient>
                </defs>
            </defs>
            <circle cx="50" cy="50" r="40" fill="url(#grad_nested)" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
    let path = as_path(&img.elements[0]);
    assert!(path.fill.is_some(), "Expected fill to be parsed correctly inside nested defs");
}

#[test]
fn test_large_coordinates_overflow_to_infinity() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="1e40" y="0" width="1e40" height="10" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(
        result.is_err(),
        "Expected error for coordinates that overflow to infinity, got: {:?}",
        result
    );
}

#[test]
fn test_path_large_coordinates_overflow_to_infinity() {
    let svg_data = r##"
        <svg width="100" height="100">
            <path d="M 1e40 0 L 0 0" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(
        result.is_err(),
        "Expected error for path coordinates that overflow to infinity, got: {:?}",
        result
    );
}

#[test]
fn test_negative_radial_gradient_radius() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <radialGradient id="grad_neg" cx="50%" cy="50%" r="-10%">
                    <stop offset="0%" stop-color="#ff0000" />
                    <stop offset="100%" stop-color="#0000ff" />
                </radialGradient>
            </defs>
            <circle cx="50" cy="50" r="40" fill="url(#grad_neg)" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(
        result.is_err(),
        "Expected error for negative radial gradient radius, got: {:?}",
        result
    );
}

#[test]
fn test_radial_gradient_empty_negative_radius() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <radialGradient id="grad_neg_empty" cx="50%" cy="50%" r="-5" />
            </defs>
            <circle cx="50" cy="50" r="40" fill="url(#grad_neg_empty)" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for empty negative radial gradient radius");
}

#[test]
fn test_circle_coordinate_overflow_to_infinity() {
    let svg_data = r##"
        <svg width="100" height="100">
            <circle cx="1e40" cy="1e40" r="10" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for circle coordinates that overflow");
}

#[test]
fn test_ellipse_coordinate_overflow_to_infinity() {
    let svg_data = r##"
        <svg width="100" height="100">
            <ellipse cx="0" cy="0" rx="1e40" ry="1e40" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error for ellipse coordinates that overflow");
}

#[test]
fn test_nested_svg_dimensions() {
    let svg_data = r##"
        <svg width="100" height="100">
            <svg width="200" height="200">
                <rect x="0" y="0" width="50" height="50" />
            </svg>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.width, 100.0);
    assert_eq!(img.height, 100.0);
}

#[test]
fn test_malformed_nested_svg_override() {
    let svg_data = r##"
        <svg width="100" height="100">
            <g>
                </svg>
                <svg width="200" height="200">
                    <rect x="0" y="0" width="50" height="50" />
                </svg>
            </g>
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error on malformed nested SVG, got: {:?}", result);
}

#[test]
fn test_color_alpha_squaring_bug_fix() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="0" y="0" width="100" height="100"
                fill="rgba(255, 0, 0, 0.5)" fill-opacity="0.8" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    let path = as_path(&img.elements[0]);
    if let Some(Background::Solid { color, opacity }) = &path.fill {
        assert!((color.a - 0.5).abs() < 0.01);
        assert_eq!(*opacity, 0.8);
    } else {
        panic!("Expected solid fill");
    }

    let svg_data_no_fill_opacity = r##"
        <svg width="100" height="100">
            <rect x="0" y="0" width="100" height="100" fill="rgba(255, 0, 0, 0.5)" />
        </svg>
    "##;
    let img2 = parse_svg(svg_data_no_fill_opacity.as_bytes()).unwrap();
    let path2 = as_path(&img2.elements[0]);
    if let Some(Background::Solid { color, opacity }) = &path2.fill {
        assert!((color.a - 0.5).abs() < 0.01);
        assert_eq!(*opacity, 1.0);
    } else {
        panic!("Expected solid fill");
    }
}

#[test]
fn test_use_cycle_detection() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <g id="a">
                    <use href="#b" />
                </g>
                <g id="b">
                    <use href="#a" />
                </g>
            </defs>
            <use href="#a" />
        </svg>
    "##;
    let result = parse_svg(svg_data.as_bytes());
    assert!(result.is_err(), "Expected error due to cycle in <use> elements");
    if let Err(SvgError::MalformedSvg(msg)) = result {
        assert!(
            msg.contains("Maximum recursion depth exceeded"),
            "Unexpected error message: {}",
            msg
        );
    } else {
        panic!("Expected SvgError::MalformedSvg");
    }
}

#[test]
fn test_empty_path_handling() {
    let svg_data = r##"
        <svg width="100" height="100">
            <path d="" />
            <path d="   " />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 2);
    assert!(as_path(&img.elements[0]).path.is_empty());
    assert!(as_path(&img.elements[0]).stroke.is_empty());
    assert!(as_path(&img.elements[1]).path.is_empty());
    assert!(as_path(&img.elements[1]).stroke.is_empty());
}

#[test]
fn test_skip_shape_children() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect x="0" y="0" width="10" height="10">
                <circle cx="50" cy="50" r="40" />
            </rect>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
}

#[test]
fn test_xml_escaping_in_attributes() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <g id="a" test-attr="&quot;value&quot;">
                    <rect x="0" y="0" width="10" height="10" />
                </g>
            </defs>
            <use href="#a" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
}

#[test]
fn test_use_referencing_element_outside_defs() {
    let svg_data = r##"
        <svg width="100" height="100">
            <rect id="rect_outside" x="10" y="10" width="20" height="20" fill="red" />
            <use href="#rect_outside" x="50" y="50" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 2);

    assert_eq!(as_path(&img.elements[0]).transform.m31, 0.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 0.0);

    assert_eq!(as_path(&img.elements[1]).transform.m31, 50.0);
    assert_eq!(as_path(&img.elements[1]).transform.m32, 50.0);
}

#[test]
fn test_use_referencing_nested_element() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <g id="group_inside_defs">
                    <rect id="rect_inside_defs" x="10" y="10" width="20" height="20" fill="red" />
                </g>
            </defs>
            <use href="#rect_inside_defs" x="50" y="50" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);

    assert_eq!(as_path(&img.elements[0]).transform.m31, 50.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 50.0);
}

#[test]
fn test_robust_url_parsing() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <linearGradient id="g1" x1="0" y1="0" x2="1" y2="0">
                    <stop offset="0%" stop-color="red" />
                    <stop offset="100%" stop-color="blue" />
                </linearGradient>
            </defs>
            <rect x="0" y="0" width="10" height="10" fill="url(#g1)" />
            <rect x="10" y="0" width="10" height="10" fill="url( #g1 )" />
            <rect x="20" y="0" width="10" height="10" fill="url('#g1')" />
            <rect x="30" y="0" width="10" height="10" fill="url( '#g1' )" />
            <rect x="40" y="0" width="10" height="10" fill='url("#g1")' />
            <rect x="50" y="0" width="10" height="10" fill='url( "#g1" )' />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 6);
    for i in 0..6 {
        match as_path(&img.elements[i]).fill {
            Some(Background::LinearGradient { .. }) => {}
            ref other => panic!("Element {} expected LinearGradient, got {:?}", i, other),
        }
    }
}

#[test]
fn test_gradient_stop_style() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <linearGradient id="grad1" x1="0" y1="0" x2="1" y2="0">
                    <stop offset="0%" style="stop-color: red; stop-opacity: 0.8" />
                    <stop offset="100%" style=" ignored-prop: val:with:colons ; stop-color: blue " />
                </linearGradient>
            </defs>
            <rect x="0" y="0" width="100" height="100" fill="url(#grad1)" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
    let path = as_path(&img.elements[0]);
    if let Some(Background::LinearGradient { color_stops, .. }) = &path.fill {
        assert_eq!(color_stops.len(), 2);
        assert_eq!(color_stops[0].color.r, 1.0);
        assert!((color_stops[0].color.a - 0.8).abs() < 0.01);
        assert_eq!(color_stops[1].color.b, 1.0);
        assert_eq!(color_stops[1].color.a, 1.0);
    } else {
        panic!("Expected linear gradient fill");
    }
}

#[test]
fn test_viewbox_scaling_uniform_meet() {
    let svg_data = r##"
        <svg width="200" height="200" viewBox="0 0 100 100">
            <rect x="10" y="10" width="80" height="80" fill="#f00"/>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.width, 200.0);
    assert_eq!(img.height, 200.0);
    assert_eq!(img.elements.len(), 1);
    assert_eq!(as_path(&img.elements[0]).transform.m11, 2.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 2.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 0.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 0.0);
}

#[test]
fn test_viewbox_scaling_non_uniform_none() {
    let svg_data = r##"
        <svg width="200" height="100" viewBox="0 0 100 100" preserveAspectRatio="none">
            <rect x="0" y="0" width="10" height="10" fill="#f00"/>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.width, 200.0);
    assert_eq!(img.height, 100.0);
    assert_eq!(img.elements.len(), 1);
    assert_eq!(as_path(&img.elements[0]).transform.m11, 2.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 0.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 0.0);
}

#[test]
fn test_viewbox_preserve_aspect_ratio_meet_centering() {
    let svg_data = r##"
        <svg width="200" height="100" viewBox="0 0 100 100" preserveAspectRatio="xMidYMid meet">
            <rect x="0" y="0" width="10" height="10" fill="#f00"/>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.width, 200.0);
    assert_eq!(img.height, 100.0);
    assert_eq!(img.elements.len(), 1);
    assert_eq!(as_path(&img.elements[0]).transform.m11, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 50.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 0.0);
}

#[test]
fn test_viewbox_preserve_aspect_ratio_slice() {
    let svg_data = r##"
        <svg width="200" height="100" viewBox="0 0 100 100" preserveAspectRatio="xMidYMid slice">
            <rect x="0" y="0" width="10" height="10" fill="#f00"/>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.width, 200.0);
    assert_eq!(img.height, 100.0);
    assert_eq!(img.elements.len(), 1);
    assert_eq!(as_path(&img.elements[0]).transform.m11, 2.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 2.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 0.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, -50.0);
}

#[test]
fn test_viewbox_preserve_aspect_ratio_alignments() {
    let svg_min_min = r##"
        <svg width="200" height="100" viewBox="0 0 100 100" preserveAspectRatio="xMinYMin meet">
            <rect x="0" y="0" width="10" height="10"/>
        </svg>
    "##;
    let img = parse_svg(svg_min_min.as_bytes()).unwrap();
    assert_eq!(as_path(&img.elements[0]).transform.m11, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 0.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 0.0);

    let svg_max_max = r##"
        <svg width="200" height="100" viewBox="0 0 100 100" preserveAspectRatio="xMaxYMax meet">
            <rect x="0" y="0" width="10" height="10"/>
        </svg>
    "##;
    let img = parse_svg(svg_max_max.as_bytes()).unwrap();
    assert_eq!(as_path(&img.elements[0]).transform.m11, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 100.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 0.0);

    let svg_min_mid = r##"
        <svg width="200" height="100" viewBox="0 0 100 100" preserveAspectRatio="xMinYMid meet">
            <rect x="0" y="0" width="10" height="10"/>
        </svg>
    "##;
    let img = parse_svg(svg_min_mid.as_bytes()).unwrap();
    assert_eq!(as_path(&img.elements[0]).transform.m11, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 1.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 0.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 0.0);
}

#[test]
fn test_viewbox_intrinsic_size_inference() {
    let svg1 = r##"
        <svg width="200" viewBox="0 0 100 50">
            <rect x="0" y="0" width="10" height="10"/>
        </svg>
    "##;
    let img1 = parse_svg(svg1.as_bytes()).unwrap();
    assert_eq!(img1.width, 200.0);
    assert_eq!(img1.height, 100.0);

    let svg2 = r##"
        <svg height="100" viewBox="0 0 100 50">
            <rect x="0" y="0" width="10" height="10"/>
        </svg>
    "##;
    let img2 = parse_svg(svg2.as_bytes()).unwrap();
    assert_eq!(img2.width, 200.0);
    assert_eq!(img2.height, 100.0);

    let svg3 = r##"
        <svg viewBox="0 0 100 50">
            <rect x="0" y="0" width="10" height="10"/>
        </svg>
    "##;
    let img3 = parse_svg(svg3.as_bytes()).unwrap();
    assert_eq!(img3.width, 100.0);
    assert_eq!(img3.height, 50.0);
}

#[test]
fn test_nested_svg_viewbox_scaling() {
    let svg_data = r##"
        <svg width="200" height="200" viewBox="0 0 100 100">
            <svg x="20" y="20" width="40" height="40" viewBox="0 0 10 10">
                <rect x="0" y="0" width="10" height="10"/>
            </svg>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
    assert_eq!(as_path(&img.elements[0]).transform.m11, 8.0);
    assert_eq!(as_path(&img.elements[0]).transform.m22, 8.0);
    assert_eq!(as_path(&img.elements[0]).transform.m31, 40.0);
    assert_eq!(as_path(&img.elements[0]).transform.m32, 40.0);
}

#[test]
fn test_viewbox_regression_malformed() {
    let svg1 = r##"<svg viewBox="0 0 -10 100"><rect x="0" y="0" width="10" height="10"/></svg>"##;
    assert!(parse_svg(svg1.as_bytes()).is_err());
    let svg2 = r##"<svg viewBox="0 0 10 -100"><rect x="0" y="0" width="10" height="10"/></svg>"##;
    assert!(parse_svg(svg2.as_bytes()).is_err());
    let svg3 = r##"<svg viewBox="0 0 0 100"><rect x="0" y="0" width="10" height="10"/></svg>"##;
    assert!(parse_svg(svg3.as_bytes()).is_err());
    let svg4 = r##"<svg viewBox="0 0 NaN 100"><rect x="0" y="0" width="10" height="10"/></svg>"##;
    assert!(parse_svg(svg4.as_bytes()).is_err());
}

#[test]
fn test_parse_length_physical_units() {
    let vp = Viewport::default();
    assert!((parse_length("1in", LengthAxis::Horizontal, &vp).unwrap() - 96.0).abs() < 1e-4);
    assert!((parse_length("2.54cm", LengthAxis::Horizontal, &vp).unwrap() - 96.0).abs() < 1e-4);
    assert!((parse_length("25.4mm", LengthAxis::Horizontal, &vp).unwrap() - 96.0).abs() < 1e-4);
    assert!((parse_length("72pt", LengthAxis::Horizontal, &vp).unwrap() - 96.0).abs() < 1e-4);
    assert!((parse_length("1pc", LengthAxis::Horizontal, &vp).unwrap() - 16.0).abs() < 1e-4);
    assert!((parse_length("1em", LengthAxis::Horizontal, &vp).unwrap() - 16.0).abs() < 1e-4);
    assert!((parse_length("1ex", LengthAxis::Horizontal, &vp).unwrap() - 8.0).abs() < 1e-4);
    assert!((parse_length("10px", LengthAxis::Horizontal, &vp).unwrap() - 10.0).abs() < 1e-4);
    assert!((parse_length("10", LengthAxis::Horizontal, &vp).unwrap() - 10.0).abs() < 1e-4);
}

#[test]
fn test_parse_length_percentage_units() {
    let vp = Viewport::new(400.0, 300.0);
    assert_eq!(parse_length("50%", LengthAxis::Horizontal, &vp).unwrap(), 200.0);
    assert_eq!(parse_length("25%", LengthAxis::Vertical, &vp).unwrap(), 75.0);
    let diag = ((400.0f32 * 400.0 + 300.0 * 300.0) / 2.0).sqrt();
    assert!((parse_length("10%", LengthAxis::Diagonal, &vp).unwrap() - 0.10 * diag).abs() < 1e-4);
}

fn get_bbox(elem: &VectorElement) -> (f32, f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for pe in &as_path(elem).path {
        for cmd in &pe.commands {
            let (x, y) = match *cmd {
                PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } => (x, y),
                PathCommand::QuadTo { x, y, .. } | PathCommand::CubicTo { x, y, .. } => (x, y),
                _ => continue,
            };
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    (min_x, min_y, max_x - min_x, max_y - min_y)
}

#[test]
fn test_svg_shapes_with_units() {
    let svg_data = r##"
        <svg width="2in" height="1.5in" viewBox="0 0 192 144">
            <rect x="10%" y="10%" width="1in" height="1cm" />
            <circle cx="50%" cy="50%" r="20%" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 2);

    let (rx, ry, rw, rh) = get_bbox(&img.elements[0]);
    assert!((rx - 19.2).abs() < 1e-3, "Expected rect x=19.2, got {}", rx);
    assert!((ry - 14.4).abs() < 1e-3, "Expected rect y=14.4, got {}", ry);
    assert!((rw - 96.0).abs() < 1e-3, "Expected rect w=96.0, got {}", rw);
    assert!((rh - 37.795277).abs() < 1e-3, "Expected rect h≈37.795277, got {}", rh);

    let (cx_min, cy_min, cw, ch) = get_bbox(&img.elements[1]);
    let center_x = cx_min + cw / 2.0;
    let center_y = cy_min + ch / 2.0;
    let r = cw / 2.0;
    assert!((center_x - 96.0).abs() < 1e-3, "Expected circle cx=96.0, got {}", center_x);
    assert!((center_y - 72.0).abs() < 1e-3, "Expected circle cy=72.0, got {}", center_y);
    let diag = ((192.0f32 * 192.0 + 144.0 * 144.0) / 2.0).sqrt();
    let expected_r = 0.20 * diag;
    assert!((r - expected_r).abs() < 1e-3, "Expected circle r≈{}, got {}", expected_r, r);
}

#[test]
fn test_gradient_units_user_space_on_use_percentages() {
    let svg_data = r##"
        <svg width="500" height="400">
            <defs>
                <linearGradient
                    id="g1"
                    x1="10%" y1="20%"
                    x2="90%" y2="80%"
                    gradientUnits="userSpaceOnUse"
                >
                    <stop offset="0%" stop-color="#ff0000" />
                    <stop offset="100%" stop-color="#0000ff" />
                </linearGradient>
            </defs>
            <rect x="0" y="0" width="500" height="400" fill="url(#g1)" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
    if let Some(Background::LinearGradient { start_x, start_y, end_x, end_y, .. }) =
        &as_path(&img.elements[0]).fill
    {
        // For bbox x=0, y=0, w=500, h=400, resolved user space coordinates are:
        // x1=50, y1=80, x2=450, y2=320.
        // Normalized against bbox (500x400):
        // start_x = 50/500 = 0.1, start_y = 80/400 = 0.2
        // end_x = 450/500 = 0.9, end_y = 320/400 = 0.8
        assert!((start_x - 0.1).abs() < 1e-4, "Expected start_x=0.1, got {}", start_x);
        assert!((start_y - 0.2).abs() < 1e-4, "Expected start_y=0.2, got {}", start_y);
        assert!((end_x - 0.9).abs() < 1e-4, "Expected end_x=0.9, got {}", end_x);
        assert!((end_y - 0.8).abs() < 1e-4, "Expected end_y=0.8, got {}", end_y);
    } else {
        panic!("Expected linear gradient fill");
    }
}

#[test]
fn test_gradient_units_object_bounding_box_percentages() {
    let svg_data = r##"
        <svg width="500" height="400">
            <defs>
                <linearGradient
                    id="g2"
                    x1="10%" y1="0%"
                    x2="100%" y2="0%"
                    gradientUnits="objectBoundingBox"
                >
                    <stop offset="0%" stop-color="#ff0000" />
                    <stop offset="100%" stop-color="#0000ff" />
                </linearGradient>
            </defs>
            <rect x="100" y="100" width="200" height="100" fill="url(#g2)" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
    if let Some(Background::LinearGradient { start_x, start_y, end_x, end_y, .. }) =
        &as_path(&img.elements[0]).fill
    {
        assert!((start_x - 0.1).abs() < 1e-4, "Expected start_x=0.1, got {}", start_x);
        assert!((start_y - 0.0).abs() < 1e-4, "Expected start_y=0.0, got {}", start_y);
        assert!((end_x - 1.0).abs() < 1e-4, "Expected end_x=1.0, got {}", end_x);
        assert!((end_y - 0.0).abs() < 1e-4, "Expected end_y=0.0, got {}", end_y);
    } else {
        panic!("Expected linear gradient fill");
    }
}

#[test]
fn test_nested_svg_viewport_percentage_resolution() {
    let svg_data = r##"
        <svg width="400" height="300">
            <rect x="50%" y="50%" width="25%" height="25%" />
            <svg x="50" y="50" width="100" height="200">
                <rect x="50%" y="50%" width="25%" height="25%" />
            </svg>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 2);

    // First rect: resolved against 400x300 root viewport
    let (r1_x, r1_y, r1_w, r1_h) = get_bbox(&img.elements[0]);
    assert!((r1_x - 200.0).abs() < 1e-3, "Expected r1_x=200.0, got {}", r1_x);
    assert!((r1_y - 150.0).abs() < 1e-3, "Expected r1_y=150.0, got {}", r1_y);
    assert!((r1_w - 100.0).abs() < 1e-3, "Expected r1_w=100.0, got {}", r1_w);
    assert!((r1_h - 75.0).abs() < 1e-3, "Expected r1_h=75.0, got {}", r1_h);

    // Second rect: resolved against 100x200 local nested viewport
    let (r2_x, r2_y, r2_w, r2_h) = get_bbox(&img.elements[1]);
    assert!((r2_x - 50.0).abs() < 1e-3, "Expected r2_x=50.0, got {}", r2_x);
    assert!((r2_y - 100.0).abs() < 1e-3, "Expected r2_y=100.0, got {}", r2_y);
    assert!((r2_w - 25.0).abs() < 1e-3, "Expected r2_w=25.0, got {}", r2_w);
    assert!((r2_h - 50.0).abs() < 1e-3, "Expected r2_h=50.0, got {}", r2_h);
}

#[test]
fn test_stroke_miterlimit_default_and_custom() {
    let svg_default = r##"
        <svg width="200" height="200">
            <polyline
                points="0,0 50,100 100,0"
                stroke="#000"
                stroke-width="10"
                stroke-linejoin="miter"
            />
        </svg>
    "##;
    let svg_custom_2 = r##"
        <svg width="200" height="200">
            <polyline
                points="0,0 50,100 100,0"
                stroke="#000"
                stroke-width="10"
                stroke-linejoin="miter"
                stroke-miterlimit="2"
            />
        </svg>
    "##;
    let svg_custom_10 = r##"
        <svg width="200" height="200">
            <polyline
                points="0,0 50,100 100,0"
                stroke="#000"
                stroke-width="10"
                stroke-linejoin="miter"
                stroke-miterlimit="10"
            />
        </svg>
    "##;

    let img_default = parse_svg(svg_default.as_bytes()).unwrap();
    let img_custom_2 = parse_svg(svg_custom_2.as_bytes()).unwrap();
    let img_custom_10 = parse_svg(svg_custom_10.as_bytes()).unwrap();

    assert_eq!(img_default.elements.len(), 1);
    assert_eq!(img_custom_2.elements.len(), 1);
    assert_eq!(img_custom_10.elements.len(), 1);

    assert!(!as_path(&img_default.elements[0]).stroke.is_empty());
    assert!(!as_path(&img_custom_2.elements[0]).stroke.is_empty());
    assert!(!as_path(&img_custom_10.elements[0]).stroke.is_empty());

    assert_ne!(as_path(&img_custom_2.elements[0]).stroke, as_path(&img_default.elements[0]).stroke);
    assert_eq!(
        as_path(&img_custom_10.elements[0]).stroke,
        as_path(&img_default.elements[0]).stroke
    );
}

#[test]
fn test_stroke_miterlimit_group_inheritance() {
    let svg_data = r##"
        <svg width="200" height="200">
            <g stroke-miterlimit="8">
                <polyline
                    points="0,0 50,100 100,0"
                    stroke="#000"
                    stroke-width="10"
                    stroke-linejoin="miter"
                />
                <polyline
                    points="0,0 50,100 100,0"
                    stroke="#000"
                    stroke-width="10"
                    stroke-linejoin="miter"
                    stroke-miterlimit="1.5"
                />
            </g>
        </svg>
    "##;
    let svg_ref_8 = r##"
        <svg width="200" height="200">
            <polyline
                points="0,0 50,100 100,0"
                stroke="#000"
                stroke-width="10"
                stroke-linejoin="miter"
                stroke-miterlimit="8"
            />
        </svg>
    "##;
    let svg_ref_1_5 = r##"
        <svg width="200" height="200">
            <polyline
                points="0,0 50,100 100,0"
                stroke="#000"
                stroke-width="10"
                stroke-linejoin="miter"
                stroke-miterlimit="1.5"
            />
        </svg>
    "##;

    let img = parse_svg(svg_data.as_bytes()).unwrap();
    let img_ref_8 = parse_svg(svg_ref_8.as_bytes()).unwrap();
    let img_ref_1_5 = parse_svg(svg_ref_1_5.as_bytes()).unwrap();

    assert_eq!(img.elements.len(), 2);
    assert_eq!(as_path(&img.elements[0]).stroke, as_path(&img_ref_8.elements[0]).stroke);
    assert_eq!(as_path(&img.elements[1]).stroke, as_path(&img_ref_1_5.elements[0]).stroke);
    assert_ne!(as_path(&img.elements[0]).stroke, as_path(&img.elements[1]).stroke);
}

#[test]
fn test_stroke_miterlimit_invalid_values() {
    let invalid_values = ["0.5", "0.0", "-1.0", "-4.0", "NaN", "invalid"];
    for val in invalid_values {
        let svg_data = format!(
            r##"
            <svg width="200" height="200">
                <polyline
                    points="0,0 50,100 100,0"
                    stroke="#000"
                    stroke-width="10"
                    stroke-miterlimit="{}"
                />
            </svg>
            "##,
            val
        );
        let result = parse_svg(svg_data.as_bytes());
        assert!(
            result.is_err(),
            "Expected Err(SvgError::InvalidPaint) for stroke-miterlimit='{}', got {:?}",
            val,
            result
        );
    }
}

#[test]
fn test_group_opacity_emits_push_pop_markers() {
    let svg_data = r##"
        <svg width="100" height="100">
            <g opacity="0.6">
                <rect x="0" y="0" width="10" height="10" />
                <circle cx="5" cy="5" r="5" />
            </g>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 4);
    match &img.elements[0] {
        VectorElement::PushGroup { opacity, bounds } => {
            assert_eq!(*opacity, 0.6);
            assert!(bounds.is_some());
            let b = bounds.unwrap();
            assert_eq!(b.x, 0.0);
            assert_eq!(b.y, 0.0);
            assert_eq!(b.width, 10.0);
            assert_eq!(b.height, 10.0);
        }
        other => panic!("Expected PushGroup, got {:?}", other),
    }
    match &img.elements[1] {
        VectorElement::Path(p) => assert_eq!(p.opacity, 1.0),
        other => panic!("Expected Path, got {:?}", other),
    }
    match &img.elements[2] {
        VectorElement::Path(p) => assert_eq!(p.opacity, 1.0),
        other => panic!("Expected Path, got {:?}", other),
    }
    match &img.elements[3] {
        VectorElement::PopGroup => {}
        other => panic!("Expected PopGroup, got {:?}", other),
    }
}

#[test]
fn test_group_nested_opacity() {
    let svg_data = r##"
        <svg width="100" height="100">
            <g opacity="0.5">
                <g opacity="0.8">
                    <rect x="0" y="0" width="10" height="10" />
                </g>
            </g>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 5);
    match &img.elements[0] {
        VectorElement::PushGroup { opacity, .. } => assert_eq!(*opacity, 0.5),
        other => panic!("Expected PushGroup(0.5), got {:?}", other),
    }
    match &img.elements[1] {
        VectorElement::PushGroup { opacity, .. } => assert_eq!(*opacity, 0.8),
        other => panic!("Expected PushGroup(0.8), got {:?}", other),
    }
    assert!(matches!(&img.elements[2], VectorElement::Path(_)));
    assert!(matches!(&img.elements[3], VectorElement::PopGroup));
    assert!(matches!(&img.elements[4], VectorElement::PopGroup));
}

#[test]
fn test_group_without_opacity_does_not_emit_push_pop() {
    let svg_data = r##"
        <svg width="100" height="100">
            <g fill="#ff0000">
                <rect x="0" y="0" width="10" height="10" />
            </g>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 1);
    assert!(matches!(&img.elements[0], VectorElement::Path(_)));
}

#[test]
fn test_use_with_opacity_emits_push_pop_markers() {
    let svg_data = r##"
        <svg width="100" height="100">
            <defs>
                <rect id="r1" x="0" y="0" width="10" height="10" fill="red" />
            </defs>
            <use href="#r1" opacity="0.4" />
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 3);
    match &img.elements[0] {
        VectorElement::PushGroup { opacity, .. } => assert_eq!(*opacity, 0.4),
        other => panic!("Expected PushGroup(0.4), got {:?}", other),
    }
    assert!(matches!(&img.elements[1], VectorElement::Path(_)));
    assert!(matches!(&img.elements[2], VectorElement::PopGroup));
}

#[test]
fn test_nested_svg_with_opacity_emits_push_pop_markers() {
    let svg_data = r##"
        <svg width="100" height="100">
            <svg x="10" y="10" width="50" height="50" opacity="0.6">
                <rect x="0" y="0" width="20" height="20" fill="blue" />
            </svg>
        </svg>
    "##;
    let img = parse_svg(svg_data.as_bytes()).unwrap();
    assert_eq!(img.elements.len(), 3);
    match &img.elements[0] {
        VectorElement::PushGroup { opacity, .. } => assert_eq!(*opacity, 0.6),
        other => panic!("Expected PushGroup(0.6), got {:?}", other),
    }
    assert!(matches!(&img.elements[1], VectorElement::Path(_)));
    assert!(matches!(&img.elements[2], VectorElement::PopGroup));
}
