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

//! Per-pass timing of `PreRenderer::render`, for finding where a frame goes on slow CPUs.
//!
//! Off unless the process runs with `HAR_PASS_TIMING=1`. When on, one info line every
//! `REPORT_EVERY` frames with the average and the maximum of each pass in milliseconds.

use customizations::render_customizations::RenderCustomizations;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The passes of `PreRenderer::render`, in order.
#[derive(Clone, Copy)]
pub(crate) enum Pass {
    /// Cache lookup and clone, or rebuild: overrides and variable resolution.
    Resolve,
    /// `DynamicLayout::compute` (cache miss) or reuse, plus `apply_to_view`.
    Layout,
    Animate,
    GenerateDl,
    /// Storing the tree as the previous one and computing the next update policy.
    Finish,
}

const PASSES: usize = 5;
const NAMES: [&str; PASSES] = ["resolve", "layout", "animate", "dl", "finish"];
const REPORT_EVERY: u32 = 30;

#[derive(Default)]
struct Stats {
    frames: u32,
    tree_rebuilds: u32,
    layout_computes: u32,
    /// Frames whose texts changed: laid out again in place, the tree kept.
    text_relayouts: u32,
    nodes_animated: u64,
    nodes_moving: u64,
    nodes_still: u64,
    nodes_drawn: u64,
    entries_copied: u64,
    /// The names of the texts, and of the lists, whose content changed, with in how many
    /// frames.
    texts_changed: HashMap<String, u32>,
    sum: [Duration; PASSES],
    max: [Duration; PASSES],
    total_sum: Duration,
    total_max: Duration,
}

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("HAR_PASS_TIMING").is_ok_and(|v| v == "1"))
}

fn stats() -> &'static Mutex<Stats> {
    static STATS: OnceLock<Mutex<Stats>> = OnceLock::new();
    STATS.get_or_init(|| Mutex::new(Stats::default()))
}

thread_local! {
    /// The nodes the animation pass worked on in the frame this thread renders.
    static NODES_ANIMATED: Cell<u32> = const { Cell::new(0) };
    /// Of them, the nodes whose own animation asks for the next frame.
    static NODES_MOVING: Cell<u32> = const { Cell::new(0) };
    /// Of them, the nodes in whose subtree, the node included, nothing asks for a frame: what
    /// a frame that kept still subtrees from the frame before would not walk again.
    static NODES_STILL: Cell<u32> = const { Cell::new(0) };
    /// The nodes the display list pass walked to make their entries.
    static NODES_DRAWN: Cell<u32> = const { Cell::new(0) };
    /// The entries the display list pass copied from the frame before instead.
    static ENTRIES_COPIED: Cell<u32> = const { Cell::new(0) };
}

/// The display list pass walks a node to make its entries. Counted also with timing off.
pub(crate) fn node_drawn() {
    NODES_DRAWN.with(|nodes| nodes.set(nodes.get() + 1));
}

/// The nodes the display list pass walked in the last frame of this thread.
pub(crate) fn nodes_drawn() -> u32 {
    NODES_DRAWN.with(Cell::get)
}

/// The display list pass copied `count` kept entries of a still subtree. Counted also with
/// timing off.
pub(crate) fn entries_copied(count: usize) {
    ENTRIES_COPIED.with(|entries| entries.set(entries.get() + count as u32));
}

/// The entries the display list pass copied in the last frame of this thread.
pub(crate) fn entries_copied_in_frame() -> u32 {
    ENTRIES_COPIED.with(Cell::get)
}

/// The animation pass works on a node. Counted also with timing off: one add per node.
pub(crate) fn node_animated() {
    NODES_ANIMATED.with(|nodes| nodes.set(nodes.get() + 1));
}

/// The nodes the animation pass worked on in the last frame of this thread.
pub(crate) fn nodes_animated() -> u32 {
    NODES_ANIMATED.with(Cell::get)
}

/// The animation pass is done with a node: `moving`, its own animation asks for the next
/// frame; `still`, nothing in its subtree asks for a frame. Counted also with timing off.
pub(crate) fn node_done(moving: bool, still: bool) {
    NODES_MOVING.with(|nodes| nodes.set(nodes.get() + moving as u32));
    NODES_STILL.with(|nodes| nodes.set(nodes.get() + still as u32));
}

/// The nodes of the last frame of this thread whose own animation asked for the next frame.
pub(crate) fn nodes_moving() -> u32 {
    NODES_MOVING.with(Cell::get)
}

/// The nodes of the last frame of this thread in whose subtree nothing asked for a frame.
pub(crate) fn nodes_still() -> u32 {
    NODES_STILL.with(Cell::get)
}

/// The texts, and the lists, whose content changed in this frame, by node name. A list is
/// named for its items, which carry texts of their own. Counted only with timing on.
pub(crate) fn texts_changed<'n>(names: impl Iterator<Item = &'n str>) {
    if !enabled() {
        return;
    }
    let Ok(mut s) = stats().lock() else { return };
    for name in names {
        *s.texts_changed.entry(name.to_string()).or_default() += 1;
    }
}

/// Times one call of `PreRenderer::render`. All methods are no-ops when timing is off.
pub(crate) struct FrameTimer {
    start: Option<Instant>,
    last: Option<Instant>,
    passes: [Duration; PASSES],
}

impl FrameTimer {
    pub(crate) fn start() -> Self {
        NODES_ANIMATED.with(|nodes| nodes.set(0));
        NODES_MOVING.with(|nodes| nodes.set(0));
        NODES_STILL.with(|nodes| nodes.set(0));
        NODES_DRAWN.with(|nodes| nodes.set(0));
        ENTRIES_COPIED.with(|entries| entries.set(0));
        let now = enabled().then(Instant::now);
        Self { start: now, last: now, passes: [Duration::ZERO; PASSES] }
    }

    /// Ends `pass`: the time since the previous mark is charged to it.
    pub(crate) fn mark(&mut self, pass: Pass) {
        let Some(last) = self.last else { return };
        let now = Instant::now();
        self.passes[pass as usize] += now - last;
        self.last = Some(now);
    }

    /// Ends the frame. `rebuilt`/`relaid`: the resolved tree / the layout were recomputed;
    /// `texts_relaid`: only the changed texts were laid out again.
    pub(crate) fn finish(self, rebuilt: bool, relaid: bool, texts_relaid: bool) {
        let Some(start) = self.start else { return };
        let total = start.elapsed();
        let Ok(mut s) = stats().lock() else { return };
        s.frames += 1;
        s.tree_rebuilds += rebuilt as u32;
        s.layout_computes += relaid as u32;
        s.text_relayouts += texts_relaid as u32;
        s.nodes_animated += nodes_animated() as u64;
        s.nodes_moving += nodes_moving() as u64;
        s.nodes_still += nodes_still() as u64;
        s.nodes_drawn += nodes_drawn() as u64;
        s.entries_copied += entries_copied_in_frame() as u64;
        for (i, d) in self.passes.iter().enumerate() {
            s.sum[i] += *d;
            s.max[i] = s.max[i].max(*d);
        }
        s.total_sum += total;
        s.total_max = s.total_max.max(total);
        if s.frames < REPORT_EVERY {
            return;
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let n = s.frames as f64;
        let passes = (0..PASSES)
            .map(|i| format!("{} {:.1}/{:.1}", NAMES[i], ms(s.sum[i]) / n, ms(s.max[i])))
            .collect::<Vec<_>>()
            .join(", ");
        let mut texts: Vec<(&String, &u32)> = s.texts_changed.iter().collect();
        texts.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let texts =
            texts.iter().take(8).map(|(name, n)| format!("{name} {n}")).collect::<Vec<_>>().join(", ");
        log::info!(
            "pre-render ms avg/max over {} frames: total {:.1}/{:.1}, {} (tree rebuilt {}, layout computed {}, texts relaid {}, nodes animated a frame {:.0}, of them moving {:.0} and in still subtrees {:.0}, nodes drawn a frame {:.0}, entries copied a frame {:.0}, texts changed in frames: {})",
            s.frames,
            ms(s.total_sum) / n,
            ms(s.total_max),
            passes,
            s.tree_rebuilds,
            s.layout_computes,
            s.text_relayouts,
            s.nodes_animated as f64 / n,
            s.nodes_moving as f64 / n,
            s.nodes_still as f64 / n,
            s.nodes_drawn as f64 / n,
            s.entries_copied as f64 / n,
            texts
        );
        *s = Stats::default();
    }
}

/// Logs which nodes' customizations changed since the previous rebuild, to see what keeps the
/// resolved-tree cache from hitting. Only with timing on, at most once a second.
pub(crate) fn log_changed_customizations(customizations: &RenderCustomizations) {
    if !enabled() {
        return;
    }
    static PREVIOUS: OnceLock<Mutex<(HashMap<String, String>, Option<Instant>)>> = OnceLock::new();
    let Ok(mut prev) = PREVIOUS.get_or_init(|| Mutex::new((HashMap::new(), None))).lock() else {
        return;
    };
    let current: HashMap<String, String> =
        customizations.iter().map(|(k, v)| (k.clone(), format!("{v:?}"))).collect();
    let due = prev.1.is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
    if due && !prev.0.is_empty() {
        let mut changed: Vec<String> = current
            .iter()
            .filter(|(k, v)| prev.0.get(*k) != Some(*v))
            .map(|(k, v)| format!("{k}: {}", v.chars().take(160).collect::<String>()))
            .collect();
        changed.extend(prev.0.keys().filter(|k| !current.contains_key(*k)).map(|k| format!("{k}: removed")));
        changed.sort();
        log::info!("pre-render tree rebuild, changed customizations: {changed:?}");
        prev.1 = Some(Instant::now());
    }
    prev.0 = current;
}
