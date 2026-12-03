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
use std::collections::hash_map::Entry;
use std::collections::HashMap;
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
}

impl<T> Default for PictureCache<T> {
    fn default() -> Self {
        Self { pictures: HashMap::new(), frame: HashMap::new() }
    }
}

impl<T> PictureCache<T> {
    /// Starts the frame that draws `display_list`.
    ///
    /// The hash of a picture is on its end marker, so the hashes are collected here, before
    /// the first entry is drawn. A picture counts only when its markers pair up, nested like
    /// brackets, and its id is used once. Anything else is drawn as plain entries. Kept
    /// pictures whose content changed or that the frame does not mention are dropped.
    pub fn begin_frame(&mut self, display_list: &[DisplayListEntry]) {
        self.frame.clear();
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
        let frame = &self.frame;
        self.pictures.retain(|id, (hash, _)| frame.get(id) == Some(&FramePicture::Closed(*hash)));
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

    /// Drops every picture: the renderer lost or replaced something they were recorded with.
    pub fn clear(&mut self) {
        self.pictures.clear();
    }

    /// How many pictures are kept.
    fn len(&self) -> usize {
        self.pictures.len()
    }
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

    /// What the frame did with its pictures, once its last entry is walked.
    pub fn stats<T>(&self, cache: &PictureCache<T>) -> FrameStats {
        FrameStats { kept: cache.len(), hits: self.hits, records: self.records }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use squoosh::drawable::bounds::Rect;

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
        cache.begin_frame(list);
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
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 10)]);
        assert!(cache.get(1).is_none());
        cache.insert(1, 10, "row one");
        assert_eq!(cache.get(1), Some(&"row one"));
        assert!(cache.get(2).is_none(), "another subtree with the same hash");

        cache.begin_frame(&[begin(1), end(1, 10)]);
        assert_eq!(cache.get(1), Some(&"row one"), "the next frame draws it the same");
        cache.begin_frame(&[begin(1), end(1, 11)]);
        assert!(cache.get(1).is_none(), "the content changed: recorded again");
    }

    #[test]
    fn a_frame_drops_what_it_does_not_mention() {
        let mut cache = PictureCache::<&str>::default();
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 20)]);
        cache.insert(1, 10, "a");
        cache.insert(2, 20, "b");
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 20)]);
        assert_eq!(cache.len(), 2);

        cache.begin_frame(&[begin(1), end(1, 10)]);
        assert_eq!(cache.len(), 1, "2 was not mentioned");
        assert_eq!(cache.get(1), Some(&"a"));
        cache.begin_frame(&[begin(1), end(1, 10), begin(2), end(2, 20)]);
        assert!(cache.get(2).is_none(), "2 is recorded again when it comes back");

        cache.clear();
        cache.begin_frame(&[begin(1), end(1, 10)]);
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
            cache.begin_frame(list);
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
