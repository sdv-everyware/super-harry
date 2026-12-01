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

use crate::renderer::path::draw_vector_background;
use impeller::DisplayListBuilder;
use impeller::ImpellerClipOperation;
use impeller::ImpellerDrawStyle;
use impeller::ImpellerFillType;
use impeller::ImpellerPoint;
use impeller::ImpellerRect;
use impeller::ImpellerRoundingRadii;
use impeller::Paint;
use impeller::Path;
use impeller::PathBuilder;
use squoosh::drawable::style::Background;
use squoosh::drawable::style::BoxShadow;
use squoosh::drawable::style::StrokeAlign;
use squoosh::drawable::style::StrokeWeight;
use squoosh::drawable::style::Style;

use crate::renderer::paints::to_bg_paint;
use crate::renderer::paints::to_box_shadow_paint;
use crate::renderer::paints::to_stroke_paint;
use crate::renderer::resources::Resources;

pub fn rounding_radii_from_dc_corner_radius(corner_radius: &[f32; 4]) -> ImpellerRoundingRadii {
    ImpellerRoundingRadii {
        top_left: ImpellerPoint { x: corner_radius[0], y: corner_radius[0] },
        top_right: ImpellerPoint { x: corner_radius[1], y: corner_radius[1] },
        bottom_right: ImpellerPoint { x: corner_radius[2], y: corner_radius[2] },
        bottom_left: ImpellerPoint { x: corner_radius[3], y: corner_radius[3] },
    }
}

pub fn render_rounded_rect(
    dlb: &mut DisplayListBuilder,
    rect: &ImpellerRect,
    corner_radius: &[f32; 4],
    style: &Style,
    resources: &Resources,
) {
    if style.opacity == 0.0 {
        return;
    }

    let blend_mode = &style.blend_mode;

    let rounding_radii = rounding_radii_from_dc_corner_radius(corner_radius);

    // Draw outset shadows (if any).
    render_outset_shadows(dlb, style, style.opacity, rect, &rounding_radii);

    // Draw background fills.
    for bg in &style.background {
        if let Background::Image { key, .. } = bg {
            if let Some(vector_image) = resources.get_vector_image(key) {
                dlb.save();
                let path = make_round_rect_path(rect, &rounding_radii);
                dlb.clip_path(&path, ImpellerClipOperation::kImpellerClipOperationIntersect);
                draw_vector_background(dlb, resources, rect, &vector_image, style.opacity);
                dlb.restore();
                continue;
            }
        }
        if let Some(paint) = to_bg_paint(bg, rect, resources, blend_mode, style.opacity) {
            dlb.save();
            dlb.draw_rounded_rect(rect, &rounding_radii, &paint);
            dlb.restore();
        }
    }

    // Draw inset shadows (if any).
    render_inset_shadows(dlb, style, style.opacity, rect, &rounding_radii);

    // Draw strokes.
    for stroke in &style.stroke.strokes {
        if let Background::Image { key, .. } = stroke {
            if let Some(vector_image) = resources.get_vector_image(key) {
                let (outer_rect, outer_radii) = get_outer_border_rect(
                    rect,
                    &rounding_radii,
                    &style.stroke.stroke_weight,
                    &style.stroke.stroke_align,
                );
                let b_outer = make_round_rect_path(&outer_rect, &outer_radii);

                let (inner_rect, inner_radii) = get_inner_border_rect(
                    rect,
                    &rounding_radii,
                    &style.stroke.stroke_weight,
                    &style.stroke.stroke_align,
                );
                let b_inner = make_round_rect_path(&inner_rect, &inner_radii);

                dlb.save();
                dlb.clip_path(&b_outer, ImpellerClipOperation::kImpellerClipOperationIntersect);
                dlb.clip_path(&b_inner, ImpellerClipOperation::kImpellerClipOperationDifference);
                draw_vector_background(dlb, resources, rect, &vector_image, style.opacity);
                dlb.restore();
                continue;
            }
        }
        if let Some(mut paint) =
            to_stroke_paint(&style.stroke, stroke, rect, resources, blend_mode, style.opacity)
        {
            draw_round_rect_stroke(dlb, rect, &rounding_radii, style, &mut paint, false);
        }
    }
}

fn render_outset_shadows(
    dlb: &mut DisplayListBuilder,
    style: &Style,
    opacity: f32,
    rect: &ImpellerRect,
    radii: &ImpellerRoundingRadii,
) {
    for shadow in &style.box_shadow {
        match shadow {
            BoxShadow::Outset(s) => {
                if let Some(mut paint) = to_box_shadow_paint(shadow, opacity) {
                    // Get the outer border of the rectangle (including the stroke).
                    let stroke = &style.stroke;
                    let (border_rect, border_radii) = get_outer_border_rect(
                        rect,
                        radii,
                        &stroke.stroke_weight,
                        &stroke.stroke_align,
                    );
                    let border_path = make_round_rect_path(&border_rect, &border_radii);

                    dlb.save();

                    // Clip against the rectangle's border (don't bother drawing shadow pixels
                    // on the inside), unless there is no fill.
                    if !style.background.is_empty() {
                        dlb.clip_path(
                            &border_path,
                            ImpellerClipOperation::kImpellerClipOperationDifference,
                        );
                    }

                    // Rebuild the rectangle at the origin of the coordinate system, so we can
                    // scale it up according to the border and spread radius.
                    let center_x = rect.x + rect.width / 2.0;
                    let center_y = rect.y + rect.height / 2.0;
                    let center_rect = ImpellerRect {
                        x: rect.x - center_x,
                        y: rect.y - center_y,
                        width: rect.width,
                        height: rect.height,
                    };

                    // Translate back to the original rect position, and apply the shadow offset.
                    dlb.translate(center_x + s.offset_x, center_y + s.offset_y);

                    // Now apply a scale to account for the shadow spread radius and border.
                    let (xs, ys) = if style.background.is_empty() {
                        // Ignore the spread radius if there's no fill (according to Figma).
                        (border_rect.width / rect.width, border_rect.height / rect.height)
                    } else {
                        (
                            (border_rect.width + 2.0 * s.spread_radius) / rect.width,
                            (border_rect.height + 2.0 * s.spread_radius) / rect.height,
                        )
                    };
                    dlb.scale(xs, ys);

                    // Finally, draw the shadow.
                    if style.background.is_empty() {
                        // There's no fill in this rectangle, so just draw a stroke.
                        paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
                        draw_round_rect_stroke(dlb, &center_rect, radii, style, &mut paint, true);
                    } else {
                        // Draw the scaled border path to render the shadow.
                        dlb.draw_rounded_rect(&center_rect, radii, &paint);
                    }
                    dlb.restore();
                }
            }
            _ => {
                // Do nothing for other shadow types.
            }
        }
    }
}

// Renders inset shadow(s) on the rectangle (if any).
fn render_inset_shadows(
    dlb: &mut DisplayListBuilder,
    style: &Style,
    opacity: f32,
    rect: &ImpellerRect,
    radii: &ImpellerRoundingRadii,
) {
    // Don't draw inset shadows if there's no background.
    if style.background.is_empty() {
        return;
    }

    for shadow in &style.box_shadow {
        match shadow {
            BoxShadow::Inset(s) => {
                if let Some(paint) = to_box_shadow_paint(shadow, opacity) {
                    let (outer_border, outer_radii) = get_outer_border_rect(
                        rect,
                        radii,
                        &style.stroke.stroke_weight,
                        &style.stroke.stroke_align,
                    );
                    let (inner_border, inner_radii) = get_inner_border_rect(
                        rect,
                        radii,
                        &style.stroke.stroke_weight,
                        &style.stroke.stroke_align,
                    );

                    // Clip against the rectangle's border (inset shadows don't
                    // travel beyond the main rectangle's area). Use the outer
                    // border rectangle to account for stroke alignment
                    // (i.e.: the inset shadow starts at the outer border, but
                    // is drawn under the stroke).
                    dlb.save();
                    let outer_path = make_round_rect_path(&outer_border, &outer_radii);
                    dlb.clip_path(
                        &outer_path,
                        ImpellerClipOperation::kImpellerClipOperationIntersect,
                    );

                    let inset_rect = if s.spread_radius > 0.0 {
                        ImpellerRect {
                            x: outer_border.x + s.spread_radius + s.offset_x,
                            y: outer_border.y + s.spread_radius + s.offset_y,
                            width: outer_border.width - 2.0 * s.spread_radius,
                            height: outer_border.height - 2.0 * s.spread_radius,
                        }
                    } else {
                        // This assumes uniform borders, which may result in
                        // incorrect shadows in some unusual cases.
                        let dx = outer_border.x - inner_border.x;
                        let dy = outer_border.y - inner_border.y;
                        ImpellerRect {
                            x: outer_border.x + dx + s.offset_x,
                            y: outer_border.y + dy + s.offset_y,
                            width: outer_border.width - 2.0 * dx,
                            height: outer_border.height - 2.0 * dy,
                        }
                    };

                    // Finally, draw the shadow.
                    dlb.draw_rounded_rect_difference(
                        &outer_border,
                        &outer_radii,
                        &inset_rect,
                        &inner_radii,
                        &paint,
                    );
                    dlb.restore();
                }
            }
            _ => {
                // Do nothing for other shadow types.
            }
        }
    }
}

fn draw_round_rect_stroke(
    dlb: &mut DisplayListBuilder,
    rect: &ImpellerRect,
    radii: &ImpellerRoundingRadii,
    style: &Style,
    paint: &mut Paint,
    is_shadow: bool,
) {
    match &style.stroke.stroke_weight {
        StrokeWeight::Uniform(_) => {
            // Borders are uniform, so use Impeller's implementation
            // to draw the rounded rectangle.
            dlb.save();
            if !is_shadow {
                stroke_align_mask_roundrect(dlb, style, rect, radii);
            }
            dlb.draw_rounded_rect(rect, radii, paint);
            dlb.restore();
        }
        StrokeWeight::Individual { .. } => {
            // Determine the outer and inner border paths.
            let (outer_rect, outer_radii) = get_outer_border_rect(
                rect,
                radii,
                &style.stroke.stroke_weight,
                &style.stroke.stroke_align,
            );
            let b_outer = make_round_rect_path(&outer_rect, &outer_radii);

            let (inner_rect, inner_radii) = get_inner_border_rect(
                rect,
                radii,
                &style.stroke.stroke_weight,
                &style.stroke.stroke_align,
            );
            let b_inner = make_round_rect_path(&inner_rect, &inner_radii);

            // Fetch the border stroke style as a background and draw it
            // as a clipped filled rectangle.
            dlb.save();

            // Set the renderer to clip out the rectangle inside the inner border.
            dlb.clip_path(&b_inner, ImpellerClipOperation::kImpellerClipOperationDifference);

            // Draw the filled outer border.
            paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleFill);
            dlb.draw_path(&b_outer, paint);

            dlb.restore();
        }
    }
}

/// Trait to apply the CornerScaler trait for all four corners of a rectangle.
trait RadiiScaler<T> {
    /// Applies the correct offset to each corner based on the given border widths and
    /// scale factor.
    fn offset(&self, top: f32, right: f32, bottom: f32, left: f32, scale: f32) -> T;

    /// Limits each corner radius based on the given maxima.
    fn limit(&self, max_x: f32, max_y: f32) -> T;
}

impl RadiiScaler<ImpellerRoundingRadii> for ImpellerRoundingRadii {
    fn offset(&self, top: f32, right: f32, bottom: f32, left: f32, scale: f32) -> Self {
        ImpellerRoundingRadii {
            top_left: self.top_left.offset(left, top, scale),
            top_right: self.top_right.offset(right, top, scale),
            bottom_right: self.bottom_right.offset(right, bottom, scale),
            bottom_left: self.bottom_left.offset(left, bottom, scale),
        }
    }

    fn limit(&self, max_x: f32, max_y: f32) -> Self {
        ImpellerRoundingRadii {
            top_left: self.top_left.limit(max_x, max_y),
            top_right: self.top_right.limit(max_x, max_y),
            bottom_right: self.bottom_right.limit(max_x, max_y),
            bottom_left: self.bottom_left.limit(max_x, max_y),
        }
    }
}

/// Enables scaling and limiting the rounding radii represented by T based on specified
/// parameters, which are derived from the stroke weight and alignment of the rectangle's
/// borders.
trait CornerScaler<T> {
    /// Applies a scaled offset to the corner radii in each direction.
    ///
    /// Used to scale the corner radii when generating inner and outer borders.
    /// The [scale] parameter varies between -1.0 and 1.0 to match the
    /// construction of inner and outer borders with an inside, center, or
    /// outside alignment.
    fn offset(&self, offset_x: f32, offset_y: f32, scale: f32) -> T;

    /// Returns a new set of corner radii that don't exceed the given limits.
    ///
    /// If both radii exceed their respective limits, the greater of the two differences between
    /// current value and limit are subtracted from both directions.
    fn limit(&self, max_x: f32, max_y: f32) -> T;
}

impl CornerScaler<ImpellerPoint> for ImpellerPoint {
    fn offset(&self, offset_x: f32, offset_y: f32, scale: f32) -> Self {
        if self.x <= 0.0 || self.y <= 0.0 {
            return *self;
        }

        // Offset by the minimum of offset_x and offset_y, unless one of them
        // is zero.
        let (bounded_x, bounded_y) = if scale > 0.0 {
            let off = if offset_x <= 0.0 || offset_y <= 0.0 {
                offset_x.max(offset_y)
            } else {
                offset_x.min(offset_y)
            };
            (off, off)
        } else {
            (offset_x, offset_y)
        };

        ImpellerPoint {
            x: (self.x + bounded_x * scale).max(0.0),
            y: (self.y + bounded_y * scale).max(0.0),
        }
    }

    /// Returns a new set of corner radii that don't exceed the given limits.
    ///
    /// If both radii exceed their respective limits, the greater of the two
    /// differences between current value and limit are subtracted from both
    /// directions.
    fn limit(&self, max_x: f32, max_y: f32) -> Self {
        let diff_x = (self.x - max_x).max(0.0);
        let diff_y = (self.y - max_y).max(0.0);
        let diff = diff_x.max(diff_y);
        ImpellerPoint { x: self.x - diff, y: self.y - diff }
    }
}

/// Calculates the rounded rectangle parameters describing the outer border of this rectangle,
/// with respect to the stroke alignment and weight.
fn get_outer_border_rect(
    rect: &ImpellerRect,
    radii: &ImpellerRoundingRadii,
    stroke_weight: &StrokeWeight,
    stroke_align: &StrokeAlign,
) -> (ImpellerRect, ImpellerRoundingRadii) {
    let (top, right, bottom, left) = match stroke_weight {
        StrokeWeight::Individual { top, right, bottom, left } => (*top, *right, *bottom, *left),
        StrokeWeight::Uniform(w) => (*w, *w, *w, *w),
    };

    let offset_amount = match stroke_align {
        StrokeAlign::Unspecified => 0.0,
        StrokeAlign::Inside => 0.0,
        StrokeAlign::Center => 0.5,
        StrokeAlign::Outside => 1.0,
    };

    let outer_rect = ImpellerRect {
        x: rect.x - left * offset_amount,
        y: rect.y - top * offset_amount,
        width: rect.width + (left + right) * offset_amount,
        height: rect.height + (top + bottom) * offset_amount,
    };

    let outer_radii = radii
        .offset(top, right, bottom, left, offset_amount)
        .limit(outer_rect.width / 2.0, outer_rect.height / 2.0);

    (outer_rect, outer_radii)
}

/// Calculates the rectangle and rounding radii describing the innermost limit of the border.
///
/// This is used for drawing rounded rectangle borders in the case where the border width varies
/// with each side of the shape.
fn get_inner_border_rect(
    rect: &ImpellerRect,
    radii: &ImpellerRoundingRadii,
    stroke_weight: &StrokeWeight,
    stroke_align: &StrokeAlign,
) -> (ImpellerRect, ImpellerRoundingRadii) {
    let (top, right, bottom, left) = match stroke_weight {
        StrokeWeight::Individual { top, right, bottom, left } => (*top, *right, *bottom, *left),
        StrokeWeight::Uniform(w) => (*w, *w, *w, *w),
    };

    let offset_amount = match stroke_align {
        StrokeAlign::Unspecified => 0.0,
        StrokeAlign::Inside => -1.0,
        StrokeAlign::Center => -0.5,
        StrokeAlign::Outside => 0.0,
    };

    // Compute linear offsets for the borders based on stroke alignment.
    let inner_rect = ImpellerRect {
        x: rect.x - left * offset_amount,
        y: rect.y - top * offset_amount,
        width: rect.width + (left + right) * offset_amount,
        height: rect.height + (top + bottom) * offset_amount,
    };

    // Don't bother trying to limit the inner corners, because the radius values can only ever go
    // down for the inner border.
    let inner_radii = radii.offset(top, right, bottom, left, offset_amount);

    (inner_rect, inner_radii)
}

/// Creates a rounded rectangle path using the given Rect, border offsets, and corner radii.
///
/// The radius for each corner is specified twice, once for the radius from the left, and once for
/// the radius from the right.  This is to allow for adjustments based on border thickness on each
/// side.
fn make_round_rect_path(rect: &ImpellerRect, corner_radii: &ImpellerRoundingRadii) -> Path {
    // Abbreviate variables for convenience.
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;
    let (ul, ur, lr, ll) = (
        corner_radii.top_left,
        corner_radii.top_right,
        corner_radii.bottom_right,
        corner_radii.bottom_left,
    );

    // Line segments representing the straight sides of the outer border.
    let borders = Vec::from([
        (ImpellerPoint { x: x0 + ul.x, y: y0 }, ImpellerPoint { x: x1 - ur.x, y: y0 }),
        (ImpellerPoint { x: x1, y: y0 + ur.y }, ImpellerPoint { x: x1, y: y1 - lr.y }),
        (ImpellerPoint { x: x1 - lr.x, y: y1 }, ImpellerPoint { x: x0 + ll.x, y: y1 }),
        (ImpellerPoint { x: x0, y: y1 - ll.y }, ImpellerPoint { x: x0, y: y0 + ul.y }),
    ]);

    // Approximate value for generating quarter circle arcs with cubic curves.
    const K: f32 = 0.551_915_05;

    // Control points for cubic arcs between the straight sides.
    let cp = Vec::from([
        (ImpellerPoint { x: x1 - K * ur.x, y: y0 }, ImpellerPoint { x: x1, y: y0 + K * ur.y }),
        (ImpellerPoint { x: x1, y: y1 - K * lr.y }, ImpellerPoint { x: x1 - K * lr.x, y: y1 }),
        (ImpellerPoint { x: x0 + K * ll.x, y: y1 }, ImpellerPoint { x: x0, y: y1 - K * ll.y }),
        (ImpellerPoint { x: x0, y: y0 + K * ul.y }, ImpellerPoint { x: x0 + K * ul.x, y: y0 }),
    ]);

    // Construct the path for the border using the border sides and control points.
    let mut pb = PathBuilder::new();
    pb.move_to(&borders[0].0);
    pb.line_to(&borders[0].1);
    pb.cubic_curve_to(&cp[0].0, &cp[0].1, &borders[1].0);
    pb.line_to(&borders[1].1);
    pb.cubic_curve_to(&cp[1].0, &cp[1].1, &borders[2].0);
    pb.line_to(&borders[2].1);
    pb.cubic_curve_to(&cp[2].0, &cp[2].1, &borders[3].0);
    pb.line_to(&borders[3].1);
    pb.cubic_curve_to(&cp[3].0, &cp[3].1, &borders[0].0);
    pb.close();
    pb.take_path(ImpellerFillType::kImpellerFillTypeNonZero)
}

/// Configure the impeller renderer to draw a round rect like path as a stroke with proper stroke
/// alignment.
///
/// NOTE: This requires paths to be drawn oversized to they will be properly clipped. See
/// the relevant section of `paints::to_stroke_paint`
fn stroke_align_mask_roundrect(
    dlb: &mut DisplayListBuilder,
    style: &Style,
    fill_rect: &ImpellerRect,
    rounding_radii: &ImpellerRoundingRadii,
) {
    match style.stroke.stroke_align {
        StrokeAlign::Unspecified => { /* NOOP */ }
        StrokeAlign::Inside => {
            dlb.clip_rounded_rect(
                fill_rect,
                rounding_radii,
                ImpellerClipOperation::kImpellerClipOperationIntersect,
            );
        }
        StrokeAlign::Center => { /* NOOP */ }
        StrokeAlign::Outside => {
            dlb.clip_rounded_rect(
                fill_rect,
                rounding_radii,
                ImpellerClipOperation::kImpellerClipOperationDifference,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use impeller::ImpellerRect;
    use impeller::ImpellerRoundingRadii;
    use squoosh::drawable::style::{StrokeAlign, StrokeWeight};

    #[test]
    fn test_rounding_radii_from_dc() {
        let input = [10.0, 20.0, 30.0, 40.0];
        let radii = rounding_radii_from_dc_corner_radius(&input);
        assert_eq!(radii.top_left.x, 10.0);
        assert_eq!(radii.top_left.y, 10.0);
        assert_eq!(radii.top_right.x, 20.0);
        assert_eq!(radii.bottom_right.x, 30.0);
        assert_eq!(radii.bottom_left.x, 40.0);
    }

    #[test]
    fn test_point_offset_positive_scale() {
        let point = ImpellerPoint { x: 10.0, y: 10.0 };
        // Scale 1.0 (outside), offset 5.0
        let offset = point.offset(5.0, 5.0, 1.0);
        assert_eq!(offset.x, 15.0);
        assert_eq!(offset.y, 15.0);
    }

    #[test]
    fn test_point_offset_negative_scale() {
        let point = ImpellerPoint { x: 10.0, y: 10.0 };
        // Scale -1.0 (inside), offset 5.0
        let offset = point.offset(5.0, 5.0, -1.0);
        assert_eq!(offset.x, 5.0);
        assert_eq!(offset.y, 5.0);
    }

    #[test]
    fn test_get_outer_border_rect_uniform_outside() {
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let radii = ImpellerRoundingRadii {
            top_left: ImpellerPoint { x: 10.0, y: 10.0 },
            top_right: ImpellerPoint { x: 10.0, y: 10.0 },
            bottom_right: ImpellerPoint { x: 10.0, y: 10.0 },
            bottom_left: ImpellerPoint { x: 10.0, y: 10.0 },
        };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Outside;

        // Outside alignment with 10.0 weight -> offset by 10.0
        // Radii should increase by 10.0 -> 20.0
        let (outer_rect, outer_radii) = get_outer_border_rect(&rect, &radii, &weight, &align);

        assert_eq!(outer_rect.x, -10.0);
        assert_eq!(outer_rect.y, -10.0);
        assert_eq!(outer_rect.width, 120.0);
        assert_eq!(outer_rect.height, 120.0);

        assert_eq!(outer_radii.top_left.x, 20.0);
        assert_eq!(outer_radii.top_left.y, 20.0);
    }
}
