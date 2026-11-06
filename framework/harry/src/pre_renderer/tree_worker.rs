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

//! Moves the two whole-tree copies of a cached frame off the render thread.
//!
//! On a cache hit `PreRenderer::render` needs a private copy of the resolved tree (the layout
//! and animation passes write into it) and, at the end, drops the previous frame's tree. Both
//! touch every view and style: ~5 ms and ~3 ms a frame on an SDA845. A worker thread prepares
//! the next copy while the current frame is drawn and does the drops.

use crate::pre_render_cache::SpareTree;
use squoosh::view::SquooshView;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};

enum Job {
    /// Copies `tree` into `into`, tagged with `generation`.
    Prepare { tree: Arc<SquooshView>, generation: u64, into: SpareTree },
    Drop(Box<SquooshView>),
    DropShared(Arc<SquooshView>),
}

fn worker() -> Option<Sender<Job>> {
    // HAR_TREE_WORKER=0 keeps everything on the render thread, for A/B measurements.
    static DISABLED: OnceLock<bool> = OnceLock::new();
    if *DISABLED.get_or_init(|| std::env::var("HAR_TREE_WORKER").is_ok_and(|v| v == "0")) {
        return None;
    }
    static WORKER: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    WORKER
        .get_or_init(|| {
            let (tx, rx) = channel::<Job>();
            std::thread::Builder::new()
                .name("harry-tree".to_string())
                .spawn(move || {
                    for job in rx {
                        match job {
                            Job::Prepare { tree, generation, into } => {
                                let copy = (*tree).clone();
                                // The previous spare, if never taken, is dropped here too.
                                if let Ok(mut spare) = into.lock() {
                                    *spare = Some((generation, copy));
                                }
                            }
                            Job::Drop(tree) => drop(tree),
                            Job::DropShared(tree) => drop(tree),
                        }
                    }
                })
                .ok()
                .map(|_| Mutex::new(tx))
        })
        .as_ref()
        .and_then(|tx| tx.lock().ok().map(|tx| tx.clone()))
}

/// Takes the copy prepared for `generation`, if the worker has finished it.
pub(crate) fn take_spare(spare: &SpareTree, generation: u64) -> Option<SquooshView> {
    let mut spare = spare.lock().ok()?;
    match spare.take() {
        Some((g, tree)) if g == generation => Some(tree),
        stale => {
            // A copy of an older tree: give it back to the worker to drop.
            if let Some((_, tree)) = stale {
                drop_later(tree);
            }
            None
        }
    }
}

/// Starts copying `tree` for the next frame.
pub(crate) fn prepare_spare(tree: &Arc<SquooshView>, generation: u64, spare: &SpareTree) {
    if let Some(tx) = worker() {
        let _ = tx.send(Job::Prepare { tree: tree.clone(), generation, into: spare.clone() });
    }
}

/// Drops `tree` on the worker thread (in place if the worker is not running).
pub(crate) fn drop_later(tree: SquooshView) {
    if let Some(tx) = worker() {
        let _ = tx.send(Job::Drop(Box::new(tree)));
    }
}

/// Like [`drop_later`] for a shared tree; the last reference frees it on the worker.
pub(crate) fn drop_shared_later(tree: Arc<SquooshView>) {
    if let Some(tx) = worker() {
        let _ = tx.send(Job::DropShared(tree));
    }
}
