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
//! harry wraps every subtree it draws as a unit (a widget, a list row) in
//! `BeginPicture { id, content_hash }` .. `EndPicture` (display_list). The renderer records
//! such a subtree into an Impeller display list of its own and keeps it under its id; the
//! next frame with the same hash draws the kept display list and skips the entries, so the
//! text is not shaped and the paths are not built again. A picture whose hash changed is
//! recorded again; an id a frame did not mention is dropped. The idea is Flutter's: a layer
//! tree whose picture layers are re-recorded only when their content changed.

use std::collections::{HashMap, HashSet};

/// The kept pictures, by the id of their subtree; `T` is what is kept for a picture: its
/// recorded display list, and what the next recording of the picture can use again.
pub struct PictureCache<T> {
    pictures: HashMap<u32, (u64, T)>,
    /// The ids the frame being drawn mentioned; the rest is dropped at `end_frame`.
    seen: HashSet<u32>,
    /// This frame: pictures drawn from the cache, pictures recorded.
    hits: u32,
    records: u32,
}

/// What a frame did with its pictures (`PictureCache::end_frame`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// Pictures kept for the next frame.
    pub kept: usize,
    /// Pictures drawn from the cache.
    pub hits: u32,
    /// Pictures recorded (new or changed).
    pub records: u32,
}

impl<T> Default for PictureCache<T> {
    fn default() -> Self {
        Self { pictures: HashMap::new(), seen: HashSet::new(), hits: 0, records: 0 }
    }
}

impl<T> PictureCache<T> {
    /// The picture `id` as kept, when it was recorded from entries with `content_hash`.
    pub fn get(&mut self, id: u32, content_hash: u64) -> Option<&T> {
        self.seen.insert(id);
        match self.pictures.get(&id) {
            Some((hash, picture)) if *hash == content_hash => {
                self.hits += 1;
                Some(picture)
            }
            _ => None,
        }
    }

    /// The picture `id` as kept, whatever content it was recorded from. Looking at it
    /// does not count as the frame mentioning it.
    pub fn peek(&self, id: u32) -> Option<&T> {
        self.pictures.get(&id).map(|(_, picture)| picture)
    }

    /// Keeps the picture `id` recorded from entries with `content_hash`.
    pub fn insert(&mut self, id: u32, content_hash: u64, picture: T) -> &T {
        self.seen.insert(id);
        self.records += 1;
        &self.pictures.entry(id).insert_entry((content_hash, picture)).into_mut().1
    }

    /// Takes the picture `id` out of the cache, whatever content it was recorded from, with
    /// the hash of that content. The recording that replaces it can use what was kept with
    /// it.
    pub fn take(&mut self, id: u32) -> Option<(u64, T)> {
        self.pictures.remove(&id)
    }

    /// Keeps the picture `id` for the next frame although the frame did not look it up: a
    /// picture inside one that is drawn from the cache draws what it drew, as its entries
    /// are part of the content the outer one was found by.
    pub fn keep(&mut self, id: u32) {
        self.seen.insert(id);
    }

    /// Keeps the picture `id` that `take` gave, as recorded from entries with `content_hash`:
    /// for a frame that drew the picture without recording it.
    pub fn put_back(&mut self, id: u32, content_hash: u64, picture: T) {
        self.seen.insert(id);
        self.pictures.insert(id, (content_hash, picture));
    }

    /// Drops the pictures the frame did not mention; what the frame did.
    pub fn end_frame(&mut self) -> FrameStats {
        let seen = std::mem::take(&mut self.seen);
        self.pictures.retain(|id, _| seen.contains(id));
        let stats =
            FrameStats { kept: self.pictures.len(), hits: self.hits, records: self.records };
        self.hits = 0;
        self.records = 0;
        stats
    }

    /// Drops every picture (the renderer lost what they were recorded for).
    pub fn clear(&mut self) {
        self.pictures.clear();
        self.seen.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_found_by_id_and_hash_only() {
        let mut cache = PictureCache::<&str>::default();
        assert!(cache.get(1, 10).is_none());
        cache.insert(1, 10, "row one");
        assert_eq!(cache.get(1, 10), Some(&"row one"));
        assert!(cache.get(1, 11).is_none(), "the content changed: recorded again");
        assert!(cache.get(2, 10).is_none(), "another subtree");
    }

    #[test]
    fn a_picture_recorded_again_is_given_what_was_kept_for_it() {
        let mut cache = PictureCache::<&str>::default();
        cache.insert(1, 10, "row one");
        assert!(cache.get(1, 11).is_none(), "the content changed");
        assert_eq!(cache.peek(1), Some(&"row one"), "kept, whatever its content was");
        assert_eq!(cache.take(1), Some((10, "row one")));
        assert_eq!(cache.peek(1), None);
        assert_eq!(cache.take(1), None, "taken once");
        assert_eq!(cache.take(2), None, "never recorded");

        // the recording that replaces it is kept as any other
        cache.insert(1, 11, "row one, changed");
        assert_eq!(cache.end_frame(), FrameStats { kept: 1, hits: 0, records: 2 });
        assert_eq!(cache.get(1, 11), Some(&"row one, changed"));

        assert_eq!(cache.end_frame(), FrameStats { kept: 1, hits: 1, records: 0 });

        // a frame that draws it without recording it puts back what it took: not counted
        // as recorded, and kept as a picture the frame mentioned, also when the frame did
        // not look it up
        let (hash, picture) = cache.take(1).expect("kept");
        cache.put_back(1, hash, picture);
        assert_eq!(cache.end_frame(), FrameStats { kept: 1, hits: 0, records: 0 });
        assert_eq!(cache.get(1, 11), Some(&"row one, changed"));
    }

    #[test]
    fn a_picture_that_is_kept_is_not_dropped_by_a_frame_that_did_not_look_it_up() {
        let mut cache = PictureCache::<&str>::default();
        cache.insert(1, 10, "outer");
        cache.insert(2, 20, "inner");
        cache.end_frame();
        // the outer one is drawn from the cache, the inner one is only said to be kept
        cache.get(1, 10);
        cache.keep(2);
        cache.keep(3);
        assert_eq!(cache.end_frame(), FrameStats { kept: 2, hits: 1, records: 0 });
        assert_eq!(cache.get(2, 20), Some(&"inner"));
        assert!(cache.get(3, 30).is_none(), "keeping what is not there makes no picture");
    }

    #[test]
    fn a_frame_drops_what_it_did_not_mention() {
        let mut cache = PictureCache::<&str>::default();
        cache.insert(1, 10, "a");
        cache.insert(2, 20, "b");
        assert_eq!(cache.end_frame(), FrameStats { kept: 2, hits: 0, records: 2 });
        cache.get(1, 10);
        assert_eq!(
            cache.end_frame(),
            FrameStats { kept: 1, hits: 1, records: 0 },
            "2 was not mentioned"
        );
        assert!(cache.get(2, 20).is_none());
        assert_eq!(cache.get(1, 10), Some(&"a"));
    }
}
