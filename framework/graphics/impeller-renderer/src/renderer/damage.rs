/*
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

//! The part of the screen a frame has to draw again.
//!
//! When the framebuffer keeps the last frame, a frame has to draw only the pixels it
//! changes. `damage` compares the display list of the last frame with the one of the new
//! frame, entry by entry, and returns the rect of the screen that covers every entry that
//! differs: where it was and where it is, with what its style draws around its shape.
//!
//! The comparison gives up, and the whole screen is drawn, whenever it cannot bound what
//! changed: the two lists differ in structure (other entries, transforms, clips or
//! pictures), or an entry that differs is inside a mask layer or under a transform with a
//! perspective. A rect that is too small leaves old pixels on the screen, so the whole
//! screen is drawn whenever the rect is in doubt.
//!
//! Android's hardware renderer and Flutter's partial repaint work the same way: only the
//! damage of a frame is drawn into a buffer that still holds the frame before.

use display_list::{ClipRegion, DisplayListAppearance, DisplayListEntry};
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::shape::{PathCommand, VectorPath};
use squoosh::drawable::style::{BoxShadow, StrokeWeight, Style};
use squoosh::drawable::transform::Transform;
use std::sync::Arc;

/// A rect of the screen in whole pixels, counted from the top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    /// The left edge.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width, more than 0.
    pub width: i32,
    /// The height, more than 0.
    pub height: i32,
}

impl ScreenRect {
    /// Returns the number of pixels of the rect.
    pub fn area(&self) -> i64 {
        self.width as i64 * self.height as i64
    }
}

/// What a frame has to draw again (`damage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    /// The frame draws what the last frame drew.
    Nothing,
    /// The frame differs from the last one inside this rect only.
    Rect(ScreenRect),
    /// The whole screen: what differs could not be bounded, for this reason.
    Whole(Reason),
}

/// Why a frame draws the whole screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// There is no last frame to build on, or the renderer was told to draw in full.
    NoLastFrame,
    /// The screen is rotated.
    RotatedScreen,
    /// The two display lists have other entries: more, fewer, or of other kinds.
    OtherEntries,
    /// A transform differs.
    OtherTransform,
    /// A clip region differs.
    OtherClip,
    /// A mask layer differs, or an entry inside one.
    Mask,
    /// A picture has another id, or does not end.
    OtherPicture,
    /// An entry that differs is under a transform that cannot be followed.
    Unbounded,
    /// What differs covers most of the screen.
    MostOfTheScreen,
    /// A picture that changed holds a text that reaches beyond its area: where the text
    /// was or is drawn is not bounded by its area.
    TextOverflow,
    /// The part could not be drawn.
    NotDrawn,
}

impl Reason {
    /// The number of reasons.
    pub const COUNT: usize = 11;
}

/// Pixels added around what was computed: an edge that is drawn smoothly reaches into the
/// next pixel, and the bounds are computed in floating point.
const MARGIN: f32 = 2.0;

/// Returns what the frame `now` has to draw again on a screen of `screen` pixels that shows
/// the frame `before`.
///
/// `to_screen` maps the coordinates of the display list to pixels of the screen (None: the
/// screen is rotated, the whole screen is drawn). `is_drawn` returns whether the renderer
/// draws the buffer of the external image with the given tag: such an image can show
/// another buffer in every frame, so it is always part of the damage.
///
/// `changed_pictures` gets the ids of the pictures of `now` whose content is not the one
/// they had in `before`: the pictures, and the pictures around them, that hold an entry
/// that differs.
pub fn damage(
    before: &[DisplayListEntry],
    now: &[DisplayListEntry],
    to_screen: Option<Transform>,
    screen: (u32, u32),
    is_drawn: &dyn Fn(&str) -> bool,
    changed_pictures: &mut Vec<u32>,
) -> Damage {
    changed_pictures.clear();
    let Some(to_screen) = to_screen else {
        return Damage::Whole(Reason::RotatedScreen);
    };
    let mut walk =
        Walk { transforms: vec![to_screen], masks: 0, damaged: None, text_differs: false };
    let (mut i, mut j) = (0, 0);
    while i < before.len() && j < now.len() {
        use DisplayListAppearance as A;
        let (was, is) = (&before[i], &now[j]);
        match (&was.appearance, &is.appearance) {
            (
                A::BeginPicture { id: was_id, content_hash: was_hash },
                A::BeginPicture { id, content_hash },
            ) => {
                if was_id != id {
                    return Damage::Whole(Reason::OtherPicture);
                }
                if was_hash == content_hash {
                    // The picture draws what it drew. Its entries are not compared, but an
                    // external image in it can show another buffer.
                    let (Some(was_end), Some(end)) = (picture_end(before, i), picture_end(now, j))
                    else {
                        return Damage::Whole(Reason::OtherPicture);
                    };
                    if let Err(reason) = walk.add_external_images(&now[j + 1..end], is_drawn) {
                        return Damage::Whole(reason);
                    }
                    (i, j) = (was_end + 1, end + 1);
                    continue;
                }
                changed_pictures.push(*id);
            }
            (A::EndPicture { id: was_id }, A::EndPicture { id }) => {
                if was_id != id {
                    return Damage::Whole(Reason::OtherPicture);
                }
            }
            (
                A::PushTransform3D { transform: was_transform, .. },
                A::PushTransform3D { transform, .. },
            ) => {
                if was_transform != transform {
                    return Damage::Whole(Reason::OtherTransform);
                }
                walk.push(transform);
            }
            (A::PopTransform3D { .. }, A::PopTransform3D { .. }) => walk.pop(),
            (
                A::PushClipRegion { clip_region: was_clip, .. },
                A::PushClipRegion { clip_region, .. },
            ) => {
                if !is_same_clip(was_clip, clip_region) {
                    return Damage::Whole(Reason::OtherClip);
                }
            }
            (A::PopClipRegion { .. }, A::PopClipRegion { .. }) => {}
            (
                A::PushMaskLayer { mask_layer: was_mask, .. },
                A::PushMaskLayer { mask_layer, .. },
            ) => {
                if was_mask.rect != mask_layer.rect || was_mask.is_masked != mask_layer.is_masked {
                    return Damage::Whole(Reason::Mask);
                }
                walk.masks += 1;
            }
            (A::PopMaskLayer { .. }, A::PopMaskLayer { .. }) => {
                walk.masks = walk.masks.saturating_sub(1);
            }
            _ => {
                // Two entries that draw, or two entries of different kinds.
                let always =
                    matches!(&is.appearance, A::ExternalImage { tag, .. } if is_drawn(tag));
                match is_same_drawing(was, is) {
                    None => return Damage::Whole(Reason::OtherEntries),
                    Some(true) if !always => {}
                    Some(_) => {
                        if let Err(reason) = walk.add(was).and_then(|()| walk.add(is)) {
                            return Damage::Whole(reason);
                        }
                    }
                }
            }
        }
        i += 1;
        j += 1;
    }
    if i != before.len() || j != now.len() {
        return Damage::Whole(Reason::OtherEntries);
    }

    let Some([left, top, right, bottom]) = walk.damaged else {
        return Damage::Nothing;
    };
    // In whole pixels, with the margin, inside the screen.
    let (width, height) = (screen.0 as f32, screen.1 as f32);
    let left = (left - MARGIN).floor().max(0.0);
    let top = (top - MARGIN).floor().max(0.0);
    let right = (right + MARGIN).ceil().min(width);
    let bottom = (bottom + MARGIN).ceil().min(height);
    if !(left < right && top < bottom) {
        // What differs is off the screen. A text is bounded by its area only while its
        // lines fit it, and here no picture tells whether they do: the lines of a text
        // whose area is off the screen can still reach into it.
        return if walk.text_differs {
            Damage::Whole(Reason::TextOverflow)
        } else {
            Damage::Nothing
        };
    }
    Damage::Rect(ScreenRect {
        x: left as i32,
        y: top as i32,
        width: (right - left) as i32,
        height: (bottom - top) as i32,
    })
}

/// The state of a walk over a display list: the transforms that are pushed, each composed
/// with the ones outside it down to the screen, and the bounds of what is damaged so far.
struct Walk {
    /// The last one maps the coordinates of an entry to the screen.
    transforms: Vec<Transform>,
    /// The mask layers the walk is inside of.
    masks: usize,
    /// Left, top, right and bottom on the screen.
    damaged: Option<[f32; 4]>,
    /// A text is among the entries that differ.
    text_differs: bool,
}

impl Walk {
    /// A transform takes row vectors: the one of the entry applies first, then the ones
    /// around it.
    fn push(&mut self, transform: &Transform) {
        if let Some(outer) = self.transforms.last() {
            self.transforms.push(transform.clone() * outer.clone());
        }
    }

    fn pop(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    /// Adds what `entry` can draw to the damage, or tells why that cannot be bounded.
    fn add(&mut self, entry: &DisplayListEntry) -> Result<(), Reason> {
        if self.masks > 0 {
            return Err(Reason::Mask);
        }
        let Some(to_screen) = self.transforms.last() else {
            return Err(Reason::Unbounded);
        };
        let Some(bounds) = ink(entry).and_then(|ink| bounds_on_screen(to_screen, &ink)) else {
            return Err(Reason::Unbounded);
        };
        use DisplayListAppearance as A;
        self.text_differs |= matches!(&entry.appearance, A::Text { .. } | A::StyledText { .. });
        self.damaged = Some(match self.damaged {
            None => bounds,
            Some([left, top, right, bottom]) => [
                left.min(bounds[0]),
                top.min(bounds[1]),
                right.max(bounds[2]),
                bottom.max(bounds[3]),
            ],
        });
        Ok(())
    }

    /// Adds to the damage every external image among `entries` whose buffer the renderer
    /// draws; `entries` are the inside of a picture that is not compared. Returns the reason
    /// when one of them cannot be bounded.
    fn add_external_images(
        &mut self,
        entries: &[DisplayListEntry],
        is_drawn: &dyn Fn(&str) -> bool,
    ) -> Result<(), Reason> {
        use DisplayListAppearance as A;
        let (depth, masks) = (self.transforms.len(), self.masks);
        let mut added = Ok(());
        for entry in entries {
            match &entry.appearance {
                A::PushTransform3D { transform, .. } => self.push(transform),
                A::PopTransform3D { .. } if self.transforms.len() > depth => self.pop(),
                A::PushMaskLayer { .. } => self.masks += 1,
                A::PopMaskLayer { .. } => self.masks = self.masks.saturating_sub(1),
                A::ExternalImage { tag, .. } if is_drawn(tag) => added = added.and(self.add(entry)),
                _ => {}
            }
        }
        self.transforms.truncate(depth);
        self.masks = masks;
        added
    }
}

/// Returns the index of the `EndPicture` that ends the picture beginning at `begin`.
fn picture_end(entries: &[DisplayListEntry], begin: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, entry) in entries.iter().enumerate().skip(begin + 1) {
        match &entry.appearance {
            DisplayListAppearance::BeginPicture { .. } => depth += 1,
            DisplayListAppearance::EndPicture { .. } if depth == 0 => return Some(index),
            DisplayListAppearance::EndPicture { .. } => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Returns true if the two styles are the same: the same `Arc`, or equal ones.
fn is_same_style(a: &Arc<Style>, b: &Arc<Style>) -> bool {
    Arc::ptr_eq(a, b) || **a == **b
}

/// Returns true if the two clip regions cut the same: the same kind and the same shape. The
/// style of a clip region is not read when the region is applied.
fn is_same_clip(a: &ClipRegion, b: &ClipRegion) -> bool {
    match (a, b) {
        (ClipRegion::Rect { style: _, rect: a_rect }, ClipRegion::Rect { style: _, rect }) => {
            a_rect == rect
        }
        (
            ClipRegion::RoundedRect {
                rect: a_rect,
                corner_radius: a_radius,
                corner_smoothing: a_smoothing,
                style: _,
            },
            ClipRegion::RoundedRect { rect, corner_radius, corner_smoothing, style: _ },
        ) => a_rect == rect && a_radius == corner_radius && a_smoothing == corner_smoothing,
        (
            ClipRegion::Path { path: a_path, stroke: a_stroke, style: _ },
            ClipRegion::Path { path, stroke, style: _ },
        ) => a_path == path && a_stroke == stroke,
        _ => false,
    }
}

/// Returns whether two drawing entries draw the same thing: Some(false) when they are of
/// one kind and differ, None when they are of different kinds or do not draw at all (the
/// two lists differ in structure).
fn is_same_drawing(was: &DisplayListEntry, is: &DisplayListEntry) -> Option<bool> {
    use DisplayListAppearance as A;
    // A path, an arc and an image are drawn into the size of the entry's bounds.
    let same_size = was.bounds.width == is.bounds.width && was.bounds.height == is.bounds.height;
    let same = match (&was.appearance, &is.appearance) {
        (A::Rect { rect: a_rect, style: a_style }, A::Rect { rect, style }) => {
            a_rect == rect && is_same_style(a_style, style)
        }
        (
            A::RoundedRect {
                rect: a_rect,
                corner_radius: a_radius,
                corner_smoothing: a_smoothing,
                style: a_style,
            },
            A::RoundedRect { rect, corner_radius, corner_smoothing, style },
        ) => {
            a_rect == rect
                && a_radius == corner_radius
                && a_smoothing == corner_smoothing
                && is_same_style(a_style, style)
        }
        (A::Text { area: a_area, text: a_text, style: a_style }, A::Text { area, text, style }) => {
            a_area == area && a_text == text && is_same_style(a_style, style)
        }
        (
            A::StyledText { area: a_area, text: a_text, style: a_style },
            A::StyledText { area, text, style },
        ) => a_area == area && a_text == text && is_same_style(a_style, style),
        (
            A::Path { path: a_path, stroke: a_stroke, style: a_style },
            A::Path { path, stroke, style },
        ) => same_size && a_path == path && a_stroke == stroke && is_same_style(a_style, style),
        (
            A::VectorRect {
                path: a_path,
                stroke: a_stroke,
                corner_radius: a_radius,
                style: a_style,
            },
            A::VectorRect { path, stroke, corner_radius, style },
        ) => {
            same_size
                && a_path == path
                && a_stroke == stroke
                && a_radius == corner_radius
                && is_same_style(a_style, style)
        }
        (
            A::Arc {
                path: a_path,
                stroke: a_stroke,
                stroke_cap: a_cap,
                start_angle_degrees: a_start,
                sweep_angle_degrees: a_sweep,
                inner_radius: a_inner,
                corner_radius: a_radius,
                style: a_style,
            },
            A::Arc {
                path,
                stroke,
                stroke_cap,
                start_angle_degrees,
                sweep_angle_degrees,
                inner_radius,
                corner_radius,
                style,
            },
        ) => {
            same_size
                && a_path == path
                && a_stroke == stroke
                && a_cap == stroke_cap
                && a_start == start_angle_degrees
                && a_sweep == sweep_angle_degrees
                && a_inner == inner_radius
                && a_radius == corner_radius
                && is_same_style(a_style, style)
        }
        (
            A::Image {
                name: a_name,
                width: a_width,
                height: a_height,
                fill: a_fill,
                opacity: a_opacity,
            },
            A::Image { name, width, height, fill, opacity },
        ) => {
            was.bounds == is.bounds
                && a_name == name
                && a_width == width
                && a_height == height
                && a_fill == fill
                && a_opacity == opacity
        }
        (
            A::ExternalImage { tag: a_tag, rect: a_rect, opacity: a_opacity },
            A::ExternalImage { tag, rect, opacity },
        ) => a_tag == tag && a_rect == rect && a_opacity == opacity,
        (A::DebugOutline { rect: a_rect, color: a_color }, A::DebugOutline { rect, color }) => {
            a_rect == rect && a_color == color
        }
        _ => return None,
    };
    Some(same)
}

/// The width of the outline the renderer draws for `DebugOutline`.
pub const DEBUG_OUTLINE_WIDTH: f32 = 10.0;

/// The factor a blur radius is taken with: the renderer blurs a shadow with a third or a half
/// of its blur radius as the sigma, and a blur fades out within three sigmas.
const BLUR_REACH: f32 = 2.0;

/// The factor the weight of a path's stroke is taken with: a stroke that is aligned inside
/// or outside is drawn at twice its weight, and a miter join reaches up to four times half
/// the drawn width.
const PATH_STROKE_REACH: f32 = 4.0;

/// Returns the rect `entry` can draw into, in the coordinates of its node: its shape, and
/// what its style draws around the shape, as the functions that draw the entry place it
/// (`render_rect`, `render_rounded_rect`, `render_path`, `draw_image_texture`,
/// `render_text`). None for an entry that does not draw, and for one whose drawing cannot be
/// bounded.
fn ink(entry: &DisplayListEntry) -> Option<Rect> {
    use DisplayListAppearance as A;
    let size = Rect { x: 0.0, y: 0.0, width: entry.bounds.width, height: entry.bounds.height };
    match &entry.appearance {
        A::Rect { rect, style } | A::RoundedRect { rect, style, .. } => {
            let stroke = stroke_weight(style);
            Some(grown(rect, shadow_reach_of_rect(rect, style, stroke)?.max(stroke)))
        }
        A::Path { path, stroke, style } | A::VectorRect { path, stroke, style, .. } => {
            ink_of_path(&size, size, path, stroke, style)
        }
        A::Arc { path, stroke, corner_radius, style, .. } => {
            // An arc without prepared paths is made from the size of its node. A rounded
            // end of it reaches out of the node by its corner radius at most, and by a
            // quarter of the node's smaller side at most.
            let quarter = size.width.min(size.height) / 4.0;
            let rounded =
                if *corner_radius < 0.0 { -corner_radius } else { corner_radius.min(quarter) };
            ink_of_path(&size, grown(&size, rounded.max(0.0)), path, stroke, style)
        }
        A::Text { area, style, .. } => Some(grown(area, around_text(style, style.font_size))),
        A::StyledText { area, text, style } => {
            let largest =
                text.iter().map(|run| run.style.font_size).fold(style.font_size, f32::max);
            Some(grown(area, around_text(style, largest)))
        }
        // An image is drawn at the origin of its node: into the node's size, or at its own.
        A::Image { width, height, .. } => {
            let own = Rect { x: 0.0, y: 0.0, width: *width as f32, height: *height as f32 };
            Some(united(&size, &own))
        }
        A::ExternalImage { rect, .. } => Some(*rect),
        A::DebugOutline { rect, .. } => Some(grown(rect, DEBUG_OUTLINE_WIDTH)),
        _ => None,
    }
}

/// Returns the rect a path can draw into. A path is drawn at its own coordinates, not scaled
/// into the `size` of its node: for a node that is rotated the size is the one of its
/// bounding box, and the path reaches out of it. So the rect holds `within` and every point
/// of `path` and of `stroke`, the reach of a stroke around them, and their shadows.
fn ink_of_path(
    size: &Rect,
    within: Rect,
    path: &VectorPath,
    stroke: &VectorPath,
    style: &Style,
) -> Option<Rect> {
    let geometry = with_path(with_path(within, path)?, stroke)?;
    let drawn = grown(&geometry, stroke_weight(style) * PATH_STROKE_REACH);
    Some(united(&drawn, &shadows_of_path(&geometry, size, style)?))
}

/// Returns `rect` with `by` added at every side.
fn grown(rect: &Rect, by: f32) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        width: rect.width + 2.0 * by,
        height: rect.height + 2.0 * by,
    }
}

/// Returns the smallest rect that holds `a` and `b`.
fn united(a: &Rect, b: &Rect) -> Rect {
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    Rect { x: left, y: top, width: right - left, height: bottom - top }
}

/// Returns `bounds` grown to hold every point of `path`, the control points of its curves
/// among them: a curve lies between its end points and its control points. None for a
/// point that is not a number.
fn with_path(bounds: Rect, path: &VectorPath) -> Option<Rect> {
    let (mut left, mut top) = (bounds.x, bounds.y);
    let (mut right, mut bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
    let mut hold = |x: f32, y: f32| {
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        x.is_finite() && y.is_finite()
    };
    for command in path.iter().flat_map(|element| &element.commands) {
        let finite = match *command {
            PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } => hold(x, y),
            PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                hold(p1_x, p1_y) && hold(p2_x, p2_y) && hold(x, y)
            }
            PathCommand::QuadTo { px, py, x, y } => hold(px, py) && hold(x, y),
            PathCommand::Close => true,
        };
        if !finite {
            return None;
        }
    }
    Some(Rect { x: left, y: top, width: right - left, height: bottom - top })
}

/// Returns the weight of the stroke of `style`, the largest of its sides, whatever its
/// alignment and whether the style has a stroke paint: the renderer places a shadow around
/// the outer border of a stroke also when nothing is stroked.
fn stroke_weight(style: &Style) -> f32 {
    match style.stroke.stroke_weight {
        StrokeWeight::Uniform(weight) => weight.abs(),
        StrokeWeight::Individual { top, right, bottom, left } => {
            top.abs().max(right.abs()).max(bottom.abs()).max(left.abs())
        }
    }
}

/// Returns how far the outset shadows of `rect` reach beyond it (0 without one), as
/// `render_rect` and `render_rounded_rect` draw them: the rect, scaled about its centre to
/// its outer border plus the spread, moved by the offset and blurred under that scale. An
/// inset shadow stays inside the outer border. None when the scale has no bound: a rect
/// less than a pixel wide or high.
fn shadow_reach_of_rect(rect: &Rect, style: &Style, stroke: f32) -> Option<f32> {
    let mut reach = 0.0f32;
    for shadow in &style.box_shadow {
        let BoxShadow::Outset(shadow) = shadow else {
            continue;
        };
        if !(rect.width >= 1.0 && rect.height >= 1.0) {
            return None;
        }
        let border = stroke + shadow.spread_radius.abs();
        let scale = ((rect.width + 2.0 * border) / rect.width)
            .max((rect.height + 2.0 * border) / rect.height)
            .max(1.0);
        let offset = shadow.offset_x.abs().max(shadow.offset_y.abs());
        // Without a fill the shadow is the stroke, drawn under the same scale.
        let blurred = (BLUR_REACH * shadow.blur_radius.abs() + stroke) * scale;
        reach = reach.max(border + offset + blurred);
    }
    Some(reach)
}

/// Returns the rect that holds `geometry`, the bounds of a path, and its outset shadows as
/// `render_path` draws them: the path, moved by the offset and then scaled about the origin
/// of its node by the node's `size` plus the spread, and blurred under that scale. None
/// when the scale has no bound.
fn shadows_of_path(geometry: &Rect, size: &Rect, style: &Style) -> Option<Rect> {
    let mut bounds = *geometry;
    for shadow in &style.box_shadow {
        let BoxShadow::Outset(shadow) = shadow else {
            continue;
        };
        if !(size.width >= 1.0 && size.height >= 1.0) {
            return None;
        }
        let scale_x = (size.width + shadow.spread_radius) / size.width;
        let scale_y = (size.height + shadow.spread_radius) / size.height;
        if !(scale_x > 0.0 && scale_y > 0.0) {
            return None;
        }
        let moved = Rect {
            x: (geometry.x + shadow.offset_x) * scale_x,
            y: (geometry.y + shadow.offset_y) * scale_y,
            width: geometry.width * scale_x,
            height: geometry.height * scale_y,
        };
        let blur = BLUR_REACH * shadow.blur_radius.abs() * scale_x.max(scale_y).max(1.0);
        bounds = united(&bounds, &grown(&moved, blur));
    }
    Some(bounds)
}

/// Returns how far a text of `font_size` drawn in `style` can reach beyond its area while
/// its lines fit the area (`reaches_beyond` in text.rs tells when they do not): glyphs that
/// hang over the edge of a line, its strokes and its shadow. A stroke of a text is drawn
/// around every glyph at up to twice its weight, whatever its alignment.
fn around_text(style: &Style, font_size: f32) -> f32 {
    let shadow = style.text_shadow.as_ref().map_or(0.0, |shadow| {
        shadow.offset_x.abs().max(shadow.offset_y.abs()) + BLUR_REACH * shadow.blur_radius.abs()
    });
    font_size.abs() + 2.0 * stroke_weight(style) + shadow
}

/// Returns the bounds on the screen (left, top, right, bottom) of `rect` under `to_screen`.
/// Transforms take row vectors: a point goes to `p * m`. None for a transform with a
/// perspective.
fn bounds_on_screen(to_screen: &Transform, rect: &Rect) -> Option<[f32; 4]> {
    const EPSILON: f32 = 1e-4;
    let m = to_screen;
    if m.m14.abs() > EPSILON || m.m24.abs() > EPSILON || (m.m44 - 1.0).abs() > EPSILON {
        return None;
    }
    let corners = [
        (rect.x, rect.y),
        (rect.x + rect.width, rect.y),
        (rect.x, rect.y + rect.height),
        (rect.x + rect.width, rect.y + rect.height),
    ];
    let mut bounds = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for (x, y) in corners {
        let on_screen = (x * m.m11 + y * m.m21 + m.m41, x * m.m12 + y * m.m22 + m.m42);
        if !(on_screen.0.is_finite() && on_screen.1.is_finite()) {
            return None;
        }
        bounds[0] = bounds[0].min(on_screen.0);
        bounds[1] = bounds[1].min(on_screen.1);
        bounds[2] = bounds[2].max(on_screen.0);
        bounds[3] = bounds[3].max(on_screen.1);
    }
    Some(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use display_list::MaskLayer;
    use har_types::resources::ResourceToken;
    use squoosh::drawable::shape::{PathElement, StrokeCap, WindingRule};
    use squoosh::drawable::style::{Background, ShadowStyle, Stroke, StrokeAlign};
    use squoosh::drawable::text::{StyledTextRun, TextShadow, TextStyle};

    const SCREEN: (u32, u32) = (1920, 1080);

    fn entry(bounds: Rect, appearance: DisplayListAppearance) -> DisplayListEntry {
        DisplayListEntry {
            bounds,
            absolute_bounds: bounds,
            appearance,
            name: None,
            interactive: false,
        }
    }

    fn style(opacity: f32) -> Arc<Style> {
        Arc::new(Style { opacity, ..Style::default() })
    }

    fn rect(x: f32, y: f32, width: f32, height: f32, opacity: f32) -> DisplayListEntry {
        let rect = Rect::new(x, y, width, height);
        entry(rect, DisplayListAppearance::Rect { rect, style: style(opacity) })
    }

    fn text(content: &str, font_size: f32) -> DisplayListEntry {
        let area = Rect::new(0.0, 0.0, 100.0, 20.0);
        let style = Arc::new(Style { font_size, opacity: 1.0, ..Style::default() });
        entry(area, DisplayListAppearance::Text { area, text: content.to_string(), style })
    }

    fn moved(x: f32, y: f32, inside: Vec<DisplayListEntry>) -> Vec<DisplayListEntry> {
        scaled(1.0, x, y, inside)
    }

    fn scaled(scale: f32, x: f32, y: f32, inside: Vec<DisplayListEntry>) -> Vec<DisplayListEntry> {
        let transform =
            Transform::make_scale(scale, scale, 1.0) * Transform::make_translate(x, y, 0.0);
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut entries =
            vec![entry(none, DisplayListAppearance::PushTransform3D { transform, level: 0 })];
        entries.extend(inside);
        entries.push(entry(none, DisplayListAppearance::PopTransform3D { level: 0 }));
        entries
    }

    fn picture(id: u32, content_hash: u64, inside: Vec<DisplayListEntry>) -> Vec<DisplayListEntry> {
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let mut entries =
            vec![entry(none, DisplayListAppearance::BeginPicture { id, content_hash })];
        entries.extend(inside);
        entries.push(entry(none, DisplayListAppearance::EndPicture { id }));
        entries
    }

    fn external(tag: &str) -> DisplayListEntry {
        let rect = Rect::new(0.0, 0.0, 320.0, 200.0);
        let appearance =
            DisplayListAppearance::ExternalImage { tag: tag.to_string(), rect, opacity: 1.0 };
        entry(rect, appearance)
    }

    fn of(before: &[DisplayListEntry], now: &[DisplayListEntry]) -> Damage {
        let to_screen = Some(Transform::make_scale(1.0, 1.0, 1.0));
        damage(before, now, to_screen, SCREEN, &|_| false, &mut Vec::new())
    }

    /// The rect with the margin around it.
    fn around(x: i32, y: i32, width: i32, height: i32) -> Damage {
        let margin = MARGIN as i32;
        Damage::Rect(ScreenRect {
            x: x - margin,
            y: y - margin,
            width: width + 2 * margin,
            height: height + 2 * margin,
        })
    }

    #[test]
    fn the_same_frame_has_no_damage() {
        let frame = |opacity: f32| {
            let mut entries = moved(100.0, 200.0, vec![rect(0.0, 0.0, 50.0, 20.0, opacity)]);
            entries.extend(picture(1, 10, moved(500.0, 600.0, vec![text("a", 16.0)])));
            entries
        };
        // equal entries in other allocations, as the next frame brings them
        assert_eq!(of(&frame(1.0), &frame(1.0)), Damage::Nothing);
        assert_eq!(of(&[], &[]), Damage::Nothing);
    }

    #[test]
    fn an_entry_that_differs_is_damaged_where_it_is_on_the_screen() {
        let frame = |opacity: f32| {
            let mut entries = vec![rect(0.0, 0.0, 1920.0, 1080.0, 1.0)];
            let inner = moved(10.0, 20.0, vec![rect(5.0, 5.0, 50.0, 20.0, opacity)]);
            entries.extend(moved(100.0, 200.0, inner));
            entries.push(rect(0.0, 0.0, 30.0, 30.0, 1.0));
            entries
        };
        assert_eq!(of(&frame(1.0), &frame(0.5)), around(115, 225, 50, 20));

        // under a scale the rect is scaled
        let frame =
            |opacity: f32| scaled(2.0, 100.0, 200.0, vec![rect(5.0, 5.0, 50.0, 20.0, opacity)]);
        assert_eq!(of(&frame(1.0), &frame(0.5)), around(110, 210, 100, 40));
    }

    #[test]
    fn two_entries_that_differ_are_damaged_in_one_rect() {
        let frame = |first: f32, second: f32| {
            let mut entries = moved(100.0, 100.0, vec![rect(0.0, 0.0, 10.0, 10.0, first)]);
            entries.extend(moved(300.0, 400.0, vec![rect(0.0, 0.0, 20.0, 30.0, second)]));
            entries
        };
        assert_eq!(of(&frame(1.0, 1.0), &frame(0.5, 0.5)), around(100, 100, 220, 330));
        assert_eq!(of(&frame(1.0, 1.0), &frame(1.0, 0.5)), around(300, 400, 20, 30));
    }

    #[test]
    fn an_entry_with_another_shape_is_damaged_where_it_was_and_where_it_is() {
        let frame = |x: f32, width: f32| moved(100.0, 100.0, vec![rect(x, 0.0, width, 10.0, 1.0)]);
        assert_eq!(of(&frame(0.0, 10.0), &frame(50.0, 10.0)), around(100, 100, 60, 10));
        assert_eq!(of(&frame(0.0, 40.0), &frame(0.0, 10.0)), around(100, 100, 40, 10));
    }

    const BLACK: har_types::Color = har_types::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

    fn shadow(blur_radius: f32, spread_radius: f32, offset: f32) -> ShadowStyle {
        ShadowStyle {
            blur_radius,
            spread_radius,
            color: BLACK,
            offset_x: offset,
            offset_y: -offset,
        }
    }

    fn stroke(align: StrokeAlign, weight: StrokeWeight) -> Stroke {
        Stroke {
            stroke_align: align,
            stroke_weight: weight,
            strokes: vec![Background::Solid(BLACK)],
        }
    }

    /// A style of `opacity` with `change` applied.
    fn styled(opacity: f32, change: &dyn Fn(&mut Style)) -> Arc<Style> {
        let mut style = Style { opacity, ..Style::default() };
        change(&mut style);
        Arc::new(style)
    }

    /// The damage of an entry at (500, 500) that `drawing` makes of a style, when only the
    /// opacity of the style differs.
    fn of_drawing(drawing: &dyn Fn(Arc<Style>) -> DisplayListEntry) -> Damage {
        let frame = |opacity: f32| moved(500.0, 500.0, vec![drawing(style(opacity))]);
        of(&frame(1.0), &frame(0.5))
    }

    fn lines(points: &[(f32, f32)]) -> VectorPath {
        let mut commands = vec![PathCommand::MoveTo { x: points[0].0, y: points[0].1 }];
        commands.extend(points[1..].iter().map(|&(x, y)| PathCommand::LineTo { x, y }));
        commands.push(PathCommand::Close);
        vec![PathElement { commands, winding_rule: WindingRule::NonZero }].into()
    }

    fn no_path() -> VectorPath {
        Vec::new().into()
    }

    /// A path in a node of 100 x 50.
    fn path(path: VectorPath, stroke: VectorPath, style: Arc<Style>) -> DisplayListEntry {
        // The position of the bounds is the one of the node in its parent, which the
        // transforms around the entry already hold: nothing is drawn by it.
        let bounds = Rect::new(40.0, 30.0, 100.0, 50.0);
        entry(bounds, DisplayListAppearance::Path { path, stroke, style })
    }

    #[test]
    fn the_damage_holds_what_a_style_draws_around_a_rect() {
        // A rect of 100 x 50, and one of 100 x 100 that a spread of 25 scales by 1.5.
        let with = |height: f32, opacity: f32, change: &dyn Fn(&mut Style)| {
            let rect = Rect::new(0.0, 0.0, 100.0, height);
            let appearance = DisplayListAppearance::Rect { rect, style: styled(opacity, change) };
            moved(500.0, 500.0, vec![entry(rect, appearance)])
        };
        let grows_of = |height: i32, by: i32, change: &dyn Fn(&mut Style)| {
            let expected = around(500 - by, 500 - by, 100 + 2 * by, height + 2 * by);
            let height = height as f32;
            assert_eq!(of(&with(height, 1.0, change), &with(height, 0.5, change)), expected);
        };
        let grows = |by: i32, change: &dyn Fn(&mut Style)| grows_of(50, by, change);
        grows(0, &|_| {});

        // The weight of the stroke, whatever its alignment and whether it has a paint: a
        // shadow is placed around the outer border also when nothing is stroked.
        grows(6, &|s| s.stroke = stroke(StrokeAlign::Outside, StrokeWeight::Uniform(6.0)));
        grows(6, &|s| s.stroke = stroke(StrokeAlign::Center, StrokeWeight::Uniform(6.0)));
        grows(6, &|s| s.stroke = stroke(StrokeAlign::Inside, StrokeWeight::Uniform(6.0)));
        grows(6, &|s| s.stroke.stroke_weight = StrokeWeight::Uniform(6.0));
        let sides = StrokeWeight::Individual { top: 1.0, right: 8.0, bottom: 2.0, left: 3.0 };
        grows(8, &|s| s.stroke = stroke(StrokeAlign::Outside, sides.clone()));

        // An outset shadow: its offset, and its blur at twice the radius.
        grows(4, &|s| s.box_shadow = vec![BoxShadow::Outset(shadow(0.0, 0.0, 4.0))]);
        grows(20, &|s| s.box_shadow = vec![BoxShadow::Outset(shadow(10.0, 0.0, 0.0))]);
        grows(24, &|s| s.box_shadow = vec![BoxShadow::Outset(shadow(10.0, 0.0, 4.0))]);
        // The spread scales the shadow, and its blur with it: 25 + 4 + 20 * 1.5.
        let spread =
            |s: &mut Style| s.box_shadow = vec![BoxShadow::Outset(shadow(10.0, 25.0, 4.0))];
        grows_of(100, 59, &spread);
        // The shadow lies around the outer border of the stroke, so the two add up: the
        // border of 50 scales by 2, and the stroke is drawn under that scale too.
        // 50 + 4 + (20 + 50) * 2, where the stroke alone gives 50 and the shadow alone 24.
        grows_of(100, 194, &|s| {
            s.stroke.stroke_weight = StrokeWeight::Uniform(50.0);
            s.box_shadow = vec![BoxShadow::Outset(shadow(10.0, 0.0, 4.0))];
        });
        // The furthest of several shadows.
        grows(24, &|s| {
            s.box_shadow = vec![
                BoxShadow::Outset(shadow(0.0, 0.0, 4.0)),
                BoxShadow::Outset(shadow(10.0, 0.0, 4.0)),
            ]
        });
        // An inset shadow is cut at the outer border.
        grows(0, &|s| s.box_shadow = vec![BoxShadow::Inset(shadow(10.0, 2.0, 4.0))]);
        grows(6, &|s| {
            s.stroke.stroke_weight = StrokeWeight::Uniform(6.0);
            s.box_shadow = vec![BoxShadow::Inset(shadow(10.0, 2.0, 4.0))];
        });

        // A rounded rect draws them as a rect does.
        let rounded = |style: Arc<Style>| {
            let rect = Rect::new(0.0, 0.0, 100.0, 50.0);
            let (corner_radius, corner_smoothing) = ([8.0; 4], 0.0);
            let appearance =
                DisplayListAppearance::RoundedRect { rect, corner_radius, corner_smoothing, style };
            entry(rect, appearance)
        };
        assert_eq!(of_drawing(&rounded), around(500, 500, 100, 50));
        let with_shadow = |style: Arc<Style>| {
            let shadow = BoxShadow::Outset(shadow(10.0, 0.0, 4.0));
            rounded(Arc::new(Style { box_shadow: vec![shadow], ..(*style).clone() }))
        };
        assert_eq!(of_drawing(&with_shadow), around(476, 476, 148, 98));

        // The shadow of a rect without a size cannot be bounded: its scale has no limit.
        let flat = |opacity: f32| {
            let rect = Rect::new(0.0, 0.0, 100.0, 0.0);
            let change =
                |s: &mut Style| s.box_shadow = vec![BoxShadow::Outset(shadow(1.0, 1.0, 0.0))];
            let appearance = DisplayListAppearance::Rect { rect, style: styled(opacity, &change) };
            vec![entry(rect, appearance)]
        };
        assert_eq!(of(&flat(1.0), &flat(0.5)), Damage::Whole(Reason::Unbounded));
    }

    #[test]
    fn the_damage_of_a_path_holds_the_points_of_the_path() {
        // A path that stays in its node: the size of the node, at the origin of the node.
        let inside = || lines(&[(10.0, 10.0), (90.0, 10.0), (50.0, 40.0)]);
        assert_eq!(
            of_drawing(&|style| path(inside(), no_path(), style)),
            around(500, 500, 100, 50)
        );

        // The path of a rotated node reaches out of the node's size, which is the one of
        // its bounding box, and so does the path of its stroke.
        let turned = || lines(&[(-20.0, 10.0), (90.0, -10.0), (130.0, 40.0), (50.0, 70.0)]);
        let expected = around(480, 490, 150, 80);
        assert_eq!(of_drawing(&|style| path(turned(), no_path(), style)), expected);
        assert_eq!(of_drawing(&|style| path(no_path(), turned(), style)), expected);
        assert_eq!(of_drawing(&|style| path(inside(), turned(), style)), expected);

        // A curve lies between its end points and its control points.
        let curve = |commands: Vec<PathCommand>| -> VectorPath {
            let mut all = vec![PathCommand::MoveTo { x: 0.0, y: 0.0 }];
            all.extend(commands);
            vec![PathElement { commands: all, winding_rule: WindingRule::NonZero }].into()
        };
        let cubic = || {
            let (p1_x, p1_y, p2_x, p2_y) = (-30.0, 0.0, 0.0, 90.0);
            curve(vec![PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x: 160.0, y: 20.0 }])
        };
        assert_eq!(of_drawing(&|style| path(cubic(), no_path(), style)), around(470, 500, 190, 90));
        let quad = || curve(vec![PathCommand::QuadTo { px: 50.0, py: -40.0, x: 100.0, y: 0.0 }]);
        assert_eq!(of_drawing(&|style| path(quad(), no_path(), style)), around(500, 460, 100, 90));

        // A vector rect and an arc with prepared paths are drawn as a path.
        let vector_rect = |style: Arc<Style>| {
            let (path, stroke, corner_radius) = (turned(), no_path(), [0.0; 4]);
            let appearance =
                DisplayListAppearance::VectorRect { path, stroke, corner_radius, style };
            entry(Rect::new(40.0, 30.0, 100.0, 50.0), appearance)
        };
        assert_eq!(of_drawing(&vector_rect), expected);
        assert_eq!(of_drawing(&|style| arc(turned(), 0.0, style)), expected);

        // A point that is not a number: the path cannot be bounded.
        let broken = || lines(&[(0.0, 0.0), (f32::NAN, 10.0)]);
        let unbounded = Damage::Whole(Reason::Unbounded);
        assert_eq!(of_drawing(&|style| path(broken(), no_path(), style)), unbounded);
        assert_eq!(of_drawing(&|style| path(no_path(), broken(), style)), unbounded);
    }

    /// An arc in a node of 100 x 50.
    fn arc(path: VectorPath, corner_radius: f32, style: Arc<Style>) -> DisplayListEntry {
        let appearance = DisplayListAppearance::Arc {
            path,
            stroke: no_path(),
            stroke_cap: StrokeCap::Square,
            start_angle_degrees: 0.0,
            sweep_angle_degrees: 270.0,
            inner_radius: 0.5,
            corner_radius,
            style,
        };
        entry(Rect::new(40.0, 30.0, 100.0, 50.0), appearance)
    }

    #[test]
    fn the_damage_of_a_path_holds_its_stroke_and_its_shadows() {
        let turned = || lines(&[(-20.0, 10.0), (90.0, -10.0), (130.0, 40.0), (50.0, 70.0)]);
        let with = |change: &dyn Fn(&mut Style)| {
            let frame = |opacity: f32| {
                moved(500.0, 500.0, vec![path(turned(), no_path(), styled(opacity, change))])
            };
            of(&frame(1.0), &frame(0.5))
        };
        // A stroke around the points: drawn at twice its weight when it is aligned inside
        // or outside, and a pointed join reaches twice that width.
        let weight =
            |s: &mut Style| s.stroke = stroke(StrokeAlign::Outside, StrokeWeight::Uniform(2.0));
        assert_eq!(with(&weight), around(472, 482, 166, 96));

        // A shadow is the path, moved by the offset and then scaled about the origin of
        // the node by the node's size plus the spread: 150 / 100 and 100 / 50.
        // Across: (-20 + 4) * 1.5 = -24 to (130 + 4) * 1.5 = 201.
        // Down: (-10 - 4) * 2 = -28 to (70 - 4) * 2 = 132.
        let far = |s: &mut Style| s.box_shadow = vec![BoxShadow::Outset(shadow(0.0, 50.0, 4.0))];
        assert_eq!(with(&far), around(476, 472, 225, 160));
        // Its blur, at twice the radius, under the larger of the two scales.
        let blurred =
            |s: &mut Style| s.box_shadow = vec![BoxShadow::Outset(shadow(10.0, 50.0, 4.0))];
        assert_eq!(with(&blurred), around(436, 432, 305, 240));
        // An inset shadow of a path is not drawn.
        let inset = |s: &mut Style| s.box_shadow = vec![BoxShadow::Inset(shadow(10.0, 50.0, 4.0))];
        assert_eq!(with(&inset), around(480, 490, 150, 80));
        // A spread that turns the shadow over cannot be followed.
        let over = |s: &mut Style| s.box_shadow = vec![BoxShadow::Outset(shadow(0.0, -60.0, 0.0))];
        assert_eq!(with(&over), Damage::Whole(Reason::Unbounded));
    }

    #[test]
    fn the_damage_of_an_arc_without_paths_holds_its_rounded_ends() {
        // The renderer makes the arc from the size of the node. A rounded end reaches out
        // by the corner radius, and by a quarter of the smaller side at most.
        assert_eq!(of_drawing(&|style| arc(no_path(), 0.0, style)), around(500, 500, 100, 50));
        assert_eq!(of_drawing(&|style| arc(no_path(), 5.0, style)), around(495, 495, 110, 60));
        // 12.5 pixels: out to the whole pixels around it
        let quarter = Damage::Rect(ScreenRect { x: 485, y: 485, width: 130, height: 80 });
        assert_eq!(of_drawing(&|style| arc(no_path(), 40.0, style)), quarter);
        // A negative radius moves the ends the other way, by its whole amount.
        assert_eq!(of_drawing(&|style| arc(no_path(), -40.0, style)), around(460, 460, 180, 130));
    }

    #[test]
    fn the_damage_of_an_image_is_where_the_image_is_drawn() {
        let image = |name: &str, size: u32, fill: bool| {
            let name = ResourceToken::new(name.len(), name.as_bytes()[0] as u64);
            let (width, height, opacity) = (size, size, 1.0);
            let appearance = DisplayListAppearance::Image { name, width, height, fill, opacity };
            // The position of the bounds is the one of the node in its parent; the image
            // is drawn at the origin of the node.
            vec![entry(Rect::new(40.0, 30.0, 100.0, 50.0), appearance)]
        };
        let frame =
            |name: &str, size: u32, fill: bool| moved(500.0, 500.0, image(name, size, fill));
        // Scaled into the size of the node.
        assert_eq!(of(&frame("a", 64, true), &frame("a", 64, true)), Damage::Nothing);
        assert_eq!(of(&frame("a", 64, true), &frame("b", 64, true)), around(500, 500, 100, 64));
        assert_eq!(of(&frame("a", 20, true), &frame("b", 20, true)), around(500, 500, 100, 50));
        // At its own size, which can be more than the node's.
        assert_eq!(of(&frame("a", 20, false), &frame("b", 20, false)), around(500, 500, 100, 50));
        assert_eq!(
            of(&frame("a", 300, false), &frame("b", 300, false)),
            around(500, 500, 300, 300)
        );
        assert_eq!(of(&frame("a", 300, false), &frame("a", 20, false)), around(500, 500, 300, 300));
    }

    #[test]
    fn the_damage_of_a_text_holds_what_its_style_draws_around_its_area() {
        let text_of = |content: &str, change: &dyn Fn(&mut Style)| {
            let area = Rect::new(0.0, 0.0, 100.0, 20.0);
            let style = styled(1.0, &|s| {
                s.font_size = 16.0;
                change(s);
            });
            let appearance = DisplayListAppearance::Text { area, text: content.to_string(), style };
            moved(500.0, 500.0, vec![entry(area, appearance)])
        };
        let grows = |by: i32, change: &dyn Fn(&mut Style)| {
            let expected = around(500 - by, 500 - by, 100 + 2 * by, 20 + 2 * by);
            assert_eq!(of(&text_of("a", change), &text_of("b", change)), expected);
        };
        // Its font size: glyphs hang over the edge of a line.
        grows(16, &|_| {});
        // A stroke is drawn around every glyph at twice its weight, whatever its alignment.
        grows(22, &|s| s.stroke = stroke(StrokeAlign::Inside, StrokeWeight::Uniform(3.0)));
        // A shadow: its offset, and its blur at twice the radius.
        let shadow = |s: &mut Style| {
            let (blur_radius, offset_x, offset_y) = (5.0, 2.0, -4.0);
            s.text_shadow = Some(TextShadow { blur_radius, color: BLACK, offset_x, offset_y });
        };
        grows(30, &shadow);

        // Runs of text: the largest font size among the runs and the style.
        let runs = |content: &str, font_size: f32| {
            let area = Rect::new(0.0, 0.0, 100.0, 20.0);
            let style = styled(1.0, &|s| s.font_size = 16.0);
            let run = StyledTextRun {
                text: content.to_string(),
                style: TextStyle {
                    text_color: style.text_color.clone(),
                    font_size,
                    font_family: style.font_family.clone(),
                    font_weight: style.font_weight,
                    font_style: style.font_style,
                    letter_spacing: 0.0,
                    line_height: style.line_height.clone(),
                    text_decoration: style.text_decoration,
                },
            };
            let appearance = DisplayListAppearance::StyledText { area, text: vec![run], style };
            moved(500.0, 500.0, vec![entry(area, appearance)])
        };
        assert_eq!(of(&runs("a", 8.0), &runs("b", 8.0)), around(484, 484, 132, 52));
        assert_eq!(of(&runs("a", 40.0), &runs("b", 40.0)), around(460, 460, 180, 100));
    }

    /// A change of one value of an entry of the given kind.
    macro_rules! set {
        ($kind:ident, $field:ident, $value:expr) => {
            (&|entry: &mut DisplayListEntry| match &mut entry.appearance {
                DisplayListAppearance::$kind { $field, .. } => *$field = $value,
                _ => unreachable!(),
            }) as &dyn Fn(&mut DisplayListEntry)
        };
    }

    #[test]
    fn every_kind_of_entry_is_compared_by_every_value() {
        let bounds = Rect::new(0.0, 0.0, 100.0, 50.0);
        let wider = Rect::new(0.0, 0.0, 101.0, 50.0);
        let shape = |x: f32| lines(&[(0.0, 0.0), (x, 0.0), (0.0, 50.0)]);
        let resized = (&|entry: &mut DisplayListEntry| entry.bounds.width += 1.0)
            as &dyn Fn(&mut DisplayListEntry);
        let run = |content: &str| match text(content, 16.0).appearance {
            DisplayListAppearance::Text { text, style, .. } => StyledTextRun {
                text,
                style: TextStyle {
                    text_color: style.text_color.clone(),
                    font_size: style.font_size,
                    font_family: style.font_family.clone(),
                    font_weight: style.font_weight,
                    font_style: style.font_style,
                    letter_spacing: 0.0,
                    line_height: style.line_height.clone(),
                    text_decoration: style.text_decoration,
                },
            },
            _ => unreachable!(),
        };

        let faded = || style(0.5);

        let mut kinds = Vec::new();
        // Checks that `base` draws the same as a copy of it, and not the same after each
        // of `changes`.
        let mut compared =
            |appearance: DisplayListAppearance,
             changes: &[(&str, &dyn Fn(&mut DisplayListEntry))]| {
                let base = entry(bounds, appearance);
                assert_eq!(is_same_drawing(&base, &base.clone()), Some(true), "{base:?}");
                for (what, change) in changes {
                    let mut other = base.clone();
                    change(&mut other);
                    assert_eq!(is_same_drawing(&base, &other), Some(false), "{what} of {base:?}");
                    assert_eq!(is_same_drawing(&other, &base), Some(false), "{what} of {base:?}");
                }
                kinds.push(base);
            };

        compared(
            DisplayListAppearance::Rect { rect: bounds, style: style(1.0) },
            &[("rect", set!(Rect, rect, wider)), ("style", set!(Rect, style, faded()))],
        );
        compared(
            DisplayListAppearance::RoundedRect {
                rect: bounds,
                corner_radius: [4.0; 4],
                corner_smoothing: 0.0,
                style: style(1.0),
            },
            &[
                ("rect", set!(RoundedRect, rect, wider)),
                ("radius", set!(RoundedRect, corner_radius, [4.0, 4.0, 4.0, 5.0])),
                ("smoothing", set!(RoundedRect, corner_smoothing, 0.6)),
                ("style", set!(RoundedRect, style, faded())),
            ],
        );
        compared(
            DisplayListAppearance::Text { area: bounds, text: "a".to_string(), style: style(1.0) },
            &[
                ("area", set!(Text, area, wider)),
                ("text", set!(Text, text, "b".to_string())),
                ("style", set!(Text, style, faded())),
            ],
        );
        compared(
            DisplayListAppearance::StyledText {
                area: bounds,
                text: vec![run("a")],
                style: style(1.0),
            },
            &[
                ("area", set!(StyledText, area, wider)),
                ("text", set!(StyledText, text, vec![run("b")])),
                ("style", set!(StyledText, style, faded())),
            ],
        );
        compared(
            DisplayListAppearance::Path {
                path: shape(50.0),
                stroke: shape(50.0),
                style: style(1.0),
            },
            &[
                ("size", resized),
                ("path", set!(Path, path, shape(60.0))),
                ("stroke", set!(Path, stroke, shape(60.0))),
                ("style", set!(Path, style, faded())),
            ],
        );
        compared(
            DisplayListAppearance::VectorRect {
                path: shape(50.0),
                stroke: shape(50.0),
                corner_radius: [4.0; 4],
                style: style(1.0),
            },
            &[
                ("size", resized),
                ("path", set!(VectorRect, path, shape(60.0))),
                ("stroke", set!(VectorRect, stroke, shape(60.0))),
                ("radius", set!(VectorRect, corner_radius, [4.0, 4.0, 4.0, 5.0])),
                ("style", set!(VectorRect, style, faded())),
            ],
        );
        compared(
            DisplayListAppearance::Arc {
                path: shape(50.0),
                stroke: shape(50.0),
                stroke_cap: StrokeCap::Square,
                start_angle_degrees: 0.0,
                sweep_angle_degrees: 270.0,
                inner_radius: 0.5,
                corner_radius: 4.0,
                style: style(1.0),
            },
            &[
                ("size", resized),
                ("path", set!(Arc, path, shape(60.0))),
                ("stroke", set!(Arc, stroke, shape(60.0))),
                ("cap", set!(Arc, stroke_cap, StrokeCap::Round)),
                ("start", set!(Arc, start_angle_degrees, 10.0)),
                ("sweep", set!(Arc, sweep_angle_degrees, 280.0)),
                ("inner radius", set!(Arc, inner_radius, 0.6)),
                ("corner radius", set!(Arc, corner_radius, 5.0)),
                ("style", set!(Arc, style, faded())),
            ],
        );
        compared(
            DisplayListAppearance::Image {
                name: ResourceToken::new(1, 1),
                width: 64,
                height: 64,
                fill: true,
                opacity: 1.0,
            },
            &[
                ("size", resized),
                ("name", set!(Image, name, ResourceToken::new(2, 1))),
                ("width", set!(Image, width, 65)),
                ("height", set!(Image, height, 65)),
                ("fill", set!(Image, fill, false)),
                ("opacity", set!(Image, opacity, 0.5)),
            ],
        );
        compared(
            DisplayListAppearance::ExternalImage {
                tag: "a".to_string(),
                rect: bounds,
                opacity: 1.0,
            },
            &[
                ("tag", set!(ExternalImage, tag, "b".to_string())),
                ("rect", set!(ExternalImage, rect, wider)),
                ("opacity", set!(ExternalImage, opacity, 0.5)),
            ],
        );
        let white = har_types::Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        compared(
            DisplayListAppearance::DebugOutline { rect: bounds, color: BLACK },
            &[
                ("rect", set!(DebugOutline, rect, wider)),
                ("color", set!(DebugOutline, color, white)),
            ],
        );

        // entries of two kinds are not compared, and an entry that does not draw is none
        // of them
        kinds.push(entry(bounds, DisplayListAppearance::PopTransform3D { level: 0 }));
        for (index, kind) in kinds.iter().enumerate() {
            for other in &kinds[index + 1..] {
                assert_eq!(is_same_drawing(kind, other), None, "{kind:?} and {other:?}");
                assert_eq!(is_same_drawing(other, kind), None, "{kind:?} and {other:?}");
            }
        }
        let pop = kinds.last().expect("the last one");
        assert_eq!(is_same_drawing(pop, pop), None);
    }

    #[test]
    fn the_damage_of_a_debug_outline_holds_the_width_of_the_outline() {
        let frame = |color: har_types::Color| {
            let rect = Rect::new(0.0, 0.0, 100.0, 50.0);
            moved(
                500.0,
                500.0,
                vec![entry(rect, DisplayListAppearance::DebugOutline { rect, color })],
            )
        };
        let white = har_types::Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        assert_eq!(DEBUG_OUTLINE_WIDTH, 10.0);
        assert_eq!(of(&frame(BLACK), &frame(white)), around(490, 490, 120, 70));
    }

    #[test]
    fn a_text_that_differs_off_the_screen_damages_the_whole_screen() {
        // The area of a text bounds it only while its lines fit the area. On the screen a
        // picture tells of a text that does not fit; of one whose area is off the screen
        // nothing does, and its lines can still reach into the screen.
        let frame = |content: &str| moved(3000.0, 0.0, vec![text(content, 16.0)]);
        assert_eq!(of(&frame("a"), &frame("a")), Damage::Nothing);
        assert_eq!(of(&frame("a"), &frame("b")), Damage::Whole(Reason::TextOverflow));
        // runs of text as well
        let frame = |content: &str| {
            let area = Rect::new(0.0, 0.0, 100.0, 20.0);
            let style = style(1.0);
            let text = match text(content, 16.0).appearance {
                DisplayListAppearance::Text { text, .. } => text,
                _ => unreachable!(),
            };
            let run = StyledTextRun {
                text,
                style: TextStyle {
                    text_color: style.text_color.clone(),
                    font_size: 16.0,
                    font_family: style.font_family.clone(),
                    font_weight: style.font_weight,
                    font_style: style.font_style,
                    letter_spacing: 0.0,
                    line_height: style.line_height.clone(),
                    text_decoration: style.text_decoration,
                },
            };
            let appearance = DisplayListAppearance::StyledText { area, text: vec![run], style };
            moved(3000.0, 0.0, vec![entry(area, appearance)])
        };
        assert_eq!(of(&frame("a"), &frame("a")), Damage::Nothing);
        assert_eq!(of(&frame("a"), &frame("b")), Damage::Whole(Reason::TextOverflow));
        // beside something that differs on the screen its rect is no bound either way, and
        // the picture's flag decides
        let frame = |content: &str, opacity: f32| {
            let mut entries = moved(3000.0, 0.0, vec![text(content, 16.0)]);
            entries.extend(moved(100.0, 100.0, vec![rect(0.0, 0.0, 10.0, 10.0, opacity)]));
            entries
        };
        assert!(matches!(of(&frame("a", 1.0), &frame("b", 0.5)), Damage::Rect(_)));
    }

    #[test]
    fn a_picture_with_the_same_hash_is_not_compared() {
        // The entries inside differ, but the hash says the picture draws the same: the
        // entries after it are still compared, at their place in both lists.
        let frame = |inside: f32, count: usize, after: f32| {
            let mut entries = picture(1, 10, vec![rect(0.0, 0.0, 10.0, 10.0, inside); count]);
            entries.extend(moved(300.0, 400.0, vec![rect(0.0, 0.0, 20.0, 30.0, after)]));
            entries
        };
        assert_eq!(of(&frame(1.0, 1, 1.0), &frame(0.5, 3, 1.0)), Damage::Nothing);
        assert_eq!(of(&frame(1.0, 1, 1.0), &frame(0.5, 3, 0.5)), around(300, 400, 20, 30));

        // another hash: the entries inside are compared
        let frame = |hash: u64, opacity: f32| {
            moved(50.0, 60.0, picture(1, hash, vec![rect(0.0, 0.0, 10.0, 10.0, opacity)]))
        };
        assert_eq!(of(&frame(10, 1.0), &frame(11, 0.5)), around(50, 60, 10, 10));
        assert_eq!(of(&frame(10, 1.0), &frame(11, 1.0)), Damage::Nothing);

        // a picture inside a picture that changed
        let frame = |outer: u64, opacity: f32| {
            let mut inside = vec![rect(0.0, 0.0, 10.0, 10.0, opacity)];
            inside.extend(picture(2, 20, vec![rect(0.0, 0.0, 500.0, 500.0, 1.0)]));
            inside.extend(moved(30.0, 0.0, vec![rect(0.0, 0.0, 10.0, 10.0, opacity)]));
            moved(50.0, 60.0, picture(1, outer, inside))
        };
        assert_eq!(of(&frame(10, 1.0), &frame(11, 0.5)), around(50, 60, 40, 10));
    }

    #[test]
    fn the_pictures_that_changed_are_named() {
        // picture 1 holds picture 2 and picture 3; picture 4 stands beside it
        let frame = |hashes: [u64; 4], opacity: f32| {
            let mut inside = picture(2, hashes[1], vec![rect(0.0, 0.0, 10.0, 10.0, opacity)]);
            inside.extend(picture(3, hashes[2], vec![rect(0.0, 0.0, 10.0, 10.0, 1.0)]));
            let mut entries = picture(1, hashes[0], inside);
            entries.extend(picture(4, hashes[3], vec![rect(0.0, 0.0, 10.0, 10.0, 1.0)]));
            entries
        };
        let changed = |before: &[DisplayListEntry], now: &[DisplayListEntry]| {
            let mut changed = vec![99];
            let to_screen = Some(Transform::make_scale(1.0, 1.0, 1.0));
            damage(before, now, to_screen, SCREEN, &|_| false, &mut changed);
            changed
        };
        let before = frame([10, 20, 30, 40], 1.0);
        assert!(changed(&before, &frame([10, 20, 30, 40], 1.0)).is_empty());
        // an entry of picture 2 differs: its hash and the hash of the picture around it
        assert_eq!(changed(&before, &frame([11, 21, 30, 40], 0.5)), [1, 2]);
        assert_eq!(changed(&before, &frame([10, 20, 30, 41], 1.0)), [4]);
    }

    #[test]
    fn another_structure_damages_the_whole_screen() {
        let base = || moved(100.0, 100.0, picture(1, 10, vec![rect(0.0, 0.0, 10.0, 10.0, 1.0)]));
        let whole = |reason: Reason, now: Vec<DisplayListEntry>| {
            assert_eq!(of(&base(), &now), Damage::Whole(reason));
            assert_eq!(of(&now, &base()), Damage::Whole(reason));
        };
        // an entry more, an entry less, no entry
        let mut longer = base();
        longer.push(rect(0.0, 0.0, 10.0, 10.0, 1.0));
        whole(Reason::OtherEntries, longer);
        whole(Reason::OtherEntries, vec![]);
        // another kind of entry in the place of one
        whole(Reason::OtherEntries, moved(100.0, 100.0, picture(1, 11, vec![text("a", 16.0)])));
        // another transform
        let unit = || vec![rect(0.0, 0.0, 10.0, 10.0, 1.0)];
        whole(Reason::OtherTransform, moved(101.0, 100.0, picture(1, 10, unit())));
        // another picture
        whole(Reason::OtherPicture, moved(100.0, 100.0, picture(2, 10, unit())));
        // a picture that is compared and ends as another
        let mut ends_as_another = moved(100.0, 100.0, picture(1, 11, unit()));
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        ends_as_another[3] = entry(none, DisplayListAppearance::EndPicture { id: 2 });
        whole(Reason::OtherPicture, ends_as_another);
        // a picture that does not end
        let mut open = base();
        open.truncate(3);
        assert_eq!(of(&open, &open), Damage::Whole(Reason::OtherPicture));
        // a rotated screen
        let rotated = damage(&base(), &base(), None, SCREEN, &|_| false, &mut Vec::new());
        assert_eq!(rotated, Damage::Whole(Reason::RotatedScreen));
    }

    #[test]
    fn a_clip_that_differs_damages_the_whole_screen() {
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let within = |clip_region: ClipRegion, opacity: f32| {
            vec![
                entry(none, DisplayListAppearance::PushClipRegion { clip_region, level: 0 }),
                rect(10.0, 10.0, 10.0, 10.0, opacity),
                entry(none, DisplayListAppearance::PopClipRegion { level: 0 }),
            ]
        };
        let other = Damage::Whole(Reason::OtherClip);
        let same = |a: &dyn Fn() -> ClipRegion, b: &dyn Fn() -> ClipRegion| {
            let found = of(&within(a(), 1.0), &within(b(), 1.0));
            assert!(found == Damage::Nothing || found == other, "{found:?}");
            found == Damage::Nothing
        };

        let clip = |width: f32, opacity: f32| ClipRegion::Rect {
            style: style(opacity),
            rect: Rect::new(0.0, 0.0, width, 50.0),
        };
        assert!(same(&|| clip(50.0, 1.0), &|| clip(50.0, 1.0)));
        assert!(!same(&|| clip(50.0, 1.0), &|| clip(60.0, 1.0)), "rect");
        // the style of a clip is not drawn
        assert!(same(&|| clip(50.0, 1.0), &|| clip(50.0, 0.5)));
        // what differs inside a clip is bounded by its own shape
        let found = of(&within(clip(50.0, 1.0), 1.0), &within(clip(50.0, 1.0), 0.5));
        assert_eq!(found, around(10, 10, 10, 10));

        let rounded = |corner_radius: [f32; 4], corner_smoothing: f32, width: f32| {
            let (rect, style) = (Rect::new(0.0, 0.0, width, 50.0), style(1.0));
            ClipRegion::RoundedRect { rect, corner_radius, corner_smoothing, style }
        };
        assert!(same(&|| rounded([4.0; 4], 0.0, 50.0), &|| rounded([4.0; 4], 0.0, 50.0)));
        assert!(!same(&|| rounded([4.0; 4], 0.0, 50.0), &|| rounded([4.0; 4], 0.0, 60.0)), "rect");
        let other_radius = || rounded([4.0, 4.0, 4.0, 5.0], 0.0, 50.0);
        assert!(!same(&|| rounded([4.0; 4], 0.0, 50.0), &other_radius), "radius");
        assert!(
            !same(&|| rounded([4.0; 4], 0.0, 50.0), &|| rounded([4.0; 4], 0.6, 50.0)),
            "smoothing"
        );

        let shape = |x: f32| lines(&[(0.0, 0.0), (x, 0.0), (0.0, 50.0)]);
        let by_path = |path: f32, stroke: f32| ClipRegion::Path {
            path: shape(path),
            stroke: shape(stroke),
            style: style(1.0),
        };
        assert!(same(&|| by_path(50.0, 50.0), &|| by_path(50.0, 50.0)));
        assert!(!same(&|| by_path(50.0, 50.0), &|| by_path(60.0, 50.0)), "path");
        assert!(!same(&|| by_path(50.0, 50.0), &|| by_path(50.0, 60.0)), "stroke");

        // another kind of clip in its place
        assert!(!same(&|| clip(50.0, 1.0), &|| rounded([0.0; 4], 0.0, 50.0)));
        assert!(!same(&|| rounded([0.0; 4], 0.0, 50.0), &|| by_path(50.0, 50.0)));
    }

    #[test]
    fn what_differs_inside_a_mask_layer_damages_the_whole_screen() {
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let masked = |width: f32, is_masked: bool, inside: f32, after: f32| {
            let mask_layer = MaskLayer { rect: Rect::new(0.0, 0.0, width, 50.0), is_masked };
            vec![
                entry(none, DisplayListAppearance::PushMaskLayer { mask_layer, level: 0 }),
                rect(10.0, 10.0, 10.0, 10.0, inside),
                entry(none, DisplayListAppearance::PopMaskLayer { level: 0 }),
                rect(100.0, 100.0, 10.0, 10.0, after),
            ]
        };
        let base = || masked(50.0, true, 1.0, 1.0);
        let whole = Damage::Whole(Reason::Mask);
        assert_eq!(of(&base(), &base()), Damage::Nothing);
        assert_eq!(of(&base(), &masked(60.0, true, 1.0, 1.0)), whole, "rect");
        assert_eq!(of(&base(), &masked(50.0, false, 1.0, 1.0)), whole, "the mask or the masked");
        // what differs inside a mask layer is not bounded by its own shape
        assert_eq!(of(&base(), &masked(50.0, true, 0.5, 1.0)), whole);
        // after the layer it is again
        assert_eq!(of(&base(), &masked(50.0, true, 1.0, 0.5)), around(100, 100, 10, 10));
    }

    #[test]
    fn an_external_image_the_renderer_draws_is_always_damaged() {
        let frame = || {
            let mut entries = moved(100.0, 100.0, vec![external("first")]);
            entries.extend(moved(
                700.0,
                100.0,
                picture(1, 10, moved(5.0, 5.0, vec![external("second")])),
            ));
            entries.push(rect(0.0, 0.0, 10.0, 10.0, 1.0));
            entries
        };
        let of = |is_drawn: &dyn Fn(&str) -> bool| {
            let to_screen = Some(Transform::make_scale(1.0, 1.0, 1.0));
            damage(&frame(), &frame(), to_screen, SCREEN, is_drawn, &mut Vec::new())
        };
        // on a display plane, or without a buffer: the frame draws nothing for it
        assert_eq!(of(&|_| false), Damage::Nothing);
        assert_eq!(of(&|tag| tag == "first"), around(100, 100, 320, 200));
        // inside a picture that is not compared
        assert_eq!(of(&|tag| tag == "second"), around(705, 105, 320, 200));
        assert_eq!(of(&|_| true), around(100, 100, 925, 205));
    }

    #[test]
    fn an_external_image_in_a_picture_that_is_not_compared_is_found_where_it_is() {
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let drawn = |frame: &dyn Fn() -> Vec<DisplayListEntry>| {
            let to_screen = Some(Transform::make_scale(1.0, 1.0, 1.0));
            damage(&frame(), &frame(), to_screen, SCREEN, &|_| true, &mut Vec::new())
        };
        // two images, each under a transform of its own
        let two = || {
            let mut inside = moved(100.0, 100.0, vec![external("first")]);
            inside.extend(moved(700.0, 100.0, vec![external("second")]));
            picture(1, 10, inside)
        };
        assert_eq!(drawn(&two), around(100, 100, 920, 200));
        // what the picture pushed is not left pushed: an entry after it is at its place
        let then = |opacity: f32| {
            let mut entries = picture(1, 10, {
                let mut inside = moved(100.0, 100.0, vec![external("first")]);
                inside.pop();
                inside
            });
            entries.push(rect(500.0, 500.0, 10.0, 10.0, opacity));
            entries
        };
        assert_eq!(of(&then(1.0), &then(0.5)), around(500, 500, 10, 10));

        // inside a mask layer an image is not bounded by its own shape; after the layer it is
        let mask = |inside: DisplayListEntry, after: DisplayListEntry| {
            let mask_layer = MaskLayer { rect: Rect::new(0.0, 0.0, 50.0, 50.0), is_masked: true };
            let entries = vec![
                entry(none, DisplayListAppearance::PushMaskLayer { mask_layer, level: 0 }),
                inside,
                entry(none, DisplayListAppearance::PopMaskLayer { level: 0 }),
                after,
            ];
            picture(1, 10, entries)
        };
        let unit = || rect(0.0, 0.0, 10.0, 10.0, 1.0);
        assert_eq!(drawn(&|| mask(external("first"), unit())), Damage::Whole(Reason::Mask));
        let at_the_corner = Damage::Rect(ScreenRect { x: 0, y: 0, width: 322, height: 202 });
        assert_eq!(drawn(&|| mask(unit(), external("first"))), at_the_corner);

        // under a perspective it cannot be bounded
        let tilted = || {
            let mut transform = Transform::make_translate(10.0, 10.0, 0.0);
            transform.m14 = 0.001;
            let entries = vec![
                entry(none, DisplayListAppearance::PushTransform3D { transform, level: 0 }),
                external("first"),
                entry(none, DisplayListAppearance::PopTransform3D { level: 0 }),
            ];
            picture(1, 10, entries)
        };
        assert_eq!(drawn(&tilted), Damage::Whole(Reason::Unbounded));
    }

    #[test]
    fn the_transforms_apply_from_the_entry_outwards_to_the_screen() {
        // a move inside a scale: the move is scaled too
        let frame = |opacity: f32| {
            let inside = moved(100.0, 200.0, vec![rect(5.0, 5.0, 50.0, 20.0, opacity)]);
            scaled(2.0, 0.0, 0.0, inside)
        };
        assert_eq!(of(&frame(1.0), &frame(0.5)), around(210, 410, 100, 40));

        // the scale of the screen is the outermost
        let frame = |opacity: f32| moved(100.0, 200.0, vec![rect(5.0, 5.0, 50.0, 20.0, opacity)]);
        let to_screen = Some(Transform::make_scale(2.0, 2.0, 1.0));
        let found =
            damage(&frame(1.0), &frame(0.5), to_screen, SCREEN, &|_| false, &mut Vec::new());
        assert_eq!(found, around(210, 410, 100, 40));

        // a shear: every corner of the rect counts
        let under = |change: &dyn Fn(&mut Transform), opacity: f32| {
            let mut transform = Transform::make_translate(100.0, 100.0, 0.0);
            change(&mut transform);
            let none = Rect::new(0.0, 0.0, 0.0, 0.0);
            vec![
                entry(none, DisplayListAppearance::PushTransform3D { transform, level: 0 }),
                rect(0.0, 0.0, 50.0, 20.0, opacity),
                entry(none, DisplayListAppearance::PopTransform3D { level: 0 }),
            ]
        };
        let of_under =
            |change: &dyn Fn(&mut Transform)| of(&under(change, 1.0), &under(change, 0.5));
        assert_eq!(of_under(&|_| {}), around(100, 100, 50, 20));
        assert_eq!(of_under(&|m| m.m21 = -1.0), around(80, 100, 70, 20));
        assert_eq!(of_under(&|m| m.m12 = 1.0), around(100, 100, 50, 70));
        // a perspective in any of its terms cannot be followed
        let unbounded = Damage::Whole(Reason::Unbounded);
        assert_eq!(of_under(&|m| m.m14 = 0.001), unbounded);
        assert_eq!(of_under(&|m| m.m24 = 0.001), unbounded);
        assert_eq!(of_under(&|m| m.m44 = 2.0), unbounded);
    }

    #[test]
    fn the_damage_is_cut_to_the_screen() {
        let frame = |opacity: f32| moved(1900.0, -5.0, vec![rect(0.0, 0.0, 50.0, 20.0, opacity)]);
        let cut = Damage::Rect(ScreenRect { x: 1898, y: 0, width: 22, height: 17 });
        assert_eq!(of(&frame(1.0), &frame(0.5)), cut);
        // over the left and the bottom edge
        let frame = |opacity: f32| moved(-5.0, 1070.0, vec![rect(0.0, 0.0, 50.0, 20.0, opacity)]);
        let cut = Damage::Rect(ScreenRect { x: 0, y: 1068, width: 47, height: 12 });
        assert_eq!(of(&frame(1.0), &frame(0.5)), cut);
        // between pixels: out to the whole pixels around it
        let frame = |opacity: f32| moved(100.5, 200.25, vec![rect(0.0, 0.0, 50.0, 20.0, opacity)]);
        let cut = Damage::Rect(ScreenRect { x: 98, y: 198, width: 55, height: 25 });
        assert_eq!(of(&frame(1.0), &frame(0.5)), cut);
        // off the screen: nothing of it is seen
        let frame = |opacity: f32| moved(3000.0, 0.0, vec![rect(0.0, 0.0, 50.0, 20.0, opacity)]);
        assert_eq!(of(&frame(1.0), &frame(0.5)), Damage::Nothing);
        // a transform that cannot be followed
        let frame = |opacity: f32| {
            let mut transform = Transform::make_translate(10.0, 10.0, 0.0);
            transform.m14 = 0.001;
            let none = Rect::new(0.0, 0.0, 0.0, 0.0);
            vec![
                entry(none, DisplayListAppearance::PushTransform3D { transform, level: 0 }),
                rect(0.0, 0.0, 50.0, 20.0, opacity),
                entry(none, DisplayListAppearance::PopTransform3D { level: 0 }),
            ]
        };
        assert_eq!(of(&frame(1.0), &frame(1.0)), Damage::Nothing);
        assert_eq!(of(&frame(1.0), &frame(0.5)), Damage::Whole(Reason::Unbounded));
    }
}
