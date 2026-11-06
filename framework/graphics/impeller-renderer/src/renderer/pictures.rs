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

/// The kept pictures, by the id of their subtree; `T` is the recorded display list.
pub struct PictureCache<T> {
    pictures: HashMap<u32, (u64, T)>,
    /// The ids the frame being drawn mentioned; the rest is dropped at `end_frame`.
    seen: HashSet<u32>,
}

impl<T> Default for PictureCache<T> {
    fn default() -> Self {
        Self { pictures: HashMap::new(), seen: HashSet::new() }
    }
}

impl<T> PictureCache<T> {
    /// The picture `id` as kept, when it was recorded from entries with `content_hash`.
    pub fn get(&mut self, id: u32, content_hash: u64) -> Option<&T> {
        self.seen.insert(id);
        match self.pictures.get(&id) {
            Some((hash, picture)) if *hash == content_hash => Some(picture),
            _ => None,
        }
    }

    /// Keeps the picture `id` recorded from entries with `content_hash`.
    pub fn insert(&mut self, id: u32, content_hash: u64, picture: T) -> &T {
        self.seen.insert(id);
        &self.pictures.entry(id).insert_entry((content_hash, picture)).into_mut().1
    }

    /// Drops the pictures the frame did not mention; returns how many are kept.
    pub fn end_frame(&mut self) -> usize {
        let seen = std::mem::take(&mut self.seen);
        self.pictures.retain(|id, _| seen.contains(id));
        self.pictures.len()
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
    fn a_frame_drops_what_it_did_not_mention() {
        let mut cache = PictureCache::<&str>::default();
        cache.insert(1, 10, "a");
        cache.insert(2, 20, "b");
        assert_eq!(cache.end_frame(), 2);
        cache.get(1, 10);
        assert_eq!(cache.end_frame(), 1, "2 was not mentioned");
        assert!(cache.get(2, 20).is_none());
        assert_eq!(cache.get(1, 10), Some(&"a"));
    }
}
