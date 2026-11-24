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
//! A framebuffer that keeps the last frame needs only the pixels drawn that the new frame
//! changes. `damage` compares the display list of the last frame with the one of the new
//! frame, entry by entry, and returns the rect of the screen that covers every entry that
//! differs: where it was and where it is, with what its style draws around its shape.
//!
//! The comparison gives up, and the whole screen is drawn, whenever it cannot bound what
//! changed: the two lists have another structure (other entries, transforms, clips or
//! pictures), an entry that differs is inside a mask layer or under a transform with a
//! perspective, or there is no last frame. A rect that is too small leaves old pixels on
//! the screen, so every doubt ends in the whole screen.
//!
//! The idea is the one of Android's hardware renderer and of Flutter's partial repaint: the
//! damage of a frame, drawn into a buffer that still holds the frame before.

use display_list::{ClipRegion, DisplayListAppearance, DisplayListEntry};
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::style::{BoxShadow, StrokeAlign, StrokeWeight, Style};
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
/// screen is rotated, the whole screen is drawn). `is_drawn` tells of the tag of an external
/// image whether the renderer draws its buffer: such an image can show another buffer in
/// every frame, so it is always part of the damage.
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
    let mut walk = Walk { transforms: vec![Some(to_screen)], masks: 0, damaged: None };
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
        // Outside the screen (or not a number, which the frame then is drawn in full for).
        return if left.is_nan() || top.is_nan() || right.is_nan() || bottom.is_nan() {
            Damage::Whole(Reason::Unbounded)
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
    /// None for a transform that cannot be followed (a perspective).
    transforms: Vec<Option<Transform>>,
    /// The mask layers the walk is inside of.
    masks: usize,
    /// Left, top, right and bottom on the screen.
    damaged: Option<[f32; 4]>,
}

impl Walk {
    fn push(&mut self, transform: &Transform) {
        let outer = self.transforms.last().cloned().flatten();
        self.transforms.push(outer.map(|outer| transform.clone() * outer));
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
        let Some(to_screen) = self.transforms.last().and_then(Option::as_ref) else {
            return Err(Reason::Unbounded);
        };
        let Some(bounds) = ink(entry).and_then(|ink| bounds_on_screen(to_screen, &ink)) else {
            return Err(Reason::Unbounded);
        };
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

    /// Adds the external images among `entries`, the inside of a picture that is not
    /// compared, to the damage when the renderer draws their buffers, or tells why one of
    /// them cannot be bounded.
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

fn is_same_clip(a: &ClipRegion, b: &ClipRegion) -> bool {
    match (a, b) {
        (ClipRegion::Rect { style: a_style, rect: a_rect }, ClipRegion::Rect { style, rect }) => {
            a_rect == rect && is_same_style(a_style, style)
        }
        (
            ClipRegion::RoundedRect {
                rect: a_rect,
                corner_radius: a_radius,
                corner_smoothing: a_smoothing,
                style: a_style,
            },
            ClipRegion::RoundedRect { rect, corner_radius, corner_smoothing, style },
        ) => {
            a_rect == rect
                && a_radius == corner_radius
                && a_smoothing == corner_smoothing
                && is_same_style(a_style, style)
        }
        (
            ClipRegion::Path { path: a_path, stroke: a_stroke, style: a_style },
            ClipRegion::Path { path, stroke, style },
        ) => a_path == path && a_stroke == stroke && is_same_style(a_style, style),
        _ => false,
    }
}

/// Returns whether two entries that draw draw the same: Some(false) when they are of one
/// kind and differ, None when they are of different kinds or do not draw at all (the two
/// lists have another structure).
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
const DEBUG_OUTLINE_WIDTH: f32 = 10.0;

/// Returns the rect `entry` can draw into, in the coordinates of its node: its shape, and
/// what its style draws around the shape. None for an entry that does not draw.
fn ink(entry: &DisplayListEntry) -> Option<Rect> {
    use DisplayListAppearance as A;
    let size = Rect { x: 0.0, y: 0.0, width: entry.bounds.width, height: entry.bounds.height };
    Some(match &entry.appearance {
        A::Rect { rect, style } | A::RoundedRect { rect, style, .. } => {
            grown(rect, around_shape(style, 1.0))
        }
        // The joins of a stroked path reach further out than half its width.
        A::Path { style, .. } | A::VectorRect { style, .. } | A::Arc { style, .. } => {
            grown(&size, around_shape(style, 4.0))
        }
        A::Text { area, style, .. } => grown(area, around_text(style, style.font_size)),
        A::StyledText { area, text, style } => {
            let largest =
                text.iter().map(|run| run.style.font_size).fold(style.font_size, f32::max);
            grown(area, around_text(style, largest))
        }
        A::Image { .. } => entry.bounds,
        A::ExternalImage { rect, .. } => *rect,
        A::DebugOutline { rect, .. } => grown(rect, DEBUG_OUTLINE_WIDTH),
        _ => return None,
    })
}

fn grown(rect: &Rect, by: f32) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        width: rect.width + 2.0 * by,
        height: rect.height + 2.0 * by,
    }
}

/// Returns how far the stroke and the shadows of `style` reach beyond the shape they are
/// drawn for. `joins` is the factor a stroke's width is taken with.
fn around_shape(style: &Style, joins: f32) -> f32 {
    let weight = match style.stroke.stroke_weight {
        StrokeWeight::Uniform(weight) => weight,
        StrokeWeight::Individual { top, right, bottom, left } => {
            top.max(right).max(bottom).max(left)
        }
    };
    let stroke = match style.stroke.stroke_align {
        StrokeAlign::Inside => 0.0,
        _ if style.stroke.strokes.is_empty() => 0.0,
        _ => weight.abs() * joins,
    };
    let shadows = style.box_shadow.iter().map(|shadow| match shadow {
        BoxShadow::Outset(shadow) => {
            shadow.offset_x.abs().max(shadow.offset_y.abs())
                + shadow.spread_radius.abs()
                + 2.0 * shadow.blur_radius.abs()
        }
        BoxShadow::Inset(_) => 0.0,
    });
    shadows.fold(stroke, f32::max)
}

/// Returns how far a text of `font_size` drawn in `style` can reach beyond its area: glyphs
/// that hang over the edge of a line, its strokes and its shadow.
fn around_text(style: &Style, font_size: f32) -> f32 {
    let shadow = style.text_shadow.as_ref().map_or(0.0, |shadow| {
        shadow.offset_x.abs().max(shadow.offset_y.abs()) + 2.0 * shadow.blur_radius.abs()
    });
    font_size.abs() + around_shape(style, 1.0).max(shadow)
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
    use squoosh::drawable::style::{Background, ShadowStyle, Stroke};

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

    #[test]
    fn the_damage_holds_what_a_style_draws_around_the_shape() {
        let shadow = |blur_radius: f32, spread_radius: f32, offset: f32| ShadowStyle {
            blur_radius,
            spread_radius,
            color: har_types::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
            offset_x: offset,
            offset_y: -offset,
        };
        let with = |opacity: f32, change: &dyn Fn(&mut Style)| {
            let mut style = Style { opacity, ..Style::default() };
            change(&mut style);
            let rect = Rect::new(0.0, 0.0, 100.0, 50.0);
            let appearance = DisplayListAppearance::Rect { rect, style: Arc::new(style) };
            moved(500.0, 500.0, vec![entry(rect, appearance)])
        };
        let grows = |by: i32, change: &dyn Fn(&mut Style)| {
            let expected = around(500 - by, 500 - by, 100 + 2 * by, 50 + 2 * by);
            assert_eq!(of(&with(1.0, change), &with(0.5, change)), expected);
        };
        let stroke = |align: StrokeAlign, weight: StrokeWeight| Stroke {
            stroke_align: align,
            stroke_weight: weight,
            strokes: vec![Background::Solid(har_types::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 })],
        };
        grows(0, &|_| {});
        grows(26, &|s| s.box_shadow = vec![BoxShadow::Outset(shadow(10.0, 2.0, 4.0))]);
        grows(0, &|s| s.box_shadow = vec![BoxShadow::Inset(shadow(10.0, 2.0, 4.0))]);
        grows(6, &|s| s.stroke = stroke(StrokeAlign::Outside, StrokeWeight::Uniform(6.0)));
        grows(6, &|s| s.stroke = stroke(StrokeAlign::Center, StrokeWeight::Uniform(6.0)));
        grows(0, &|s| s.stroke = stroke(StrokeAlign::Inside, StrokeWeight::Uniform(6.0)));
        let sides = StrokeWeight::Individual { top: 1.0, right: 8.0, bottom: 2.0, left: 3.0 };
        grows(8, &|s| s.stroke = stroke(StrokeAlign::Outside, sides.clone()));
        // a stroke weight without a stroke draws nothing
        grows(0, &|s| s.stroke.stroke_weight = StrokeWeight::Uniform(6.0));

        // a text: its font size around its area
        let frame = |content: &str| moved(500.0, 500.0, vec![text(content, 16.0)]);
        assert_eq!(of(&frame("a"), &frame("b")), around(484, 484, 132, 52));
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
        // a picture that does not end
        let mut open = base();
        open.truncate(3);
        assert_eq!(of(&open, &open), Damage::Whole(Reason::OtherPicture));
        // a rotated screen
        let rotated = damage(&base(), &base(), None, SCREEN, &|_| false, &mut Vec::new());
        assert_eq!(rotated, Damage::Whole(Reason::RotatedScreen));
    }

    #[test]
    fn a_clip_or_a_mask_that_differs_damages_the_whole_screen() {
        let none = Rect::new(0.0, 0.0, 0.0, 0.0);
        let clipped = |width: f32, opacity: f32| {
            let clip_region =
                ClipRegion::Rect { style: style(1.0), rect: Rect::new(0.0, 0.0, width, 50.0) };
            vec![
                entry(none, DisplayListAppearance::PushClipRegion { clip_region, level: 0 }),
                rect(10.0, 10.0, 10.0, 10.0, opacity),
                entry(none, DisplayListAppearance::PopClipRegion { level: 0 }),
            ]
        };
        assert_eq!(of(&clipped(50.0, 1.0), &clipped(50.0, 1.0)), Damage::Nothing);
        assert_eq!(of(&clipped(50.0, 1.0), &clipped(50.0, 0.5)), around(10, 10, 10, 10));
        assert_eq!(of(&clipped(50.0, 1.0), &clipped(60.0, 1.0)), Damage::Whole(Reason::OtherClip));

        let masked = |width: f32, opacity: f32| {
            let mask_layer = MaskLayer { rect: Rect::new(0.0, 0.0, width, 50.0), is_masked: true };
            vec![
                entry(none, DisplayListAppearance::PushMaskLayer { mask_layer, level: 0 }),
                rect(10.0, 10.0, 10.0, 10.0, opacity),
                entry(none, DisplayListAppearance::PopMaskLayer { level: 0 }),
                rect(100.0, 100.0, 10.0, 10.0, opacity),
            ]
        };
        assert_eq!(of(&masked(50.0, 1.0), &masked(50.0, 1.0)), Damage::Nothing);
        assert_eq!(of(&masked(50.0, 1.0), &masked(60.0, 1.0)), Damage::Whole(Reason::Mask));
        // what differs inside a mask layer is not bounded by its own shape
        assert_eq!(of(&masked(50.0, 1.0), &masked(50.0, 0.5)), Damage::Whole(Reason::Mask));
    }

    #[test]
    fn an_external_image_the_renderer_draws_is_always_damaged() {
        let frame = || {
            let mut entries = moved(100.0, 100.0, vec![external("camera")]);
            entries.extend(moved(
                700.0,
                100.0,
                picture(1, 10, moved(5.0, 5.0, vec![external("game")])),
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
        assert_eq!(of(&|tag| tag == "camera"), around(100, 100, 320, 200));
        // inside a picture that is not compared
        assert_eq!(of(&|tag| tag == "game"), around(705, 105, 320, 200));
        assert_eq!(of(&|_| true), around(100, 100, 925, 205));
    }

    #[test]
    fn the_damage_is_cut_to_the_screen() {
        let frame = |opacity: f32| moved(1900.0, -5.0, vec![rect(0.0, 0.0, 50.0, 20.0, opacity)]);
        let cut = Damage::Rect(ScreenRect { x: 1898, y: 0, width: 22, height: 17 });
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
