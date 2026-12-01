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

use crate::renderer::paints::to_bg_paint;
use crate::renderer::paints::to_box_shadow_paint;
use crate::renderer::paints::to_stroke_paint;
use crate::renderer::path::draw_vector_background;
use crate::renderer::resources::Resources;
use impeller::DisplayListBuilder;
use impeller::ImpellerClipOperation;
use impeller::ImpellerDrawStyle;
use impeller::ImpellerPoint;
use impeller::ImpellerRect;
use impeller::ImpellerRoundingRadii;
use impeller::Paint;
use squoosh::drawable::style::Background;
use squoosh::drawable::style::BoxShadow;
use squoosh::drawable::style::StrokeAlign;
use squoosh::drawable::style::StrokeWeight;
use squoosh::drawable::style::Style;

/// Renders a basic rectangle, which may contain a background and/or a border.
pub fn render_rect(
    dlb: &mut DisplayListBuilder,
    rect: &ImpellerRect,
    style: &Style,
    resources: &Resources,
) {
    // If the element has been EXPLICITLY set in figma to have opacity "0", then we don't have
    // to draw it.
    if style.opacity == 0.0 {
        return;
    }
    let blend_mode = &style.blend_mode;

    // Render outset shadows (if any).
    render_outset_shadows(dlb, style, style.opacity, rect);

    // Render background fill(s). The bounds of the rect describe the fill area exactly.
    for bg in &style.background {
        if let Background::Image { key, .. } = bg {
            if let Some(vector_image) = resources.get_vector_image(key) {
                dlb.save();
                dlb.clip_rect(rect, ImpellerClipOperation::kImpellerClipOperationIntersect);
                draw_vector_background(dlb, resources, rect, &vector_image, style.opacity);
                dlb.restore();
                continue;
            }
        }
        if let Some(paint) = to_bg_paint(bg, rect, resources, blend_mode, style.opacity) {
            dlb.save();
            dlb.draw_rect(rect, &paint);
            dlb.restore();
        }
    }

    // Render inset shadown (if any).
    render_inset_shadows(dlb, style, style.opacity, rect);

    // Draw the rectangle's strokes (if any).
    for stroke in &style.stroke.strokes {
        if let Background::Image { key, .. } = stroke {
            if let Some(vector_image) = resources.get_vector_image(key) {
                let b_outer =
                    get_outer_border(rect, &style.stroke.stroke_weight, &style.stroke.stroke_align);
                let b_inner =
                    get_inner_border(rect, &style.stroke.stroke_weight, &style.stroke.stroke_align);
                dlb.save();
                dlb.clip_rect(&b_outer, ImpellerClipOperation::kImpellerClipOperationIntersect);
                dlb.clip_rect(&b_inner, ImpellerClipOperation::kImpellerClipOperationDifference);
                draw_vector_background(dlb, resources, rect, &vector_image, style.opacity);
                dlb.restore();
                continue;
            }
        }
        if let Some(mut paint) =
            to_stroke_paint(&style.stroke, stroke, rect, resources, blend_mode, style.opacity)
        {
            draw_stroke(dlb, rect, style, &mut paint, false);
        }
    }
}

fn render_outset_shadows(
    dlb: &mut DisplayListBuilder,
    style: &Style,
    opacity: f32,
    rect: &ImpellerRect,
) {
    for shadow in &style.box_shadow {
        match shadow {
            BoxShadow::Outset(s) => {
                if let Some(mut paint) = to_box_shadow_paint(shadow, opacity) {
                    // Get the outer border of the rectangle (including the stroke).
                    let stroke = &style.stroke;
                    let border_rect =
                        get_outer_border(rect, &stroke.stroke_weight, &stroke.stroke_align);

                    dlb.save();

                    // Clip against the rectangle's border (don't bother drawing shadow pixels
                    // on the inside), unless there is no fill.
                    if !style.background.is_empty() {
                        dlb.clip_rect(
                            &border_rect,
                            ImpellerClipOperation::kImpellerClipOperationDifference,
                        );
                    }

                    // Rebuild the rectangle at the origin of the coordinate system, so we can scale
                    // it up
                    // according to the border and spread radius.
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
                        draw_stroke(dlb, &center_rect, style, &mut paint, true);
                    } else {
                        // Draw the scaled rectangle to render the shadow.
                        dlb.draw_rect(&center_rect, &paint);
                    }
                    dlb.restore();
                }
            }
            _ => {
                // Do nothing for other types of shadow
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
) {
    if style.background.is_empty() {
        // Don't draw inset shadows if there's no background.
        return;
    }
    for shadow in &style.box_shadow {
        match shadow {
            BoxShadow::Inset(s) => {
                if let Some(paint) = to_box_shadow_paint(shadow, opacity) {
                    // Clip against the rectangle's border (inset shadows don't
                    // travel beyond the main rectangle's area). Use the outer
                    // border rectangle to account for stroke alignment
                    // (i.e.: the inset shadow starts at the outer border,
                    // but is drawn under the stroke).
                    dlb.save();
                    let stroke = &style.stroke;
                    let border_rect =
                        get_outer_border(rect, &stroke.stroke_weight, &stroke.stroke_align);
                    dlb.clip_rect(
                        &border_rect,
                        ImpellerClipOperation::kImpellerClipOperationIntersect,
                    );

                    let inset_rect = if s.spread_radius > 0.0 {
                        ImpellerRect {
                            x: border_rect.x + s.spread_radius + s.offset_x,
                            y: border_rect.y + s.spread_radius + s.offset_y,
                            width: border_rect.width - 2.0 * s.spread_radius,
                            height: border_rect.height - 2.0 * s.spread_radius,
                        }
                    } else {
                        let inner_border =
                            get_inner_border(rect, &stroke.stroke_weight, &stroke.stroke_align);
                        let dx = border_rect.x - inner_border.x;
                        let dy = border_rect.y - inner_border.y;
                        ImpellerRect {
                            x: border_rect.x + dx + s.offset_x,
                            y: border_rect.y + dy + s.offset_y,
                            width: border_rect.width - 2.0 * dx,
                            height: border_rect.height - 2.0 * dy,
                        }
                    };

                    // This isn't a rounded rect, but Impeller doesn't have a "draw_rect_difference"
                    // method.
                    let radii = ImpellerRoundingRadii {
                        top_left: ImpellerPoint { x: 0.0, y: 0.0 },
                        top_right: ImpellerPoint { x: 0.0, y: 0.0 },
                        bottom_right: ImpellerPoint { x: 0.0, y: 0.0 },
                        bottom_left: ImpellerPoint { x: 0.0, y: 0.0 },
                    };

                    // Finally, draw the shadow.
                    dlb.draw_rounded_rect_difference(
                        &border_rect,
                        &radii,
                        &inset_rect,
                        &radii,
                        &paint,
                    );
                    dlb.restore();
                }
            }
            _ => {
                // Do nothing for other types of shadow
            }
        }
    }
}

// Render borders (strokes) according to stroke alignment:
// * Inside  - the rect bounds describe the OUTER LIMIT of the border
// * Outside - the rect bounds describe the INNER LIMIT of the border
// * Center  - the rect bounds describe the MIDDLE of the border (with the border extending on
//             either side by half the stroke weight)
fn draw_stroke(
    dlb: &mut DisplayListBuilder,
    rect: &ImpellerRect,
    style: &Style,
    paint: &mut Paint,
    is_shadow: bool,
) {
    match style.stroke.stroke_weight {
        StrokeWeight::Uniform(_) => {
            // Draw the border as an ordinary stroked rectangle.
            dlb.save();
            if !is_shadow {
                stroke_align_mask_rect(dlb, style, rect);
            }
            dlb.draw_rect(rect, paint);
            dlb.restore();
        }
        StrokeWeight::Individual { .. } => {
            // Determine the outer and inner border rectangles.
            let b_outer =
                get_outer_border(rect, &style.stroke.stroke_weight, &style.stroke.stroke_align);
            let b_inner =
                get_inner_border(rect, &style.stroke.stroke_weight, &style.stroke.stroke_align);

            // Fetch the border stroke style as a background and draw it as a clipped filled
            // rectangle.
            paint.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleFill);
            dlb.save();

            // Set the renderer to clip out the rectangle inside the inner border.
            dlb.clip_rect(
                &b_inner,
                impeller::ImpellerClipOperation::kImpellerClipOperationDifference,
            );

            // Draw a rectangle at the outer border.
            dlb.draw_rect(&b_outer, paint);

            dlb.restore();
        }
    }
}

/// Calculates the rectangle describing the outermost limit of the border.
///
/// This is used for drawing the Rect borders in the case where the border width varies with each
/// side of the Rect.
pub(crate) fn get_outer_border(
    rect: &ImpellerRect,
    stroke_weight: &StrokeWeight,
    stroke_align: &StrokeAlign,
) -> ImpellerRect {
    let (top, right, bottom, left) = match stroke_weight {
        StrokeWeight::Individual { top, right, bottom, left } => (*top, *right, *bottom, *left),
        StrokeWeight::Uniform(w) => (*w, *w, *w, *w),
    };

    match stroke_align {
        StrokeAlign::Inside | StrokeAlign::Unspecified => *rect,
        StrokeAlign::Center => ImpellerRect {
            x: rect.x - left / 2.0,
            y: rect.y - top / 2.0,
            width: rect.width + left / 2.0 + right / 2.0,
            height: rect.height + top / 2.0 + bottom / 2.0,
        },
        StrokeAlign::Outside => ImpellerRect {
            x: rect.x - left,
            y: rect.y - top,
            width: rect.width + left + right,
            height: rect.height + top + bottom,
        },
    }
}

/// Calculates the rectangle describing the innermost limit of the border.
///
/// This is used for drawing the Rect borders in the case where the border width varies with each
/// side of the Rect.
pub(crate) fn get_inner_border(
    rect: &ImpellerRect,
    stroke_weight: &StrokeWeight,
    stroke_align: &StrokeAlign,
) -> ImpellerRect {
    let (top, right, bottom, left) = match stroke_weight {
        StrokeWeight::Individual { top, right, bottom, left } => (*top, *right, *bottom, *left),
        StrokeWeight::Uniform(w) => (*w, *w, *w, *w),
    };

    match stroke_align {
        StrokeAlign::Inside => ImpellerRect {
            x: rect.x + left,
            y: rect.y + top,
            width: rect.width - left - right,
            height: rect.height - top - bottom,
        },
        StrokeAlign::Center => ImpellerRect {
            x: rect.x + left / 2.0,
            y: rect.y + top / 2.0,
            width: rect.width - left / 2.0 - right / 2.0,
            height: rect.height - top / 2.0 - bottom / 2.0,
        },
        StrokeAlign::Outside | StrokeAlign::Unspecified => *rect,
    }
}

/// Configures the impeller renderer to draw a rect path as a stroke with proper stroke alignment.
///
/// NOTE: This requires paths to be drawn oversized to they will be properly clipped.
/// See the relevant section of `paints::to_stroke_paint`.
fn stroke_align_mask_rect(dlb: &mut DisplayListBuilder, style: &Style, fill_rect: &ImpellerRect) {
    match &style.stroke.stroke_align {
        StrokeAlign::Inside => {
            dlb.clip_rect(
                fill_rect,
                impeller::ImpellerClipOperation::kImpellerClipOperationIntersect,
            );
        }
        StrokeAlign::Outside => {
            dlb.clip_rect(
                fill_rect,
                impeller::ImpellerClipOperation::kImpellerClipOperationDifference,
            );
        }
        StrokeAlign::Center | StrokeAlign::Unspecified => { /* NOOP */ }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use impeller::ImpellerRect;
    use squoosh::drawable::style::{StrokeAlign, StrokeWeight};

    #[test]
    fn test_get_outer_border_uniform_center() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Center;

        // Center alignment: extends 5.0 (half) outward, 5.0 inward.
        // Outer border should be inflated by 5.0 on all sides.
        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 5.0); // 10 - 5
        assert_eq!(outer.y, 5.0); // 10 - 5
        assert_eq!(outer.width, 110.0); // 100 + 5 + 5
        assert_eq!(outer.height, 110.0);
    }

    #[test]
    fn test_get_outer_border_uniform_inside() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Inside;

        // Inside alignment: outer border IS the rect itself.
        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 10.0);
        assert_eq!(outer.y, 10.0);
        assert_eq!(outer.width, 100.0);
        assert_eq!(outer.height, 100.0);
    }

    #[test]
    fn test_get_outer_border_uniform_outside() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Outside;

        // Outside alignment: extends 10.0 outward.
        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 0.0); // 10 - 10
        assert_eq!(outer.y, 0.0);
        assert_eq!(outer.width, 120.0); // 100 + 10 + 10
        assert_eq!(outer.height, 120.0);
    }

    #[test]
    fn test_get_inner_border_uniform_center() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Center;

        // Center alignment: extends 5.0 inward.
        let inner = get_inner_border(&rect, &weight, &align);

        assert_eq!(inner.x, 15.0); // 10 + 5
        assert_eq!(inner.y, 15.0);
        assert_eq!(inner.width, 90.0); // 100 - 5 - 5
        assert_eq!(inner.height, 90.0);
    }

    #[test]
    fn test_get_outer_border_individual() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Individual { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 };
        let align = StrokeAlign::Outside;

        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 6.0); // 10 - 4 (left)
        assert_eq!(outer.y, 9.0); // 10 - 1 (top)
        assert_eq!(outer.width, 106.0); // 100 + 4 + 2
        assert_eq!(outer.height, 104.0); // 100 + 1 + 3
    }
}
