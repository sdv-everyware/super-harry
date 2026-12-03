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

use display_list::{DisplayListAppearance, DisplayListEntry};
use har_graphics_types::{PathCommand, PathElement, WindingRule};
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::shape::VectorPath;
use squoosh::drawable::style::{Background, Stroke, StrokeAlign, StrokeWeight, Style};

#[cfg(feature = "headless")]
use crate::renderer_setup::RendererManager;
#[cfg(feature = "headless")]
use display_list::DisplayList;
#[cfg(feature = "headless")]
use har_looper_headless::looper::LooperImpl;
#[cfg(feature = "headless")]
use har_platform_api::looper::{
    DisplayId, ImageKeyMap, Looper, LooperMessage, ViewDescriptor, ViewDescriptors,
};
#[cfg(feature = "headless")]
use std::sync::Arc;

pub fn comparison_wrapper(
    ref_rgba: &image::ImageBuffer<image::Rgba<u8>, Vec<u8>>,
    test_rgba: &image::ImageBuffer<image::Rgba<u8>, Vec<u8>>,
) -> Result<image_compare::Similarity, String> {
    image_compare::rgba_hybrid_compare(ref_rgba, test_rgba)
        .map_err(|e| format!("Comparison failed: {:?}", e))
}

fn translate_transform(ts: tiny_skia::Transform) -> squoosh::drawable::transform::Transform {
    squoosh::drawable::transform::Transform {
        m11: ts.sx,
        m12: ts.ky,
        m13: 0.0,
        m14: 0.0,
        m21: ts.kx,
        m22: ts.sy,
        m23: 0.0,
        m24: 0.0,
        m31: 0.0,
        m32: 0.0,
        m33: 1.0,
        m34: 0.0,
        m41: ts.tx,
        m42: ts.ty,
        m43: 0.0,
        m44: 1.0,
    }
}

/// Traverses a usvg Group node recursively and flattens it into a list of DisplayListEntries.
///
/// This function walks the usvg tree, accumulating transform matrices and opacity values,
/// and converts renderable leaf nodes (like paths) into `DisplayListEntry` items.
///
/// # Arguments
///
/// * `group` - The usvg Group node to traverse.
/// * `entries` - The vector to collect the flattened `DisplayListEntry` items.
/// * `parent_opacity` - The accumulated opacity from parent nodes.
/// * `accumulated_ts` - The accumulated transform matrix from parent nodes.
pub fn traverse_node<'a>(
    group: &resvg::usvg::Group,
    entries: &mut Vec<DisplayListEntry<'a>>,
    parent_opacity: f32,
    accumulated_ts: tiny_skia::Transform,
) {
    let group_opacity = parent_opacity * group.opacity().get();
    let group_ts = accumulated_ts.pre_concat(group.transform());

    for child in group.children() {
        match child {
            resvg::usvg::Node::Group(g) => {
                traverse_node(g, entries, group_opacity, group_ts);
            }
            resvg::usvg::Node::Path(path) => {
                let bbox = path.bounding_box();
                let combined_ts = group_ts.pre_translate(bbox.x(), bbox.y());

                entries.push(DisplayListEntry {
                    bounds: Rect::zero(),
                    absolute_bounds: Rect::zero(),
                    appearance: DisplayListAppearance::PushTransform3D {
                        transform: translate_transform(combined_ts),
                        level: 0,
                    },
                    name: None,
                    interactive: false,
                });

                if let Some(entry) = convert_path_node(path, group_opacity) {
                    entries.push(entry);
                }

                entries.push(DisplayListEntry {
                    bounds: Rect::zero(),
                    absolute_bounds: Rect::zero(),
                    appearance: DisplayListAppearance::PopTransform3D { level: 0 },
                    name: None,
                    interactive: false,
                });
            }
            _ => {}
        }
    }
}

fn convert_paint(paint: &resvg::usvg::Paint, opacity: f32, rect: &Rect) -> Background {
    match paint {
        resvg::usvg::Paint::Color(c) => {
            let color = har_graphics_types::Color {
                r: c.red as f32 / 255.0,
                g: c.green as f32 / 255.0,
                b: c.blue as f32 / 255.0,
                a: 1.0,
            };
            Background::Solid { color, opacity }
        }
        resvg::usvg::Paint::LinearGradient(lg) => {
            let color_stops = lg
                .stops()
                .iter()
                .map(|stop| {
                    let c = stop.color();
                    let stop_opacity = stop.opacity().get();
                    har_graphics_types::ColorStop {
                        position: stop.offset().get(),
                        color: har_graphics_types::Color {
                            r: c.red as f32 / 255.0,
                            g: c.green as f32 / 255.0,
                            b: c.blue as f32 / 255.0,
                            a: 1.0,
                        },
                        opacity: stop_opacity,
                    }
                })
                .collect();

            let mut sx = lg.x1();
            let mut sy = lg.y1();
            let mut ex = lg.x2();
            let mut ey = lg.y2();
            sx = (sx - rect.x) / rect.width;
            sy = (sy - rect.y) / rect.height;
            ex = (ex - rect.x) / rect.width;
            ey = (ey - rect.y) / rect.height;

            Background::LinearGradient {
                start_x: sx,
                start_y: sy,
                end_x: ex,
                end_y: ey,
                color_stops,
            }
        }
        resvg::usvg::Paint::RadialGradient(rg) => {
            let color_stops = rg
                .stops()
                .iter()
                .map(|stop| {
                    let c = stop.color();
                    let stop_opacity = stop.opacity().get();
                    har_graphics_types::ColorStop {
                        position: stop.offset().get(),
                        color: har_graphics_types::Color {
                            r: c.red as f32 / 255.0,
                            g: c.green as f32 / 255.0,
                            b: c.blue as f32 / 255.0,
                            a: 1.0,
                        },
                        opacity: stop_opacity,
                    }
                })
                .collect();

            let mut cx = rg.cx();
            let mut cy = rg.cy();
            let mut rx = rg.r().get();
            let mut ry = rg.r().get();
            cx = (cx - rect.x) / rect.width;
            cy = (cy - rect.y) / rect.height;
            rx /= rect.width;
            ry /= rect.height;

            Background::RadialGradient {
                center_x: cx,
                center_y: cy,
                angle: 0.0,
                radius_x: rx,
                radius_y: ry,
                color_stops,
            }
        }
        _ => Background::None,
    }
}

fn convert_path_node<'a>(
    path: &resvg::usvg::Path,
    group_opacity: f32,
) -> Option<DisplayListEntry<'a>> {
    let bbox = path.bounding_box();
    let ox = bbox.x();
    let oy = bbox.y();
    let local_bounds = Rect::new(0.0, 0.0, bbox.width(), bbox.height());
    let bounds = Rect::new(bbox.x(), bbox.y(), bbox.width(), bbox.height());

    // 1. Path commands
    let mut path_commands = Vec::new();
    for segment in path.data().segments() {
        match segment {
            tiny_skia::PathSegment::MoveTo(p) => {
                path_commands.push(PathCommand::MoveTo { x: p.x - ox, y: p.y - oy });
            }
            tiny_skia::PathSegment::LineTo(p) => {
                path_commands.push(PathCommand::LineTo { x: p.x - ox, y: p.y - oy });
            }
            tiny_skia::PathSegment::QuadTo(p0, p1) => {
                path_commands.push(PathCommand::QuadTo {
                    px: p0.x - ox,
                    py: p0.y - oy,
                    x: p1.x - ox,
                    y: p1.y - oy,
                });
            }
            tiny_skia::PathSegment::CubicTo(p0, p1, p2) => {
                path_commands.push(PathCommand::CubicTo {
                    p1_x: p0.x - ox,
                    p1_y: p0.y - oy,
                    p2_x: p1.x - ox,
                    p2_y: p1.y - oy,
                    x: p2.x - ox,
                    y: p2.y - oy,
                });
            }
            tiny_skia::PathSegment::Close => {
                path_commands.push(PathCommand::Close);
            }
        }
    }

    // 2. Fill background
    let mut background = Vec::new();
    let mut winding_rule = WindingRule::NonZero;
    if let Some(fill) = path.fill() {
        winding_rule = match fill.rule() {
            resvg::usvg::FillRule::NonZero => WindingRule::NonZero,
            resvg::usvg::FillRule::EvenOdd => WindingRule::EvenOdd,
        };
        let opacity = fill.opacity().get() * group_opacity;
        let fill_bg = convert_paint(fill.paint(), opacity, &bounds);
        if fill_bg != Background::None {
            background.push(fill_bg);
        }
    }

    // 3. Stroke style and stroke path
    let mut stroke = Stroke::default();
    let mut stroke_path = VectorPath::from(vec![]);
    if let Some(s) = path.stroke() {
        let opacity = s.opacity().get() * group_opacity;
        let stroke_weight = s.width().get();
        stroke.stroke_weight = StrokeWeight::Uniform(stroke_weight);
        stroke.stroke_align = StrokeAlign::Center;

        let stroke_bg = convert_paint(s.paint(), opacity, &bounds);
        if stroke_bg != Background::None {
            stroke.strokes.push(stroke_bg);
        }

        // Pre-expand the stroke path using tiny_skia::PathStroker
        let skia_stroke = tiny_skia::Stroke {
            width: stroke_weight,
            line_cap: match s.linecap() {
                resvg::usvg::LineCap::Butt => tiny_skia::LineCap::Butt,
                resvg::usvg::LineCap::Round => tiny_skia::LineCap::Round,
                resvg::usvg::LineCap::Square => tiny_skia::LineCap::Square,
            },
            line_join: match s.linejoin() {
                resvg::usvg::LineJoin::Miter => tiny_skia::LineJoin::Miter,
                resvg::usvg::LineJoin::MiterClip => tiny_skia::LineJoin::MiterClip,
                resvg::usvg::LineJoin::Round => tiny_skia::LineJoin::Round,
                resvg::usvg::LineJoin::Bevel => tiny_skia::LineJoin::Bevel,
            },
            miter_limit: s.miterlimit().get(),
            dash: None,
        };

        if let Some(stroked_skia_path) =
            tiny_skia::PathStroker::new().stroke(path.data(), &skia_stroke, 1.0)
        {
            let mut stroke_commands = Vec::new();
            for segment in stroked_skia_path.segments() {
                match segment {
                    tiny_skia::PathSegment::MoveTo(p) => {
                        stroke_commands.push(PathCommand::MoveTo { x: p.x - ox, y: p.y - oy });
                    }
                    tiny_skia::PathSegment::LineTo(p) => {
                        stroke_commands.push(PathCommand::LineTo { x: p.x - ox, y: p.y - oy });
                    }
                    tiny_skia::PathSegment::QuadTo(p0, p1) => {
                        stroke_commands.push(PathCommand::QuadTo {
                            px: p0.x - ox,
                            py: p0.y - oy,
                            x: p1.x - ox,
                            y: p1.y - oy,
                        });
                    }
                    tiny_skia::PathSegment::CubicTo(p0, p1, p2) => {
                        stroke_commands.push(PathCommand::CubicTo {
                            p1_x: p0.x - ox,
                            p1_y: p0.y - oy,
                            p2_x: p1.x - ox,
                            p2_y: p1.y - oy,
                            x: p2.x - ox,
                            y: p2.y - oy,
                        });
                    }
                    tiny_skia::PathSegment::Close => {
                        stroke_commands.push(PathCommand::Close);
                    }
                }
            }
            stroke_path = VectorPath::from(vec![PathElement {
                commands: stroke_commands,
                winding_rule: WindingRule::NonZero,
            }]);
        }
    }

    // 5. Overall style
    let style = Style {
        background,
        stroke,
        opacity: 1.0, // overall path opacity handled by fill/stroke opacities
        transform: None,
        ..Default::default()
    };

    // 6. VectorPaths
    let fill_path =
        VectorPath::from(vec![PathElement { commands: path_commands, winding_rule: winding_rule }]);

    let appearance =
        DisplayListAppearance::Path { path: fill_path, stroke: stroke_path, style: style.into() };

    Some(DisplayListEntry {
        bounds: local_bounds,
        absolute_bounds: bounds,
        appearance,
        name: None,
        interactive: false,
    })
}

#[cfg(feature = "headless")]
pub fn render_svg_to_rgba(
    looper: &mut LooperImpl<RendererManager>,
    svg_str: &str,
) -> Result<image::ImageBuffer<image::Rgba<u8>, Vec<u8>>, String> {
    let vector_image = har_svg::parse_svg(svg_str.as_bytes()).map_err(|e| e.to_string())?;
    let width = vector_image.width;
    let height = vector_image.height;

    if width <= 0.0 || height <= 0.0 {
        return Err("SVG has zero or negative dimensions".to_string());
    }

    let display_id = DisplayId::new(0);

    // Update display size to match SVG dimensions.
    looper
        .tick(LooperMessage::UpdateDisplaySize(
            display_id,
            160.0,
            squoosh::drawable::bounds::Size::new(width, height),
        ))
        .map_err(|e| format!("Failed to update display size: {:?}", e))?;

    // Load the resource using the looper's resource manager message
    let (tx, rx) = std::sync::mpsc::channel();
    let resource_msg =
        LooperMessage::ResourceManagerMessage(har_graphics_types::ResourceManagerMessage::Load(
            har_graphics_types::Resource::Vector(Arc::new(vector_image)),
            tx,
        ));
    looper.tick(resource_msg).map_err(|e| format!("Failed to load resource: {:?}", e))?;
    let resource_token = rx
        .recv()
        .map_err(|e| format!("Failed to receive resource token: {:?}", e))?
        .map_err(|e| format!("Resource manager error: {:?}", e))?;

    let mmap = har_platform_api::looper::MmappedBump::new(32 * 1024 * 1024);
    let token = har_platform_api::looper::RenderToken::new(mmap);

    let view_descriptors = token.with_view_descriptors(|bump| {
        let mut views = bump.alloc_vec(1).unwrap();
        let mut entries = bump.alloc_vec(1).unwrap();
        let _ = entries.push(DisplayListEntry {
            bounds: squoosh::drawable::bounds::Rect { x: 0.0, y: 0.0, width, height },
            absolute_bounds: squoosh::drawable::bounds::Rect { x: 0.0, y: 0.0, width, height },
            appearance: DisplayListAppearance::Image {
                name: resource_token,
                width: width as u32,
                height: height as u32,
                fill: true,
                opacity: 1.0,
            },
            name: None,
            interactive: false,
        });

        let display_list = DisplayList::new(entries);
        let _ = views.push(ViewDescriptor { display_id, display_list, latency_token: None });
        views
    });
    let dummy_doc =
        Arc::new(dc_bundle::design_compose_definition::DesignComposeDefinition::default());
    let looper_message =
        LooperMessage::DocumentAndDisplayList(dummy_doc, view_descriptors, ImageKeyMap::new());

    looper
        .tick(LooperMessage::Clear(vec![display_id]))
        .map_err(|e| format!("Clear failed: {:?}", e))?;
    let tick_output = looper.tick(looper_message).map_err(|e| format!("Tick failed: {:?}", e))?;
    let screenshots =
        tick_output.screenshots.ok_or_else(|| "No screenshots returned".to_string())?;
    let screenshot = screenshots.first().ok_or_else(|| "Empty screenshots vector".to_string())?;

    let test_rgba = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(
        screenshot.width,
        screenshot.height,
        screenshot.data.clone(),
    )
    .ok_or_else(|| "Failed to create test image buffer".to_string())?;

    Ok(test_rgba)
}

pub fn render_svg_reference_to_rgba(
    svg_str: &str,
) -> Result<image::ImageBuffer<image::Rgba<u8>, Vec<u8>>, String> {
    let opt = resvg::usvg::Options::default();
    let rtree =
        resvg::usvg::Tree::from_data(svg_str.as_bytes(), &opt).map_err(|e| e.to_string())?;

    let size = rtree.size();
    let width = size.width();
    let height = size.height();

    let mut pixmap = tiny_skia::Pixmap::new(width as u32, height as u32)
        .ok_or_else(|| "Failed to create pixmap".to_string())?;
    resvg::render(&rtree, tiny_skia::Transform::default(), &mut pixmap.as_mut());

    let ref_rgba = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(
        width as u32,
        height as u32,
        pixmap.data().to_vec(),
    )
    .ok_or_else(|| "Failed to create reference image buffer".to_string())?;

    Ok(ref_rgba)
}

pub fn get_threshold_for_test(file_name: &str) -> f64 {
    match file_name {
        "t2_gradient_extreme_coincident.svg" => 0.690,
        "t3_complex_stress_test.svg" => 0.908,
        "adversarial_zero_dimension_gradient" => 0.920,
        "adversarial_userspace_zero_dimension_gradient" => 0.973,
        "t1_gradient_radial_stroke.svg" => 0.984,
        "t4_icon_gear.svg"
        | "t3_combo_bezier_matrix_gradient.svg"
        | "t3_combo_group_rotate_shapes.svg" => 0.991,
        "t1_transform_skewy.svg"
        | "t4_gauge_speedometer.svg"
        | "t1_path_quadratic.svg"
        | "t3_combo_path_arc_dual_gradients.svg" => 0.994,
        "t1_gradient_linear_stroke.svg"
        | "t1_transform_nested.svg"
        | "t1_transform_matrix.svg"
        | "t2_stroke_thick_ellipse.svg" => 0.995,
        "t1_shape_polygon.svg"
        | "t3_combo_nested_transforms_shapes.svg"
        | "t1_path_cubic.svg"
        | "t1_shape_ellipse.svg" => 0.996,
        "t1_transform_skewx.svg" | "t4_telltale_warning_triangle.svg" | "t1_group_complex.svg" => {
            0.997
        }
        "t1_path_arc.svg"
        | "t1_fill_stroke_join_miter.svg"
        | "t1_fill_stroke_join_bevel.svg"
        | "t1_group_overrides.svg"
        | "t4_telltale_engine.svg"
        | "t1_shape_circle.svg"
        | "t2_gradient_stops_outside.svg"
        | "t1_shape_star.svg"
        | "simple_rect"
        | "t1_gradient_linear_h.svg"
        | "t3_combo_compound_evenodd_opacity.svg"
        | "t3_combo_polyline_miter_gradient_stroke.svg"
        | "t4_gauge_fuel.svg"
        | "t2_stroke_thick_huge.svg"
        | "t1_shape_polyline.svg" => 0.998,
        _ => 0.999,
    }
}
