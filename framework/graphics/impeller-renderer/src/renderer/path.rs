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

use std::collections::HashSet;

use har_graphics_types::{PathCommand, PathElement, VectorElement, VectorImage, WindingRule};
use impeller::DisplayListBuilder;
use impeller::ImpellerClipOperation;
use impeller::ImpellerColor;
use impeller::ImpellerDrawStyle;
use impeller::ImpellerFillType;
use impeller::ImpellerPoint;
use impeller::ImpellerRect;
use impeller::Paint;
use squoosh::drawable::style::Background;
use squoosh::drawable::style::BlendMode;
use squoosh::drawable::style::BoxShadow;
use squoosh::drawable::style::Stroke;
use squoosh::drawable::style::StrokeAlign;
use squoosh::drawable::style::StrokeWeight;
use squoosh::drawable::style::Style;

use crate::renderer::debug::DebugActions;
use crate::renderer::paints::to_bg_paint;
use crate::renderer::paints::to_box_shadow_paint;
use crate::renderer::resources::Resources;
use crate::renderer::utils::transform_2d_to_impeller;

/// Maximum recursion depth allowed during vector background rendering.
/// This prevents stack overflow when rendering circular SVG references (e.g., `<use>` cycles).
const MAX_RECURSION_DEPTH: usize = 16;

/// Create a paint that will be used to draw a stroke for a path.
pub fn to_path_stroke_paint(
    stroke: &Stroke,
    bg: &Background,
    rect: &impeller::ImpellerRect,
    resources: &Resources,
    blend_mode: &BlendMode,
    opacity: f32,
) -> Option<Paint> {
    let paint = to_bg_paint(bg, rect, resources, blend_mode, opacity);

    // Use the stroke width as specified, since paths don't always have a defined "inside".
    if let Some(mut paint) = paint {
        let stroke_width = match &stroke.stroke_weight {
            StrokeWeight::Uniform(width) => *width,
            StrokeWeight::Individual { top, .. } => {
                log::warn!("Individual stroke weight variant not compatible with paths");
                *top
            }
        };
        paint.set_stroke_width(stroke_width);
        paint.set_draw_style(impeller::ImpellerDrawStyle::kImpellerDrawStyleStroke);
        return Some(paint);
    }
    None
}

pub fn render_path(
    dlb: &mut DisplayListBuilder,
    resources: &Resources,
    rect: &ImpellerRect,
    path: &Vec<PathElement>,
    stroke: &Vec<PathElement>,
    style: &Style,
    debug_actions: &DebugActions,
) {
    render_path_inner(dlb, resources, rect, path, stroke, style, debug_actions, 0);
}

#[allow(clippy::too_many_arguments)]
fn render_path_inner(
    dlb: &mut DisplayListBuilder,
    resources: &Resources,
    rect: &ImpellerRect,
    path: &Vec<PathElement>,
    stroke: &Vec<PathElement>,
    style: &Style,
    debug_actions: &DebugActions,
    depth: usize,
) {
    if depth > MAX_RECURSION_DEPTH {
        log::warn!("Maximum recursion depth exceeded in render_path");
        return;
    }
    let fill_path = build_impeller_path(path);
    let stroke_path = build_impeller_path(stroke);

    let is_closed = is_path_closed(stroke);

    render_path_shadows(dlb, rect, &fill_path, &stroke_path, style);
    render_path_fills_inner(dlb, resources, rect, &fill_path, style, depth);
    render_path_strokes_inner(
        dlb,
        resources,
        rect,
        &fill_path,
        &stroke_path,
        style,
        is_closed,
        debug_actions,
        depth,
    );
}

/// Builds an impeller path using a series of DesignCompose path commands.
pub fn build_impeller_path(paths: &Vec<PathElement>) -> Option<impeller::Path> {
    if paths.is_empty() {
        None
    } else {
        let mut pb = impeller::PathBuilder::new();
        for path in paths {
            for command in &path.commands {
                match command {
                    PathCommand::MoveTo { x, y } => {
                        pb.move_to(&ImpellerPoint { x: *x, y: *y });
                    }
                    PathCommand::LineTo { x, y } => {
                        pb.line_to(&ImpellerPoint { x: *x, y: *y });
                    }
                    PathCommand::Close => {
                        pb.close();
                    }
                    PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                        pb.cubic_curve_to(
                            &ImpellerPoint { x: *p1_x, y: *p1_y },
                            &ImpellerPoint { x: *p2_x, y: *p2_y },
                            &ImpellerPoint { x: *x, y: *y },
                        );
                    }
                    PathCommand::QuadTo { px, py, x, y } => {
                        pb.quadratic_curve_to(
                            &ImpellerPoint { x: *px, y: *py },
                            &ImpellerPoint { x: *x, y: *y },
                        );
                    }
                }
            }
        }
        // Assume the winding rule is the same for all path elements.
        let winding = paths.first().unwrap().winding_rule;
        match winding {
            WindingRule::EvenOdd => Some(pb.take_path(ImpellerFillType::kImpellerFillTypeOdd)),
            WindingRule::NonZero => Some(pb.take_path(ImpellerFillType::kImpellerFillTypeNonZero)),
            _ => Some(pb.take_path(ImpellerFillType::kImpellerFillTypeNonZero)),
        }
    }
}

// Fixed point value with 3 decimal places.
#[derive(Copy, Clone, Debug, Hash, Eq, PartialEq, Ord, PartialOrd)]
struct FixedPoint {
    whole: u64,
    frac: u16,
}

impl From<f32> for FixedPoint {
    fn from(value: f32) -> Self {
        FixedPoint { whole: value.trunc() as u64, frac: (value.fract() * 1000.0).trunc() as u16 }
    }
}

// A 2D point using FixedPoint values.
#[derive(Copy, Clone, Debug, Hash, Eq, PartialEq, Ord, PartialOrd)]
struct NearPoint {
    x: FixedPoint,
    y: FixedPoint,
}

impl NearPoint {
    fn new(x: f32, y: f32) -> Self {
        NearPoint { x: FixedPoint::from(x), y: FixedPoint::from(y) }
    }
}

/// Returns whether the given path has any closed areas, such that a fill could
/// be properly drawn.
///
/// This implementation only checks the endpoints of each path segment, so it
/// won't catch cases where the path intersects itself to create a closed area.
pub fn is_path_closed(paths: &Vec<PathElement>) -> bool {
    // Set of NearPoints used to remember the endpoints of the path.  We
    // assume 3 decimal places is near enough to call two points equal in this
    // circumstance.
    let mut visited_points = HashSet::new();

    // Iterate over the path commands and terminate immediately if we detect
    // any closed areas of the path.
    for path in paths {
        for command in &path.commands {
            match command {
                PathCommand::MoveTo { x, y } => {
                    // Always record MoveTo points so we can detect if we return to them.
                    // We don't check for closure here because a MoveTo is a jump, not a draw.
                    visited_points.insert(NearPoint::new(*x, *y));
                }
                PathCommand::Close => {
                    // Any close command automatically means that the path is
                    // closed.
                    return true;
                }
                PathCommand::LineTo { x, y }
                | PathCommand::CubicTo { x, y, .. }
                | PathCommand::QuadTo { x, y, .. } => {
                    // Check to see if there was a point on the path very close
                    // to this point previously.
                    let point = NearPoint::new(*x, *y);
                    if visited_points.contains(&point) {
                        return true;
                    }
                    visited_points.insert(point);
                }
            }
        }
    }

    // No closed areas were found.
    false
}

fn render_path_fills_inner(
    dlb: &mut DisplayListBuilder,
    resources: &Resources,
    rect: &ImpellerRect,
    fill_path: &Option<impeller::Path>,
    style: &Style,
    depth: usize,
) {
    // If there are no paths to draw bail early.
    if fill_path.is_none() {
        return;
    }

    if style.opacity == 0.0 {
        return;
    }
    if let Some(fill_path) = fill_path {
        // Fill backgrounds.
        for bg in &style.background {
            if let Background::Image { key, .. } = bg {
                if let Some(vector_image) = resources.get_vector_image(key) {
                    dlb.save();
                    dlb.clip_path(
                        fill_path,
                        ImpellerClipOperation::kImpellerClipOperationIntersect,
                    );
                    draw_vector_background_inner(
                        dlb,
                        resources,
                        rect,
                        &vector_image,
                        style.opacity,
                        depth + 1,
                    );
                    dlb.restore();
                    continue;
                }
            }

            let mut paint: Option<Paint> =
                to_bg_paint(bg, rect, resources, &style.blend_mode, style.opacity);

            if let Some(paint) = &mut paint {
                paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleFill);
                dlb.save();

                dlb.draw_path(fill_path, paint);
                dlb.restore();
            }
        }
    }
}

/// Render strokes for the given paths.
#[allow(clippy::too_many_arguments)]
fn render_path_strokes_inner(
    dlb: &mut DisplayListBuilder,
    resources: &Resources,
    rect: &ImpellerRect,
    fill_path: &Option<impeller::Path>,
    stroke_path: &Option<impeller::Path>,
    style: &Style,
    is_closed: bool,
    debug_actions: &DebugActions,
    depth: usize,
) {
    // If there are no strokes, bail early.
    if stroke_path.is_none() {
        return;
    }

    if style.opacity == 0.0 {
        return;
    }
    let blend_mode = &style.blend_mode;

    // Stroke paths.
    if let Some(stroke_path) = stroke_path {
        for stroke in &style.stroke.strokes {
            if let Background::Image { key, .. } = stroke {
                if let Some(vector_image) = resources.get_vector_image(key) {
                    dlb.save();
                    if let Some(fill_path) = &fill_path {
                        stroke_align_mask_path(dlb, style, fill_path);
                    }
                    dlb.clip_path(
                        stroke_path,
                        ImpellerClipOperation::kImpellerClipOperationIntersect,
                    );
                    draw_vector_background_inner(
                        dlb,
                        resources,
                        rect,
                        &vector_image,
                        style.opacity,
                        depth + 1,
                    );
                    dlb.restore();
                    continue;
                }
            }
            let mut paint: Option<Paint> = to_path_stroke_paint(
                &style.stroke,
                stroke,
                rect,
                resources,
                blend_mode,
                style.opacity,
            );

            if let Some(paint) = &mut paint {
                // We assume all stroke paths are closed paths that should be filled. Note that
                // there are currently some cases in the rendering parity suite where this
                // assumption is not correct, but there is currently no way to know this in the
                // data provided to the renderer.
                paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleFill);

                if let Some(fill_path) = &fill_path {
                    // If there is a fill path, then we should treat the stroke paths as the
                    // borders of the stroke, and draw them with a fill.  The filled stroke path
                    // should also be clipped against the fill path based on the stroke alignment.
                    dlb.save();
                    stroke_align_mask_path(dlb, style, fill_path);
                    dlb.draw_path(stroke_path, paint);
                    dlb.restore();

                    debug_actions.draw_stroke_outlines(dlb, stroke_path);
                } else {
                    // This stroke has no corresponding fill, so we just need to draw the stroke.
                    //
                    // Design Compose precomputes a stroke path that reflects the stroke parameters
                    // including stroke width and alignment (Inside, Center, or Outside).  These
                    // stroke paths need to be drawn as a Fill.  However, occasionally, a path
                    // will simply represent a line or curve, with no interior area. These paths
                    // need to be drawn as a Stroke, rather than a Fill.
                    //
                    // We currently disambiguate these cases by checking to see if the stroke
                    // path is closed. In the cases where the stroke path isn't closed, we
                    // switch the draw style to Stroke.
                    if !is_closed {
                        paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
                    }

                    dlb.draw_path(stroke_path, paint);

                    debug_actions.draw_stroke_outlines(dlb, stroke_path);
                }
            }
        }
    }
}

/// Renders drop shadows for the given paths
fn render_path_shadows(
    dlb: &mut DisplayListBuilder,
    bounds: &ImpellerRect,
    fill_path: &Option<impeller::Path>,
    stroke_path: &Option<impeller::Path>,
    style: &Style,
) {
    if style.box_shadow.is_empty() {
        return;
    }

    if style.opacity == 0.0 {
        return;
    }

    for shadow in &style.box_shadow {
        match shadow {
            BoxShadow::Outset(s) => {
                if let Some(paint) = to_box_shadow_paint(shadow, style.opacity) {
                    // Push a scale and translate transform onto the stack to account for
                    // the shadow spread and offset.
                    let scale = (
                        (bounds.width + s.spread_radius) / bounds.width,
                        (bounds.height + s.spread_radius) / bounds.height,
                    );

                    dlb.save();
                    dlb.scale(scale.0, scale.1);
                    dlb.translate(s.offset_x, s.offset_y);

                    // Draw the fill path, or if there's no fill, the stroke path for each shadow.
                    // TODO: b/377319810 - We should draw the combined stroke and fill paths and
                    // apply the blur and spread to the combination when there are both stroke and
                    // fill paths present.
                    if let Some(fill_path) = fill_path {
                        dlb.draw_path(fill_path, &paint);
                    } else if let Some(stroke_path) = stroke_path {
                        dlb.draw_path(stroke_path, &paint);
                    }

                    // Pop the shadow transform.
                    dlb.restore();
                }
            }
            BoxShadow::Inset(_) => {
                // Not implemented for paths.
            }
        }
    }
}

/// Configure Impeller to draw a fill like path as a stroke with proper stroke alignment.
fn stroke_align_mask_path(dlb: &mut DisplayListBuilder, style: &Style, fill_path: &impeller::Path) {
    match style.stroke.stroke_align {
        StrokeAlign::Inside => {
            dlb.clip_path(fill_path, ImpellerClipOperation::kImpellerClipOperationIntersect);
        }
        StrokeAlign::Outside => {
            dlb.clip_path(fill_path, ImpellerClipOperation::kImpellerClipOperationDifference);
        }
        _ => {}
    }
}

/// Draws a vector image as a background.
///
/// This function sets up the clipping and transforms required to draw the SVG content
/// represented by `VectorImage` within the bounds of the given `ImpellerRect`.
///
/// # Arguments
///
/// * `dlb` - The `DisplayListBuilder` used to record the drawing commands.
/// * `resources` - The `Resources` manager to resolve external assets.
/// * `rect` - The destination rectangle where the vector background should be drawn.
/// * `vector_image` - The `VectorImage` containing the SVG data.
/// * `opacity` - The opacity to apply to the vector background.
pub fn draw_vector_background(
    dlb: &mut DisplayListBuilder,
    resources: &Resources,
    rect: &ImpellerRect,
    vector_image: &VectorImage,
    opacity: f32,
) {
    draw_vector_background_inner(dlb, resources, rect, vector_image, opacity, 0);
}

/// Calculates the bounding box of a set of path and stroke elements.
pub fn compute_element_bounds(
    path: &[PathElement],
    stroke: &[PathElement],
    fallback: &ImpellerRect,
) -> ImpellerRect {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;

    let mut update_bounds = |x: f32, y: f32| {
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
    };

    for path_element in path.iter().chain(stroke.iter()) {
        for command in &path_element.commands {
            match command {
                PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } => {
                    update_bounds(*x, *y);
                }
                PathCommand::QuadTo { px, py, x, y } => {
                    update_bounds(*px, *py);
                    update_bounds(*x, *y);
                }
                PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                    update_bounds(*p1_x, *p1_y);
                    update_bounds(*p2_x, *p2_y);
                    update_bounds(*x, *y);
                }
                PathCommand::Close => {}
            }
        }
    }

    if min_x <= max_x && min_y <= max_y {
        ImpellerRect { x: min_x, y: min_y, width: max_x - min_x, height: max_y - min_y }
    } else {
        *fallback
    }
}

fn draw_vector_background_inner(
    dlb: &mut DisplayListBuilder,
    resources: &Resources,
    rect: &ImpellerRect,
    vector_image: &VectorImage,
    opacity: f32,
    depth: usize,
) {
    if depth > MAX_RECURSION_DEPTH {
        log::warn!("Maximum recursion depth exceeded in draw_vector_background");
        return;
    }
    if vector_image.width > 0.0 && vector_image.height > 0.0 {
        let scale_x = rect.width / vector_image.width;
        let scale_y = rect.height / vector_image.height;

        dlb.save();
        dlb.translate(rect.x, rect.y);
        dlb.scale(scale_x, scale_y);

        let canvas_rect =
            ImpellerRect { x: 0.0, y: 0.0, width: vector_image.width, height: vector_image.height };

        let mut layer_depth = 0usize;
        for element in &vector_image.elements {
            match element {
                VectorElement::Path(elem) => {
                    let element_style = Style {
                        opacity: elem.opacity * opacity,
                        background: elem.fill.as_ref().map(|f| vec![f.clone()]).unwrap_or_default(),
                        stroke: Stroke {
                            strokes: elem
                                .stroke_brush
                                .as_ref()
                                .map(|s| vec![s.clone()])
                                .unwrap_or_default(),
                            stroke_weight: StrokeWeight::Uniform(elem.stroke_width),
                            stroke_align: StrokeAlign::Center,
                        },
                        blend_mode: BlendMode::Normal,
                        ..Default::default()
                    };

                    let path_for_bounds =
                        if elem.path.is_empty() { &elem.stroke[..] } else { &elem.path[..] };
                    let elem_rect = compute_element_bounds(path_for_bounds, &[], &canvas_rect);

                    dlb.save();
                    dlb.transform(&transform_2d_to_impeller(&elem.transform));
                    render_path_inner(
                        dlb,
                        resources,
                        &elem_rect,
                        &elem.path,
                        &elem.stroke,
                        &element_style,
                        &DebugActions::default(),
                        depth,
                    );
                    dlb.restore();
                }
                VectorElement::PushGroup { opacity: group_opacity, bounds } => {
                    if layer_depth >= MAX_RECURSION_DEPTH {
                        log::warn!(
                            "Maximum group layer nesting depth exceeded in draw_vector_background"
                        );
                        continue;
                    }
                    layer_depth += 1;
                    let mut paint = Paint::new();
                    paint.set_color(&ImpellerColor::from_rgba(1.0, 1.0, 1.0, *group_opacity));
                    let group_rect = bounds
                        .as_ref()
                        .map(|b| {
                            let x0 = b.x.max(0.0).min(vector_image.width);
                            let y0 = b.y.max(0.0).min(vector_image.height);
                            let x1 = (b.x + b.width).max(0.0).min(vector_image.width);
                            let y1 = (b.y + b.height).max(0.0).min(vector_image.height);
                            if x0 < x1 && y0 < y1 {
                                ImpellerRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }
                            } else {
                                canvas_rect
                            }
                        })
                        .unwrap_or(canvas_rect);
                    dlb.save_layer(&group_rect, Some(&paint), None);
                }
                VectorElement::PopGroup => {
                    if layer_depth > 0 {
                        layer_depth -= 1;
                        dlb.restore();
                    }
                }
            }
        }
        dlb.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_graphics_types::{PathCommand, PathElement, WindingRule};

    #[test]
    fn test_is_path_closed_false_open() {
        let commands = vec![
            PathCommand::MoveTo { x: 0.0, y: 0.0 },
            PathCommand::LineTo { x: 10.0, y: 0.0 },
            PathCommand::LineTo { x: 10.0, y: 10.0 },
        ];
        let paths = vec![PathElement { commands, winding_rule: WindingRule::NonZero }];
        assert!(!is_path_closed(&paths));
    }

    #[test]
    fn test_is_path_closed_true_explicit() {
        let commands = vec![
            PathCommand::MoveTo { x: 0.0, y: 0.0 },
            PathCommand::LineTo { x: 10.0, y: 0.0 },
            PathCommand::Close,
        ];
        let paths = vec![PathElement { commands, winding_rule: WindingRule::NonZero }];
        assert!(is_path_closed(&paths));
    }

    #[test]
    fn test_is_path_closed_true_implicit() {
        let commands = vec![
            PathCommand::MoveTo { x: 0.0, y: 0.0 },
            PathCommand::LineTo { x: 10.0, y: 0.0 },
            PathCommand::LineTo { x: 10.0, y: 10.0 },
            PathCommand::LineTo { x: 0.0, y: 0.0 }, // Back to start
        ];
        let paths = vec![PathElement { commands, winding_rule: WindingRule::NonZero }];
        assert!(is_path_closed(&paths));
    }

    #[test]
    fn test_build_impeller_path_empty() {
        let paths = vec![];
        assert!(build_impeller_path(&paths).is_none());
    }

    #[test]
    fn test_fixed_point_conversion() {
        let val: f32 = 1.2345;
        let fp = FixedPoint::from(val);
        assert_eq!(fp.whole, 1);
        assert_eq!(fp.frac, 234); // 0.2345 * 1000 = 234.5 -> 234
    }

    #[test]
    fn test_compute_element_bounds() {
        let commands = vec![
            PathCommand::MoveTo { x: 10.0, y: 20.0 },
            PathCommand::LineTo { x: 50.0, y: 100.0 },
            PathCommand::CubicTo {
                p1_x: 60.0,
                p1_y: 110.0,
                p2_x: 70.0,
                p2_y: 120.0,
                x: 80.0,
                y: 40.0,
            },
        ];
        let path = vec![PathElement { commands, winding_rule: WindingRule::NonZero }];
        let fallback = ImpellerRect { x: 0.0, y: 0.0, width: 200.0, height: 200.0 };
        let bounds = compute_element_bounds(&path, &[], &fallback);
        assert_eq!(bounds.x, 10.0);
        assert_eq!(bounds.y, 20.0);
        assert_eq!(bounds.width, 70.0); // max_x (80.0) - min_x (10.0)
        assert_eq!(bounds.height, 100.0); // max_y (120.0) - min_y (20.0)
    }
}
