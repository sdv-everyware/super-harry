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

//! The pictures a frame is made of, kept from frame to frame.
//!
//! harry wraps every subtree it draws as a unit (a child of the root, a list row) in
//! `BeginPicture { id }` .. `EndPicture { id, content_hash }` (display_list). The renderer
//! records such a subtree into an Impeller display list of its own and keeps it under its id.
//! A later frame whose end marker has the same hash draws the kept display list in place of
//! the entries, so the text is not shaped and the paths are not built again. A picture whose
//! hash changed is recorded again, an id that a frame does not mention is dropped. The idea is
//! Flutter's: a layer tree whose picture layers are recorded again only when their content
//! changed.
//!
//! Nothing in this file draws. `PictureCache` and `PictureWalk` tell the renderer what to do
//! with each entry, so that the decisions can be tested without a GL context.

use display_list::{DisplayListAppearance, DisplayListEntry};
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::style::{BoxShadow, StrokeWeight, Style};
use squoosh::drawable::transform::Transform;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// A picture id in the frame being drawn.
#[derive(Clone, Copy, PartialEq)]
enum FramePicture {
    /// Its start marker was seen, its end marker not yet.
    Open,
    /// It ends properly, with this content hash on its end marker.
    Closed(u64),
    /// Two pictures have the id. Neither can be kept under it.
    Repeated,
}

/// The kept pictures, by the id of their subtree. `T` is what the renderer recorded.
pub struct PictureCache<T> {
    /// A recording and the hash of the content it was made from.
    pictures: HashMap<u32, (u64, T)>,
    /// The pictures of the frame being drawn.
    frame: HashMap<u32, FramePicture>,
    /// The kept pictures that the frame being drawn has with another content.
    changed: HashSet<u32>,
}

impl<T> Default for PictureCache<T> {
    fn default() -> Self {
        Self { pictures: HashMap::new(), frame: HashMap::new(), changed: HashSet::new() }
    }
}

impl<T> PictureCache<T> {
    /// Starts the frame that draws `display_list`.
    ///
    /// The hash of a picture is on its end marker, so the hashes are collected here, before
    /// the first entry is drawn. A picture counts only when its markers pair up, nested like
    /// brackets, and its id is used once. Anything else is drawn as plain entries. Kept
    /// pictures whose content changed are dropped. One that the frame does not mention is
    /// dropped unless `keep_unseen` says to keep it: a page that left the screen comes back,
    /// and what was made for it (a texture) is then there at once.
    pub fn begin_frame(
        &mut self,
        display_list: &[DisplayListEntry],
        keep_unseen: impl Fn(&T) -> bool,
    ) {
        self.frame.clear();
        self.changed.clear();
        let mut open = Vec::new();
        for entry in display_list {
            match &entry.appearance {
                DisplayListAppearance::BeginPicture { id } => {
                    open.push(*id);
                    match self.frame.entry(*id) {
                        Entry::Vacant(picture) => {
                            picture.insert(FramePicture::Open);
                        }
                        Entry::Occupied(mut picture) => {
                            picture.insert(FramePicture::Repeated);
                        }
                    }
                }
                DisplayListAppearance::EndPicture { id, content_hash }
                    if open.last() == Some(id) =>
                {
                    open.pop();
                    if let Some(picture) = self.frame.get_mut(id) {
                        if *picture == FramePicture::Open {
                            *picture = FramePicture::Closed(*content_hash);
                        }
                    }
                }
                _ => {}
            }
        }
        let (frame, changed) = (&self.frame, &mut self.changed);
        self.pictures.retain(|id, (hash, picture)| match frame.get(id) {
            Some(FramePicture::Closed(content_hash)) if content_hash == hash => true,
            None => keep_unseen(picture),
            Some(_) => {
                changed.insert(*id);
                false
            }
        });
    }

    /// Whether the picture `id` was kept with another content than the frame being drawn
    /// has for it. Not so for a picture that is new to the cache.
    pub fn changed(&self, id: u32) -> bool {
        self.changed.contains(&id)
    }

    /// The content hash of the picture `id` in the frame being drawn.
    fn content_hash(&self, id: u32) -> Option<u64> {
        match self.frame.get(&id) {
            Some(FramePicture::Closed(content_hash)) => Some(*content_hash),
            _ => None,
        }
    }

    /// The picture `id` as kept. `begin_frame` left only what the frame draws the same.
    pub fn get(&self, id: u32) -> Option<&T> {
        self.pictures.get(&id).map(|(_, picture)| picture)
    }

    /// Keeps `picture`, recorded from the entries of the picture `id` with `content_hash`.
    pub fn insert(&mut self, id: u32, content_hash: u64, picture: T) -> &T {
        &self.pictures.entry(id).insert_entry((content_hash, picture)).into_mut().1
    }

    /// Drops the picture `id`: what was recorded for it is right for one frame only.
    pub fn remove(&mut self, id: u32) {
        self.pictures.remove(&id);
    }

    /// Drops every picture: the renderer lost or replaced something they were recorded with.
    pub fn clear(&mut self) {
        self.pictures.clear();
    }

    /// How many pictures are kept.
    fn len(&self) -> usize {
        self.pictures.len()
    }

    /// The kept pictures.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.pictures.values().map(|(_, picture)| picture)
    }
}

/// A kept picture is drawn into a texture, a raster, when it was drawn from the cache this
/// many frames in a row: it is then likely to be drawn again, and a texture is one draw call
/// where the recording is all of its shapes and texts once more. A picture that changes every
/// frame never gets there and costs no texture.
pub const RASTER_AFTER_HITS: u32 = 2;

/// The memory all rasters together may take, at four bytes a pixel. A picture that does not
/// fit is drawn from its recording.
pub const RASTER_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// The budget in force: `RASTER_BUDGET_BYTES`, or what HAR_RASTER_BUDGET_MB says, to find on
/// a device what a screen needs.
pub fn raster_budget() -> usize {
    static BUDGET: OnceLock<usize> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        std::env::var("HAR_RASTER_BUDGET_MB")
            .ok()
            .and_then(|megabytes| megabytes.parse::<usize>().ok())
            .map_or(RASTER_BUDGET_BYTES, |megabytes| megabytes * 1024 * 1024)
    })
}

/// The longest side of a raster, in pixels: what every GLES 3 device has as a texture.
const RASTER_MAX_SIDE: u32 = 4096;

/// The largest raster, in screens: a strip of pages that slides as one picture is some
/// screens wide. Larger pictures are drawn from their recording.
const RASTER_MAX_SCREENS: usize = 4;

/// Pixels around what the entries say they draw: antialiasing, and glyphs that reach out of
/// their line a little.
const RASTER_MARGIN: f32 = 2.0;

/// Whether rasters are made at all. HAR_RASTER_CACHE=0 turns them off, to compare a frame
/// with and without them on a device.
pub fn raster_cache_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| !std::env::var("HAR_RASTER_CACHE").is_ok_and(|v| v == "0"))
}

/// The scale and the move of `m` (x scale, y scale, x, y), when it is nothing more than a
/// positive scale and a move. Transforms take row vectors: a point goes to `p * m`. A raster
/// is made for such a transform only: under a rotation, a skew, a flip or a perspective its
/// pixels would not be the pixels of the screen.
pub fn scale_and_move(m: &Transform) -> Option<(f32, f32, f32, f32)> {
    const EPSILON: f32 = 1e-4;
    let plain = m.m12.abs() < EPSILON
        && m.m21.abs() < EPSILON
        && m.m14.abs() < EPSILON
        && m.m24.abs() < EPSILON
        && (m.m44 - 1.0).abs() < EPSILON
        && m.m11 > EPSILON
        && m.m22 > EPSILON;
    plain.then_some((m.m11, m.m22, m.m41, m.m42))
}

/// How far outside its shape a style draws: its outer shadows, the shadow of its text and
/// its stroke, which may lie outside the edge.
fn ink_outset(style: &Style) -> f32 {
    let shadows = style.box_shadow.iter().filter_map(|shadow| match shadow {
        BoxShadow::Outset(s) => {
            Some(s.offset_x.abs().max(s.offset_y.abs()) + s.spread_radius.max(0.0) + 2.0 * s.blur_radius)
        }
        BoxShadow::Inset(_) => None,
    });
    let text_shadow = style
        .text_shadow
        .as_ref()
        .map(|s| s.offset_x.abs().max(s.offset_y.abs()) + 2.0 * s.blur_radius);
    let stroke = match style.stroke.stroke_weight {
        StrokeWeight::Uniform(weight) => weight,
        StrokeWeight::Individual { top, right, bottom, left } => top.max(right).max(bottom).max(left),
    };
    shadows.chain(text_shadow).fold(stroke.max(0.0), f32::max)
}

/// The rect that holds everything the entries of a picture draw, in the coordinates of the
/// picture: what a raster of it has to cover. `entries` are the entries between the markers
/// of the picture. None when no raster can stand for the picture:
/// - an external image is in it, which changes without the display list;
/// - a transform in it has a perspective, so that no rect on the plane holds what it draws;
/// - it draws nothing.
pub fn raster_bounds(entries: &[DisplayListEntry], live_images: &HashSet<String>) -> Option<Rect> {
    // The transforms of the open nodes, each with the ones around it applied.
    let mut transforms = vec![Transform::identity()];
    // left, top, right, bottom
    let mut ink: Option<(f32, f32, f32, f32)> = None;
    for entry in entries {
        let own = Rect::new(0.0, 0.0, entry.bounds.width, entry.bounds.height);
        let (rect, outset) = match &entry.appearance {
            DisplayListAppearance::PushTransform3D { transform, .. } => {
                let outer = transforms.last()?;
                let m = transform.clone() * outer.clone();
                const EPSILON: f32 = 1e-4;
                if m.m14.abs() > EPSILON || m.m24.abs() > EPSILON || (m.m44 - 1.0).abs() > EPSILON {
                    return None;
                }
                transforms.push(m);
                continue;
            }
            DisplayListAppearance::PopTransform3D { .. } => {
                if transforms.len() > 1 {
                    transforms.pop();
                }
                continue;
            }
            DisplayListAppearance::ExternalImage { .. } => return None,
            // The pixels change in place: a raster would keep showing old ones.
            DisplayListAppearance::Image { name, .. } if live_images.contains(&name.to_image_key()) => {
                return None
            }
            DisplayListAppearance::Rect { rect, style }
            | DisplayListAppearance::RoundedRect { rect, style, .. } => (*rect, ink_outset(style)),
            DisplayListAppearance::Text { area, style, .. }
            | DisplayListAppearance::StyledText { area, style, .. } => (*area, ink_outset(style)),
            DisplayListAppearance::Path { style, .. }
            | DisplayListAppearance::VectorRect { style, .. }
            | DisplayListAppearance::Arc { style, .. } => (own, ink_outset(style)),
            DisplayListAppearance::Image { .. } => (own, 0.0),
            DisplayListAppearance::PushMaskLayer { mask_layer, .. } => (mask_layer.rect, 0.0),
            // The stroke of the outline is 10 wide, half of it outside.
            DisplayListAppearance::DebugOutline { rect, .. } => (*rect, 5.0),
            DisplayListAppearance::PushClipRegion { .. }
            | DisplayListAppearance::PopClipRegion { .. }
            | DisplayListAppearance::PopMaskLayer { .. }
            | DisplayListAppearance::BeginPicture { .. }
            | DisplayListAppearance::EndPicture { .. } => continue,
        };
        let m = transforms.last()?;
        let outset = outset + RASTER_MARGIN;
        // The shape and the node's own box: a shape may be given smaller than it is drawn.
        for rect in [rect, own] {
            let (left, top) = (rect.x - outset, rect.y - outset);
            let (right, bottom) = (rect.x + rect.width + outset, rect.y + rect.height + outset);
            for (x, y) in [(left, top), (right, top), (left, bottom), (right, bottom)] {
                let (x, y) = (x * m.m11 + y * m.m21 + m.m41, x * m.m12 + y * m.m22 + m.m42);
                let (l, t, r, b) = ink.unwrap_or((x, y, x, y));
                ink = Some((l.min(x), t.min(y), r.max(x), b.max(y)));
            }
        }
    }
    let (left, top, right, bottom) = ink?;
    let all_finite = [left, top, right, bottom].iter().all(|v| v.is_finite());
    all_finite.then(|| Rect::new(left.floor(), top.floor(), (right - left).ceil() + 1.0, (bottom - top).ceil() + 1.0))
}

/// The size in pixels of the raster of a picture with `bounds`, drawn at `scale` (x, y) on a
/// screen of `screen` pixels, when `used` of `budget` bytes of rasters are kept already. None
/// when the picture gets no raster: it is empty, larger than four screens or than a texture
/// may be, or over the budget.
pub fn raster_size(
    bounds: &Rect,
    scale: (f32, f32),
    screen: (u32, u32),
    used: usize,
    budget: usize,
) -> Option<(u32, u32)> {
    let width = (bounds.width * scale.0).ceil();
    let height = (bounds.height * scale.1).ceil();
    if !(width >= 1.0 && height >= 1.0) || width > RASTER_MAX_SIDE as f32 || height > RASTER_MAX_SIDE as f32 {
        return None;
    }
    let (width, height) = (width as u32, height as u32);
    let pixels = width as usize * height as usize;
    let largest = RASTER_MAX_SCREENS * screen.0 as usize * screen.1 as usize;
    (pixels <= largest && used + raster_bytes(width, height) <= budget)
        .then_some((width, height))
}

/// Whether a picture with `bounds` shows on a screen of `screen` pixels under `device` (x
/// scale, y scale, x, y). A picture that waits beside the screen, a sheet that is closed or
/// a keyboard that is down, gets no raster: it would take the memory of the ones that show.
pub fn on_screen(bounds: &Rect, device: (f32, f32, f32, f32), screen: (u32, u32)) -> bool {
    let (scale_x, scale_y, move_x, move_y) = device;
    let (left, top) = (bounds.x * scale_x + move_x, bounds.y * scale_y + move_y);
    let (right, bottom) = (left + bounds.width * scale_x, top + bounds.height * scale_y);
    right > 0.0 && bottom > 0.0 && left < screen.0 as f32 && top < screen.1 as f32
}

/// The memory of a raster of `width` by `height` pixels.
pub fn raster_bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

/// Where the raster of a picture is drawn, in the coordinates of the picture: at `bounds`,
/// moved by less than a pixel so that its pixels fall on the pixels of the screen, and as
/// large as its `size` in pixels is under `device` (x scale, y scale, x, y: the picture's
/// coordinates to the screen's). A texture drawn between pixels is blurred, text most of all.
pub fn raster_dst(bounds: &Rect, size: (u32, u32), device: (f32, f32, f32, f32)) -> Rect {
    let (scale_x, scale_y, move_x, move_y) = device;
    let on_pixel = |at: f32, scale: f32, moved: f32| ((at * scale + moved).round() - moved) / scale;
    Rect::new(
        on_pixel(bounds.x, scale_x, move_x),
        on_pixel(bounds.y, scale_y, move_y),
        size.0 as f32 / scale_x,
        size.1 as f32 / scale_y,
    )
}

/// What a frame did with its pictures (`PictureWalk::stats`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// Pictures kept for the next frame.
    pub kept: usize,
    /// Pictures drawn from the cache.
    pub hits: u32,
    /// Pictures recorded (new or changed).
    pub records: u32,
}

/// The frames a statistics line is made of.
const STATS_FRAMES: u32 = 60;

/// The picture statistics of the frames since the last line.
#[derive(Default)]
struct StatsSum {
    frames: u32,
    hits: u32,
    records: u32,
}

impl StatsSum {
    /// Adds a frame. Returns the line to log when `STATS_FRAMES` frames have come together.
    fn add(&mut self, stats: FrameStats) -> Option<String> {
        self.frames += 1;
        self.hits += stats.hits;
        self.records += stats.records;
        if self.frames < STATS_FRAMES {
            return None;
        }
        let line = format!(
            "pictures over {STATS_FRAMES} frames: {} drawn from the cache, {} recorded, {} kept",
            self.hits, self.records, stats.kept
        );
        *self = Self::default();
        Some(line)
    }
}

/// Whether the environment asks for picture statistics (HAR_PICTURE_STATS=1).
fn picture_stats_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("HAR_PICTURE_STATS").is_ok_and(|v| v == "1"))
}

/// HAR_PICTURE_STATS=1: logs a line every 60 frames that says how many pictures were drawn
/// from the cache and how many were recorded, for measuring on a device.
pub fn log_frame_stats(stats: FrameStats) {
    log::trace!("pictures: {stats:?}");
    if !picture_stats_enabled() {
        return;
    }
    static SUM: Mutex<StatsSum> = Mutex::new(StatsSum { frames: 0, hits: 0, records: 0 });
    if let Some(line) = SUM.lock().ok().and_then(|mut sum| sum.add(stats)) {
        log::info!("{line}");
    }
}

/// How a frame drew a kept picture: from its raster, or from its recording and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptDraw {
    /// From its raster.
    Raster,
    /// Rasters are off, or the picture can have none (`raster_bounds`).
    NoBounds,
    /// The picture is under a rotation, a skew, a flip or a perspective.
    Transform,
    /// It was not drawn from the cache often enough yet (`RASTER_AFTER_HITS`).
    Young,
    /// It does not show on the screen.
    OffScreen,
    /// It is too large, or the budget is used up (`raster_size`).
    NoRoom,
    /// The raster could not be made.
    Failed,
}

impl KeptDraw {
    /// Whether the picture is left out: nothing of it shows on the screen. Not so while a
    /// picture around it is being recorded: that recording is kept and drawn wherever the
    /// outer picture moves, and what was beside the screen while a sheet came in would be
    /// missing in it for as long as the sheet stands.
    pub fn leaves_out(self, recording: bool) -> bool {
        self == KeptDraw::OffScreen && !recording
    }
}

/// The names of `KeptDraw` in a statistics line, in the order of the enum.
const KEPT_DRAW_NAMES: [&str; 7] =
    ["raster", "no bounds", "transform", "young", "off screen", "no room", "failed"];

/// The entries a frame drew one by one, and the ones it drew again from a recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntriesDrawn {
    /// Entries outside every picture.
    pub outside: u32,
    /// Entries of pictures the frame recorded.
    pub recorded: u32,
    /// Entries of kept pictures that the frame drew from their recording, not from a raster.
    pub replayed: u32,
    /// The entries drawn one by one (`outside` and `recorded`) by kind, see `ENTRY_KINDS`.
    pub kinds: [u32; 7],
}

/// The kinds of entries in `EntriesDrawn::kinds`.
const ENTRY_KINDS: [&str; 7] = ["transforms", "clips", "masks", "rects", "texts", "paths", "images"];

/// The index of `appearance` in `ENTRY_KINDS`. None for a picture marker.
pub fn entry_kind(appearance: &DisplayListAppearance) -> Option<usize> {
    use DisplayListAppearance as A;
    Some(match appearance {
        A::PushTransform3D { .. } | A::PopTransform3D { .. } => 0,
        A::PushClipRegion { .. } | A::PopClipRegion { .. } => 1,
        A::PushMaskLayer { .. } | A::PopMaskLayer { .. } => 2,
        A::Rect { .. } | A::RoundedRect { .. } | A::DebugOutline { .. } => 3,
        A::Text { .. } | A::StyledText { .. } => 4,
        A::Path { .. } | A::VectorRect { .. } | A::Arc { .. } => 5,
        A::Image { .. } | A::ExternalImage { .. } => 6,
        A::BeginPicture { .. } | A::EndPicture { .. } => return None,
    })
}

/// HAR_PICTURE_STATS=1: logs a line every 60 frames that says how many rasters are kept,
/// what memory they take, how the kept pictures of those frames were drawn, and how many
/// entries a frame drew one by one.
pub fn log_raster_stats(rasters: usize, bytes: usize, draws: &[KeptDraw], entries: EntriesDrawn) {
    if !picture_stats_enabled() {
        return;
    }
    static SUM: Mutex<(u32, [u32; 7], [u32; 3], [u32; 7])> =
        Mutex::new((0, [0; 7], [0; 3], [0; 7]));
    let Ok(mut sum) = SUM.lock() else { return };
    sum.0 += 1;
    for draw in draws {
        sum.1[*draw as usize] += 1;
    }
    sum.2[0] += entries.outside;
    sum.2[1] += entries.recorded;
    sum.2[2] += entries.replayed;
    for (total, kind) in sum.3.iter_mut().zip(entries.kinds) {
        *total += kind;
    }
    if sum.0 >= STATS_FRAMES {
        let drawn = KEPT_DRAW_NAMES
            .iter()
            .zip(sum.1)
            .filter(|(_, count)| *count > 0)
            .map(|(name, count)| format!("{name} {count}"))
            .collect::<Vec<_>>()
            .join(", ");
        let kinds = ENTRY_KINDS
            .iter()
            .zip(sum.3)
            .map(|(name, count)| format!("{name} {}", count / STATS_FRAMES))
            .collect::<Vec<_>>()
            .join(", ");
        log::info!(
            "rasters: {rasters} kept, {:.1} MiB; kept pictures drawn over {STATS_FRAMES} frames: {drawn}; entries drawn a frame: {} outside pictures, {} recorded ({kinds}), {} from recordings",
            bytes as f64 / (1024.0 * 1024.0),
            sum.2[0] / STATS_FRAMES,
            sum.2[1] / STATS_FRAMES,
            sum.2[2] / STATS_FRAMES
        );
        *sum = (0, [0; 7], [0; 3], [0; 7]);
    }
}

/// HAR_PICTURE_STATS=1: logs, once for each picture and reason, a kept picture that is drawn
/// from its recording and not from a raster, with its size.
pub fn log_no_raster(id: u32, why: KeptDraw, bounds: Option<&Rect>, scale: (f32, f32)) {
    if !picture_stats_enabled() || matches!(why, KeptDraw::Raster | KeptDraw::Young) {
        return;
    }
    static SEEN: Mutex<Vec<(u32, KeptDraw)>> = Mutex::new(Vec::new());
    let Ok(mut seen) = SEEN.lock() else { return };
    if seen.contains(&(id, why)) || seen.len() >= 64 {
        return;
    }
    seen.push((id, why));
    match bounds {
        Some(bounds) => log::info!(
            "picture {id} gets no raster ({why:?}): {:.0} x {:.0} at {:.0}, {:.0}, scale {:.2} x {:.2}",
            bounds.width,
            bounds.height,
            bounds.x,
            bounds.y,
            scale.0,
            scale.1
        ),
        None => log::info!("picture {id} gets no raster ({why:?})"),
    }
}

/// HAR_PICTURE_STATS=1: the time a frame spent in the parts of `render`, in the order of
/// `RENDER_PARTS`, logged as averages every 60 frames. `rasters_made` counts the rasters the
/// frame made; their time is part of the build.
pub fn log_render_times(parts: [std::time::Duration; 8], rasters_made: u32, texts_laid_out: u64) {
    if !picture_stats_enabled() {
        return;
    }
    static SUM: Mutex<(u32, [std::time::Duration; 8], u32, u64)> =
        Mutex::new((0, [std::time::Duration::ZERO; 8], 0, 0));
    let Ok(mut sum) = SUM.lock() else { return };
    sum.0 += 1;
    for (total, part) in sum.1.iter_mut().zip(parts) {
        *total += part;
    }
    sum.2 += rasters_made;
    sum.3 += texts_laid_out;
    if sum.0 >= STATS_FRAMES {
        let times = RENDER_PARTS
            .iter()
            .zip(sum.1)
            .map(|(name, time)| {
                format!("{name} {:.1}", time.as_secs_f64() * 1000.0 / STATS_FRAMES as f64)
            })
            .collect::<Vec<_>>()
            .join(", ");
        log::info!(
            "render ms a frame over {STATS_FRAMES} frames: {times}; rasters made: {}, texts laid out: {}",
            sum.2,
            sum.3
        );
        *sum = (0, [std::time::Duration::ZERO; 8], 0, 0);
    }
}

/// The parts of `render` that `log_render_times` reports: building the display list of the
/// frame from the entries, of which finding the pictures of the frame, making rasters, texts
/// and ending the recordings of pictures; drawing it, of which making Impeller's list; and
/// the swap.
const RENDER_PARTS: [&str; 8] =
    ["build", "of it scan", "rasters", "texts", "recordings", "draw", "of it list", "swap"];

/// Which rasters to give up so that a new one of `need` bytes fits `budget`. `kept` are the
/// rasters there are, each with its bytes and the frame that drew it last; `frame` is the
/// frame being drawn. The ones not drawn for the longest time go first, and none that this
/// frame drew. Returns their indices in `kept`, or None when the new raster does not fit
/// even then.
pub fn rasters_to_give_up(
    kept: &[(usize, u64)],
    need: usize,
    budget: usize,
    frame: u64,
) -> Option<Vec<usize>> {
    let mut used: usize = kept.iter().map(|(bytes, _)| bytes).sum();
    let mut oldest: Vec<usize> =
        (0..kept.len()).filter(|index| kept[*index].1 < frame).collect();
    oldest.sort_by_key(|index| kept[*index].1);
    let mut give_up = Vec::new();
    for index in oldest {
        if used + need <= budget {
            break;
        }
        used -= kept[index].0;
        give_up.push(index);
    }
    (used + need <= budget).then_some(give_up)
}

/// HAR_PICTURE_STATS=1: counts a picture that a frame recorded or drew again from its
/// recording (`how` says which), with the number of its entries, and logs every 60 frames the
/// pictures that cost most this way. `frame_done` ends a frame.
pub fn count_drawn_picture(id: u32, how: &'static str, entries: usize) {
    if !picture_stats_enabled() {
        return;
    }
    let Ok(mut drawn) = drawn_pictures().lock() else { return };
    let picture = drawn.1.entry((id, how)).or_insert((0, 0));
    picture.0 += 1;
    picture.1 = entries as u32;
}

/// See `count_drawn_picture`.
pub fn drawn_pictures_frame_done() {
    if !picture_stats_enabled() {
        return;
    }
    let Ok(mut drawn) = drawn_pictures().lock() else { return };
    drawn.0 += 1;
    if drawn.0 < STATS_FRAMES {
        return;
    }
    let mut pictures: Vec<_> = drawn.1.drain().collect();
    pictures.sort_by_key(|(_, (frames, entries))| std::cmp::Reverse(frames * entries));
    let most = pictures
        .iter()
        .take(10)
        .map(|((id, how), (frames, entries))| {
            format!("{id} {how} in {frames} frames with {entries} entries")
        })
        .collect::<Vec<_>>()
        .join("; ");
    log::info!("pictures drawn entry by entry over {STATS_FRAMES} frames: {most}");
    drawn.0 = 0;
}

type DrawnPictures = (u32, std::collections::HashMap<(u32, &'static str), (u32, u32)>);

fn drawn_pictures() -> &'static Mutex<DrawnPictures> {
    static DRAWN: OnceLock<Mutex<DrawnPictures>> = OnceLock::new();
    DRAWN.get_or_init(|| Mutex::new((0, std::collections::HashMap::new())))
}

/// What the renderer does with one entry of the display list.
#[derive(Debug, PartialEq)]
pub enum PictureStep<'a, T> {
    /// Draw the entry, into the recording of the innermost picture being recorded if any.
    Draw,
    /// Nothing to do: an entry of a picture drawn from the cache, or a picture marker.
    Skip,
    /// The start of a kept picture: draw it. Its entries are skipped.
    DrawKept(&'a T),
    /// The start of a picture to record: the entries up to its `EndRecording` are drawn into a
    /// recording of their own.
    BeginRecording,
    /// The end of the picture being recorded: keep the recording (`PictureCache::insert`) and
    /// draw it where the picture is.
    EndRecording {
        /// The picture.
        id: u32,
        /// The hash of what was recorded.
        content_hash: u64,
    },
}

/// What the walk does with a picture whose start marker it has passed.
enum OpenPicture {
    /// Nothing: the marker starts no picture, or the picture is inside a kept one.
    Plain,
    /// Its entries are being recorded, to be kept with this hash.
    Recording(u64),
    /// It was drawn from the cache, its entries are being skipped.
    Kept,
}

/// Follows the picture markers while a frame is drawn, entry by entry.
#[derive(Default)]
pub struct PictureWalk {
    /// The pictures whose start marker was passed and whose end marker is to come, the
    /// innermost last. Every marker is followed, also the ones that start no picture, so
    /// that the markers pair up here exactly as in `PictureCache::begin_frame`.
    open: Vec<(u32, OpenPicture)>,
    /// Inside a picture that was drawn from the cache.
    skipping: bool,
    /// Pictures drawn from the cache and pictures recorded so far.
    hits: u32,
    records: u32,
}

impl PictureWalk {
    /// The step for the next entry of the frame that `cache` was started with.
    pub fn step<'a, T>(
        &mut self,
        cache: &'a PictureCache<T>,
        appearance: &DisplayListAppearance,
    ) -> PictureStep<'a, T> {
        match appearance {
            DisplayListAppearance::BeginPicture { id } => {
                let (picture, step) = match cache.content_hash(*id) {
                    Some(content_hash) if !self.skipping => match cache.get(*id) {
                        Some(kept) => {
                            self.skipping = true;
                            self.hits += 1;
                            (OpenPicture::Kept, PictureStep::DrawKept(kept))
                        }
                        None => (OpenPicture::Recording(content_hash), PictureStep::BeginRecording),
                    },
                    _ => (OpenPicture::Plain, PictureStep::Skip),
                };
                self.open.push((*id, picture));
                step
            }
            DisplayListAppearance::EndPicture { id, .. }
                if self.open.last().is_some_and(|(open, _)| open == id) =>
            {
                match self.open.pop() {
                    Some((_, OpenPicture::Recording(content_hash))) => {
                        self.records += 1;
                        PictureStep::EndRecording { id: *id, content_hash }
                    }
                    Some((_, OpenPicture::Kept)) => {
                        self.skipping = false;
                        PictureStep::Skip
                    }
                    _ => PictureStep::Skip,
                }
            }
            DisplayListAppearance::EndPicture { .. } => PictureStep::Skip,
            _ if self.skipping => PictureStep::Skip,
            _ => PictureStep::Draw,
        }
    }

    /// The walk is inside a picture that was drawn from the cache.
    pub fn skipping(&self) -> bool {
        self.skipping
    }

    /// What the frame did with its pictures, once its last entry is walked.
    pub fn stats<T>(&self, cache: &PictureCache<T>) -> FrameStats {
        FrameStats { kept: cache.len(), hits: self.hits, records: self.records }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_types::resources::ResourceToken;
    use squoosh::drawable::style::ShadowStyle;
    use std::sync::Arc;

    /// An entry of a node `width` by `height`.
    fn sized(appearance: DisplayListAppearance<'static>, width: f32, height: f32) -> DisplayListEntry<'static> {
        DisplayListEntry {
            bounds: Rect::new(0.0, 0.0, width, height),
            absolute_bounds: Rect::zero(),
            appearance,
            name: None,
            interactive: false,
        }
    }

    /// A rect of 100 by 40 drawn with `style`.
    fn rect_with(style: Style) -> DisplayListEntry<'static> {
        let rect = Rect::new(0.0, 0.0, 100.0, 40.0);
        sized(DisplayListAppearance::Rect { rect, style: Arc::new(style) }, 100.0, 40.0)
    }

    fn push(transform: Transform) -> DisplayListEntry<'static> {
        sized(DisplayListAppearance::PushTransform3D { transform, level: 2 }, 0.0, 0.0)
    }

    fn pop() -> DisplayListEntry<'static> {
        sized(DisplayListAppearance::PopTransform3D { level: 2 }, 0.0, 0.0)
    }

    /// `bounds` as left, top, right, bottom.
    fn edges(bounds: Option<Rect>) -> Option<(f32, f32, f32, f32)> {
        bounds.map(|b| (b.x, b.y, b.x + b.width, b.y + b.height))
    }

    #[test]
    fn test_raster_bounds_hold_the_shapes_where_their_transforms_put_them() {
        let list = [
            rect_with(Style::default()),
            push(Transform::make_translate(300.0, 50.0, 0.0)),
            rect_with(Style::default()),
            pop(),
        ];
        let (left, top, right, bottom) = edges(raster_bounds(&list, &HashSet::new())).unwrap();
        assert!(left <= -RASTER_MARGIN && top <= -RASTER_MARGIN, "{left} {top}");
        assert!(right >= 400.0 + RASTER_MARGIN && bottom >= 90.0 + RASTER_MARGIN, "{right} {bottom}");
        assert!(right < 410.0 && bottom < 100.0, "no larger than needed: {right} {bottom}");
    }

    #[test]
    fn test_raster_bounds_hold_a_shadow_and_a_stroke() {
        let plain = edges(raster_bounds(&[rect_with(Style::default())], &HashSet::new())).unwrap();
        let shadow = ShadowStyle {
            blur_radius: 8.0,
            spread_radius: 2.0,
            color: har_graphics_types::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
            offset_x: 0.0,
            offset_y: 6.0,
        };
        let style = Style { box_shadow: vec![BoxShadow::Outset(shadow)], ..Default::default() };
        let with_shadow = edges(raster_bounds(&[rect_with(style)], &HashSet::new())).unwrap();
        assert!(with_shadow.3 >= plain.3 + 6.0 + 2.0 + 8.0, "{with_shadow:?} {plain:?}");
        assert!(with_shadow.0 <= plain.0 - 8.0, "the blur reaches every side: {with_shadow:?}");

        let stroke = squoosh::drawable::style::Stroke {
            stroke_weight: StrokeWeight::Uniform(4.0),
            ..Default::default()
        };
        let style = Style { stroke, ..Default::default() };
        let with_stroke = edges(raster_bounds(&[rect_with(style)], &HashSet::new())).unwrap();
        assert!(with_stroke.0 <= plain.0 - 4.0 && with_stroke.2 >= plain.2 + 4.0, "{with_stroke:?}");
    }

    #[test]
    fn test_raster_bounds_hold_a_rotated_shape() {
        let list = [push(Transform::make_rotate_z(std::f32::consts::FRAC_PI_2)), rect_with(Style::default()), pop()];
        let (left, top, right, bottom) = edges(raster_bounds(&list, &HashSet::new())).unwrap();
        assert!(right - left >= 40.0 && bottom - top >= 100.0, "100 by 40 turned: {left} {top} {right} {bottom}");
        assert!(right - left < 60.0, "{left} {right}");
    }

    #[test]
    fn test_no_raster_for_an_image_updated_in_place() {
        let name = ResourceToken::new(1, 1);
        let image = DisplayListAppearance::Image { name, width: 100, height: 40, fill: false, opacity: 1.0 };
        let list = [sized(image, 100.0, 40.0)];
        assert!(raster_bounds(&list, &HashSet::new()).is_some(), "a still image is rastered");
        let other = HashSet::from([ResourceToken::new(2, 1).to_image_key()]);
        assert!(raster_bounds(&list, &other).is_some());
        assert_eq!(raster_bounds(&list, &HashSet::from([name.to_image_key()])), None);
    }

    #[test]
    fn test_no_raster_for_live_content_a_perspective_or_nothing() {
        let camera = sized(
            DisplayListAppearance::ExternalImage { tag: "camera".into(), rect: Rect::zero(), opacity: 1.0 },
            100.0,
            40.0,
        );
        assert_eq!(raster_bounds(&[rect_with(Style::default()), camera], &HashSet::new()), None);

        let mut perspective = Transform::identity();
        perspective.m14 = 0.001;
        assert_eq!(raster_bounds(&[push(perspective), rect_with(Style::default()), pop()], &HashSet::new()), None);

        assert_eq!(raster_bounds(&[push(Transform::identity()), pop()], &HashSet::new()), None);
    }

    #[test]
    fn test_raster_size_keeps_to_the_screen_and_the_budget() {
        let screen = (1920, 1080);
        let page = Rect::new(0.0, 0.0, 960.0, 540.0);
        assert_eq!(raster_size(&page, (2.0, 2.0), screen, 0, RASTER_BUDGET_BYTES), Some((1920, 1080)));
        assert_eq!(raster_size(&page, (1.0, 1.0), screen, 0, RASTER_BUDGET_BYTES), Some((960, 540)));

        let full = RASTER_BUDGET_BYTES - raster_bytes(960, 540);
        assert_eq!(raster_size(&page, (1.0, 1.0), screen, full, RASTER_BUDGET_BYTES), Some((960, 540)), "the last that fits");
        assert_eq!(raster_size(&page, (1.0, 1.0), screen, full + 1, RASTER_BUDGET_BYTES), None, "over the budget");

        let strip_of_pages = Rect::new(0.0, 0.0, 3840.0, 1080.0);
        assert_eq!(
            raster_size(&strip_of_pages, (1.0, 1.0), screen, 0, RASTER_BUDGET_BYTES),
            Some((3840, 1080)),
            "two pages side by side"
        );
        let long_list = Rect::new(0.0, 0.0, 3000.0, 3000.0);
        assert_eq!(raster_size(&long_list, (1.0, 1.0), screen, 0, RASTER_BUDGET_BYTES), None, "more than four screens");
        let wide = Rect::new(0.0, 0.0, 5000.0, 10.0);
        assert_eq!(raster_size(&wide, (1.0, 1.0), screen, 0, RASTER_BUDGET_BYTES), None, "wider than a texture");
        assert_eq!(raster_size(&Rect::zero(), (1.0, 1.0), screen, 0, RASTER_BUDGET_BYTES), None, "empty");
    }

    #[test]
    fn test_a_raster_is_drawn_on_the_pixels_of_the_screen() {
        let bounds = Rect::new(-2.0, -2.0, 104.0, 44.0);
        // The picture is at 10.3, 20.6 on a screen with two pixels a unit.
        let device = (2.0, 2.0, 20.6, 41.2);
        let dst = raster_dst(&bounds, (208, 88), device);
        let on_screen = |at: f32, scale: f32, moved: f32| at * scale + moved;
        let (x, y) = (on_screen(dst.x, 2.0, 20.6), on_screen(dst.y, 2.0, 41.2));
        assert!((x - x.round()).abs() < 1e-3 && (y - y.round()).abs() < 1e-3, "{x} {y}");
        assert!((dst.x - bounds.x).abs() <= 0.25 + 1e-3, "moved by half a pixel at most: {}", dst.x);
        assert_eq!((dst.width, dst.height), (104.0, 44.0), "one pixel of the raster a pixel of the screen");
    }

    #[test]
    fn test_the_rasters_not_drawn_for_longest_make_room_for_a_new_one() {
        const MB: usize = 1024 * 1024;
        // Bytes and the frame that drew the raster last. Frame 9 is being drawn.
        let kept = [(8 * MB, 9), (8 * MB, 3), (8 * MB, 7), (8 * MB, 5)];
        assert_eq!(rasters_to_give_up(&kept, 4 * MB, 36 * MB, 9), Some(vec![]), "it fits");
        assert_eq!(rasters_to_give_up(&kept, 8 * MB, 36 * MB, 9), Some(vec![1]));
        assert_eq!(rasters_to_give_up(&kept, 16 * MB, 36 * MB, 9), Some(vec![1, 3]));
        assert_eq!(
            rasters_to_give_up(&kept, 30 * MB, 36 * MB, 9),
            None,
            "the raster this frame drew stays, and with it there is no room"
        );
    }

    #[test]
    fn test_a_picture_beside_the_screen_gets_no_raster() {
        let screen = (1920, 1080);
        let sheet = Rect::new(0.0, 0.0, 960.0, 300.0);
        assert!(on_screen(&sheet, (2.0, 2.0, 0.0, 0.0), screen));
        assert!(on_screen(&sheet, (2.0, 2.0, 0.0, 1079.0), screen), "its first row shows");
        assert!(!on_screen(&sheet, (2.0, 2.0, 0.0, 1080.0), screen), "closed: below the screen");
        assert!(!on_screen(&sheet, (2.0, 2.0, -1920.0, 0.0), screen), "a page to the left");
    }

    #[test]
    fn test_scale_and_move_takes_no_rotation_and_no_flip() {
        let scaled = Transform::make_translate(5.0, 7.0, 0.0) * Transform::make_scale(2.0, 2.0, 1.0);
        assert_eq!(scale_and_move(&scaled), Some((2.0, 2.0, 10.0, 14.0)));
        assert_eq!(scale_and_move(&Transform::make_rotate_z(0.3)), None);
        assert_eq!(scale_and_move(&Transform::make_scale(1.0, -1.0, 1.0)), None);
    }

    fn entry(
        name: &'static str,
        appearance: DisplayListAppearance<'static>,
    ) -> DisplayListEntry<'static> {
        DisplayListEntry {
            bounds: Rect::zero(),
            absolute_bounds: Rect::zero(),
            appearance,
            name: Some(name.into()),
            interactive: false,
        }
    }

    /// An entry that draws something.
    fn shape(name: &'static str) -> DisplayListEntry<'static> {
        entry(name, DisplayListAppearance::Rect { rect: Rect::zero(), style: Default::default() })
    }

    fn begin(id: u32) -> DisplayListEntry<'static> {
        entry("", DisplayListAppearance::BeginPicture { id })
    }

    fn end(id: u32, content_hash: u64) -> DisplayListEntry<'static> {
        entry("", DisplayListAppearance::EndPicture { id, content_hash })
    }

    /// Draws a frame as the renderer does, with a string in place of an Impeller display list:
    /// the names of the entries, a picture in brackets. Returns what the frame shows and the
    /// ids of the pictures it recorded.
    fn draw(cache: &mut PictureCache<String>, list: &[DisplayListEntry]) -> (String, Vec<u32>) {
        cache.begin_frame(list, |_| false);
        let mut walk = PictureWalk::default();
        let mut builder = String::new();
        let mut outer_builders = Vec::new();
        let mut recorded = Vec::new();
        for entry in list {
            match walk.step(cache, &entry.appearance) {
                PictureStep::Draw => builder.push_str(entry.name.as_deref().unwrap_or("?")),
                PictureStep::Skip => {}
                PictureStep::DrawKept(picture) => builder.push_str(picture),
                PictureStep::BeginRecording => {
                    outer_builders.push(std::mem::take(&mut builder));
                }
                PictureStep::EndRecording { id, content_hash } => {
                    let picture = format!("[{builder}]");
                    builder = outer_builders.pop().expect("the builder around the picture");
                    builder.push_str(cache.insert(id, content_hash, picture));
                    recorded.push(id);
                }
            }
        }
        assert!(outer_builders.is_empty(), "every recording ends");
        (builder, recorded)
    }

    #[test]
    fn the_hash_of_a_picture_is_read_from_its_end_marker() {
        let mut cache = PictureCache::<String>::default();
        let frame = |hash, name| [shape("a"), begin(1), shape(name), end(1, hash), shape("c")];

        assert_eq!(draw(&mut cache, &frame(10, "b")), ("a[b]c".to_string(), vec![1]));
        // The same hash: drawn from the cache, the entries inside are not looked at.
        assert_eq!(draw(&mut cache, &frame(10, "not drawn")), ("a[b]c".to_string(), vec![]));
        // Another hash on the end marker, the same start marker: recorded again.
        assert_eq!(draw(&mut cache, &frame(11, "B")), ("a[B]c".to_string(), vec![1]));
        assert_eq!(draw(&mut cache, &frame(11, "not drawn")), ("a[B]c".to_string(), vec![]));
    }

    #[test]
    fn a_picture_is_found_by_id_and_hash_only() {
        let mut cache = PictureCache::<&str>::default();
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 10)], |_| false);
        assert!(cache.get(1).is_none());
        cache.insert(1, 10, "row one");
        assert_eq!(cache.get(1), Some(&"row one"));
        assert!(cache.get(2).is_none(), "another subtree with the same hash");

        cache.begin_frame(&[begin(1), end(1, 10)], |_| false);
        assert_eq!(cache.get(1), Some(&"row one"), "the next frame draws it the same");
        cache.begin_frame(&[begin(1), end(1, 11)], |_| false);
        assert!(cache.get(1).is_none(), "the content changed: recorded again");
    }

    #[test]
    fn a_picture_the_frame_does_not_mention_is_kept_when_asked() {
        let mut cache = PictureCache::<&str>::default();
        let both = [begin(1), end(1, 10), begin(2), end(2, 20)];
        cache.begin_frame(&both, |_| false);
        cache.insert(1, 10, "a page with a texture");
        cache.insert(2, 20, "a page");
        let textured = |picture: &&str| picture.contains("texture");

        cache.begin_frame(&[], textured);
        assert_eq!(cache.len(), 1, "the one without a texture is dropped");
        cache.begin_frame(&both, textured);
        assert_eq!(cache.get(1), Some(&"a page with a texture"), "back, and drawn from the cache");
        assert!(cache.get(2).is_none());
        assert!(!cache.changed(2), "new to the cache, not changed");

        cache.begin_frame(&[], textured);
        cache.begin_frame(&[begin(1), end(1, 11)], textured);
        assert!(cache.get(1).is_none(), "back with another content: recorded again");
        assert!(cache.changed(1));
    }

    #[test]
    fn what_is_beside_the_screen_is_left_out_of_the_frame_but_not_of_a_recording() {
        assert!(KeptDraw::OffScreen.leaves_out(false));
        assert!(!KeptDraw::OffScreen.leaves_out(true), "the recording is drawn elsewhere too");
        for how in [KeptDraw::Raster, KeptDraw::Young, KeptDraw::NoRoom, KeptDraw::Failed] {
            assert!(!how.leaves_out(false) && !how.leaves_out(true));
        }
    }

    #[test]
    fn a_frame_drops_what_it_does_not_mention() {
        let mut cache = PictureCache::<&str>::default();
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 20)], |_| false);
        cache.insert(1, 10, "a");
        cache.insert(2, 20, "b");
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 20)], |_| false);
        assert_eq!(cache.len(), 2);

        cache.begin_frame(&[begin(1), end(1, 10)], |_| false);
        assert_eq!(cache.len(), 1, "2 was not mentioned");
        assert_eq!(cache.get(1), Some(&"a"));
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 20)], |_| false);
        assert!(cache.get(2).is_none(), "2 is recorded again when it comes back");

        cache.remove(1);
        cache.begin_frame(&[begin(1), end(1, 10)], |_| true);
        assert!(cache.get(1).is_none(), "right for one frame only: recorded again");

        cache.insert(1, 10, "a");
        cache.clear();
        cache.begin_frame(&[begin(1), end(1, 10)], |_| false);
        assert!(cache.get(1).is_none());
    }

    #[test]
    fn pictures_nest() {
        let mut cache = PictureCache::<String>::default();
        // A widget (1) with two list rows (2, 3).
        let frame = |widget: (&'static str, u64), row: (&'static str, u64)| {
            [
                begin(1),
                shape(widget.0),
                begin(2),
                shape(row.0),
                end(2, row.1),
                begin(3),
                shape("r3"),
                end(3, 30),
                end(1, widget.1),
            ]
        };

        let (shown, recorded) = draw(&mut cache, &frame(("w", 10), ("r2", 20)));
        assert_eq!((shown.as_str(), recorded), ("[w[r2][r3]]", vec![2, 3, 1]));

        // Nothing changed: the widget is drawn from the cache, with its rows in it.
        let (shown, recorded) = draw(&mut cache, &frame(("w", 10), ("r2", 20)));
        assert_eq!((shown.as_str(), recorded), ("[w[r2][r3]]", vec![]));
        assert_eq!(cache.len(), 3, "the rows of a kept widget stay kept");

        // The widget changed around its rows: it is recorded again, the rows are not.
        let (shown, recorded) = draw(&mut cache, &frame(("W", 11), ("r2", 20)));
        assert_eq!((shown.as_str(), recorded), ("[W[r2][r3]]", vec![1]));

        // One row changed, and with it the widget it is in: the other row is not recorded.
        let (shown, recorded) = draw(&mut cache, &frame(("W", 12), ("R2", 21)));
        assert_eq!((shown.as_str(), recorded), ("[W[R2][r3]]", vec![2, 1]));
    }

    #[test]
    fn a_frame_counts_what_it_did_with_its_pictures() {
        /// Walks a frame as the renderer does and returns its statistics.
        fn stats(cache: &mut PictureCache<()>, list: &[DisplayListEntry]) -> FrameStats {
            cache.begin_frame(list, |_| false);
            let mut walk = PictureWalk::default();
            for entry in list {
                if let PictureStep::EndRecording { id, content_hash } =
                    walk.step(cache, &entry.appearance)
                {
                    cache.insert(id, content_hash, ());
                }
            }
            walk.stats(cache)
        }
        // A widget (1) with two list rows (2, 3).
        let frame = |widget_hash| {
            [begin(1), begin(2), end(2, 20), begin(3), end(3, 30), end(1, widget_hash), shape("a")]
        };
        let mut cache = PictureCache::default();

        assert_eq!(stats(&mut cache, &frame(10)), FrameStats { kept: 3, hits: 0, records: 3 });
        // The widget is drawn from the cache, its rows are not looked at.
        assert_eq!(stats(&mut cache, &frame(10)), FrameStats { kept: 3, hits: 1, records: 0 });
        // The widget is recorded again, with its rows from the cache.
        assert_eq!(stats(&mut cache, &frame(11)), FrameStats { kept: 3, hits: 2, records: 1 });
    }

    #[test]
    fn the_statistics_of_sixty_frames_make_a_line() {
        let mut sum = StatsSum::default();
        for _ in 1..STATS_FRAMES {
            assert_eq!(sum.add(FrameStats { kept: 5, hits: 4, records: 1 }), None);
        }
        assert_eq!(
            sum.add(FrameStats { kept: 6, hits: 4, records: 2 }).as_deref(),
            Some("pictures over 60 frames: 240 drawn from the cache, 61 recorded, 6 kept")
        );
        // The next line starts from nothing.
        assert_eq!(sum.add(FrameStats { kept: 6, hits: 6, records: 0 }), None);
        assert_eq!((sum.frames, sum.hits, sum.records), (1, 6, 0));
    }

    #[test]
    fn markers_that_do_not_pair_up_start_no_picture() {
        let mut cache = PictureCache::<String>::default();
        // Twice, so that a picture kept by the first frame would show in the second.
        let mut twice = |list: &[DisplayListEntry]| {
            let first = draw(&mut cache, list);
            assert_eq!(draw(&mut cache, list).0, first.0);
            first
        };

        // No end marker, and an end marker without a start.
        assert_eq!(twice(&[begin(1), shape("a"), shape("b")]), ("ab".to_string(), vec![]));
        assert_eq!(twice(&[shape("a"), end(1, 10), shape("b")]), ("ab".to_string(), vec![]));
        assert_eq!(twice(&[end(1, 10), begin(1), shape("a")]), ("a".to_string(), vec![]));
        // Crossing markers: the picture that ends inside the other one is none.
        let crossing =
            [begin(1), shape("a"), begin(2), shape("b"), end(1, 10), shape("c"), end(2, 20)];
        assert_eq!(twice(&crossing), ("a[bc]".to_string(), vec![2]));
        // One id for two pictures: a recording of one would be drawn for the other.
        assert_eq!(
            twice(&[begin(1), shape("a"), end(1, 10), begin(1), shape("b"), end(1, 10)]),
            ("ab".to_string(), vec![])
        );
        assert_eq!(
            twice(&[begin(1), shape("a"), begin(1), shape("b"), end(1, 10)]),
            ("ab".to_string(), vec![])
        );
        // An end marker inside a marker that starts no picture ends nothing.
        let stray_end = [
            begin(1),
            begin(2),
            end(1, 10),
            shape("a"),
            end(2, 20),
            end(1, 11),
            begin(2),
            end(2, 20),
        ];
        assert_eq!(twice(&stray_end), ("[a]".to_string(), vec![1]));
    }
}
