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
//! `REPORT_EVERY` frames with the average and the maximum of each pass in milliseconds, and
//! one line a frame for the `TRACED_AFTER_REBUILD` frames after the tree was built again or
//! patched.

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
/// After a frame that built the tree again, this many frames are logged one by one: what a
/// rebuild costs is in the frames after it as well (subtrees kept still and kept entries
/// start anew).
const TRACED_AFTER_REBUILD: u32 = 40;

/// The frames still to log one by one (`TRACED_AFTER_REBUILD`).
static TRACED_LEFT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn traced_left() -> u32 {
    TRACED_LEFT.load(std::sync::atomic::Ordering::Relaxed)
}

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
    copy_time: Duration,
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
    /// The time the display list pass took to copy them, with timing on.
    static COPY_TIME: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// The walks of a whole tree for its nodes around live content, of all frames.
    static LIVE_WALKS: Cell<u32> = const { Cell::new(0) };
}

/// The display list pass walks the whole tree for its nodes around live content.
pub(crate) fn live_walk() {
    LIVE_WALKS.with(|walks| walks.set(walks.get() + 1));
}

/// The walks of a whole tree for its nodes around live content that this thread made.
#[cfg(test)]
pub(crate) fn live_walks() -> u32 {
    LIVE_WALKS.with(Cell::get)
}

/// With timing on, logs once which node the picture `id` is: the renderer's statistics
/// (HAR_PICTURE_STATS=1) name pictures by their id.
pub(crate) fn picture_named(id: u32, name: &str) {
    if !enabled() {
        return;
    }
    static NAMED: OnceLock<Mutex<std::collections::HashSet<u32>>> = OnceLock::new();
    let Ok(mut named) = NAMED.get_or_init(Default::default).lock() else { return };
    if named.len() < 512 && named.insert(id) {
        log::info!("picture {id} is {name}");
    }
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

/// The start of a copy of kept entries, with timing on.
pub(crate) fn copy_starts() -> Option<Instant> {
    enabled().then(Instant::now)
}

/// The copy that started at `start` is done.
pub(crate) fn copy_done(start: Option<Instant>) {
    if let Some(start) = start {
        COPY_TIME.with(|time| time.set(time.get() + start.elapsed()));
    }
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

/// The time the layout's measure callback took since the last `layout_done`, in nanoseconds,
/// and its calls.
static MEASURED: (std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU32) =
    (std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicU32::new(0));

/// The start of a layout computation, or of a part of one, with timing on.
pub(crate) fn layout_starts() -> Option<Instant> {
    enabled().then(Instant::now)
}

/// The time since `start`, with timing on.
pub(crate) fn layout_part_done(start: Option<Instant>) -> Duration {
    start.map_or(Duration::ZERO, |start| start.elapsed())
}

/// The layout's measure callback that started at `start` measured a text.
pub(crate) fn text_measured(start: Option<Instant>) {
    use std::sync::atomic::Ordering::Relaxed;
    if let Some(start) = start {
        MEASURED.0.fetch_add(start.elapsed().as_nanos() as u64, Relaxed);
        MEASURED.1.fetch_add(1, Relaxed);
    }
}

/// A layout computation that started at `start` is done: `what` was laid out with `count`
/// nodes, `visited` of the time went into giving the nodes to the layout manager. Logs where
/// the time went: the nodes, the manager's computation, and of that measuring texts.
pub(crate) fn layout_done(what: &str, count: usize, start: Option<Instant>, visited: Duration) {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(start) = start else { return };
    let total = start.elapsed();
    let measured = Duration::from_nanos(MEASURED.0.swap(0, Relaxed));
    let calls = MEASURED.1.swap(0, Relaxed);
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    if ms(total) < 5.0 {
        return;
    }
    log::info!(
        "layout of {what} ({count} nodes) ms: total {:.1} = the nodes given to the manager {:.1} + computed {:.1}, of it {:.1} measuring texts in {calls} calls",
        ms(total),
        ms(visited),
        ms(total.saturating_sub(visited)),
        ms(measured)
    );
}

thread_local! {
    /// The frames of this thread that patched the tree they kept.
    static TREES_PATCHED: Cell<u32> = const { Cell::new(0) };
}

/// The frame changed the kept tree in place: `lists` nodes got other items, `names` are all
/// that changed. Counted also with timing off; with it on, the frames after it are logged as
/// after a rebuild.
pub(crate) fn tree_patched<'n>(names: impl Iterator<Item = &'n String>, lists: usize) {
    TREES_PATCHED.with(|trees| trees.set(trees.get() + 1));
    if enabled() {
        TRACED_LEFT.store(TRACED_AFTER_REBUILD, std::sync::atomic::Ordering::Relaxed);
        let mut names: Vec<&String> = names.collect();
        names.sort();
        log::info!("pre-render tree patched, {lists} lists replaced: {names:?}");
    }
}

/// The frames of this thread that patched the tree they kept.
#[cfg(test)]
pub(crate) fn trees_patched() -> u32 {
    TREES_PATCHED.with(Cell::get)
}

/// The parts of a frame as the reducer sees it, in their order.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    /// The presenter: the application state onto the UI model.
    Present,
    /// The UI model makes the customizations of the frame.
    Apply,
    /// The copy of the customizations for the external renderers.
    External,
    /// `PreRenderer::new`.
    Setup,
    /// `PreRenderer::render`: the passes that `FrameTimer` times.
    Render,
    /// The pre-renderer is dropped, and the customizations with it.
    Drop,
    /// The frame goes to the looper.
    Send,
}

const PARTS: usize = 7;
const PART_NAMES: [&str; PARTS] =
    ["present", "apply", "for external renderers", "setup", "render", "drop", "send"];

thread_local! {
    /// When the last part of the frame this thread makes ended.
    static PART_LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The time of each part of that frame.
    static PART_TIMES: Cell<[Duration; PARTS]> = const { Cell::new([Duration::ZERO; PARTS]) };
}

/// Ends `part` of the frame: the time since the part before is charged to it. A no-op when
/// timing is off.
pub(crate) fn part_done(part: Part) {
    let Some(last) = PART_LAST.with(Cell::get) else { return };
    let now = Instant::now();
    PART_TIMES.with(|times| {
        let mut parts = times.get();
        parts[part as usize] += now - last;
        times.set(parts);
    });
    PART_LAST.with(|last| last.set(Some(now)));
}

/// Times what the reducer waits for between two frames of an animation, and the frame as
/// the reducer sees it (presenting, the customizations, `PreRenderer::render`, sending).
/// Logged as averages every 30 frames. All methods are no-ops when timing is off.
#[derive(Default)]
pub(crate) struct WaitTimer {
    sent: Option<Instant>,
    dirty: Option<Instant>,
    started: Option<Instant>,
    frames: u32,
    /// The sums of: the wait for the action that asks for the frame, the wait for a render
    /// token after it, the frame.
    sums: [Duration; 3],
    /// The sums of the parts of the frame.
    parts: [Duration; PARTS],
}

impl WaitTimer {
    /// A wait longer than this is no wait between the frames of an animation: nothing moved.
    const IDLE: Duration = Duration::from_millis(200);

    /// The state asks for a frame.
    pub(crate) fn dirty(&mut self) {
        if enabled() && self.dirty.is_none() {
            self.dirty = Some(Instant::now());
        }
    }

    /// A render token is there: the frame starts.
    pub(crate) fn frame_starts(&mut self) {
        self.started = enabled().then(Instant::now);
        PART_LAST.with(|last| last.set(self.started));
        PART_TIMES.with(|times| times.set([Duration::ZERO; PARTS]));
    }

    /// The frame was sent to the looper.
    pub(crate) fn frame_sent(&mut self) {
        let (Some(started), Some(dirty)) = (self.started.take(), self.dirty.take()) else {
            return;
        };
        part_done(Part::Send);
        let now = Instant::now();
        let for_action = self.sent.map(|sent| dirty.saturating_duration_since(sent));
        self.sent = Some(now);
        if traced_left() > 0 {
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            let parts = PART_TIMES.with(Cell::get);
            let parts = (0..PARTS)
                .map(|part| format!("{} {:.1}", PART_NAMES[part], ms(parts[part])))
                .collect::<Vec<_>>()
                .join(", ");
            log::info!(
                "after a rebuild, the reducer's frame ms: waited for the action {:.1}, for a token {:.1}, frame {:.1} = {parts}",
                for_action.map_or(0.0, ms),
                ms(started.saturating_duration_since(dirty)),
                ms(now - started)
            );
        }
        let Some(for_action) = for_action.filter(|wait| *wait < Self::IDLE) else { return };
        self.frames += 1;
        self.sums[0] += for_action;
        self.sums[1] += started.saturating_duration_since(dirty);
        self.sums[2] += now - started;
        for (sum, part) in self.parts.iter_mut().zip(PART_TIMES.with(Cell::get)) {
            *sum += part;
        }
        if self.frames < REPORT_EVERY {
            return;
        }
        let ms = |sum: Duration| sum.as_secs_f64() * 1000.0 / REPORT_EVERY as f64;
        let parts = (0..PARTS)
            .map(|part| format!("{} {:.1}", PART_NAMES[part], ms(self.parts[part])))
            .collect::<Vec<_>>()
            .join(", ");
        log::info!(
            "reducer ms a frame over {REPORT_EVERY} frames: waited for the action {:.1}, for a token {:.1}, frame {:.1} = {parts}",
            ms(self.sums[0]),
            ms(self.sums[1]),
            ms(self.sums[2])
        );
        self.frames = 0;
        self.sums = [Duration::ZERO; 3];
        self.parts = [Duration::ZERO; PARTS];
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
        COPY_TIME.with(|time| time.set(Duration::ZERO));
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
        if rebuilt {
            TRACED_LEFT.store(TRACED_AFTER_REBUILD, std::sync::atomic::Ordering::Relaxed);
        }
        let left = traced_left();
        if left > 0 {
            TRACED_LEFT.store(left - 1, std::sync::atomic::Ordering::Relaxed);
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            let passes = (0..PASSES)
                .map(|i| format!("{} {:.1}", NAMES[i], ms(self.passes[i])))
                .collect::<Vec<_>>()
                .join(", ");
            log::info!(
                "after a rebuild, frame {}: total {:.1} = {passes} (tree rebuilt {rebuilt}, layout computed {relaid}, texts relaid {texts_relaid}, nodes animated {}, of them moving {} and in still subtrees {}, nodes drawn {}, entries copied {})",
                TRACED_AFTER_REBUILD - left,
                ms(total),
                nodes_animated(),
                nodes_moving(),
                nodes_still(),
                nodes_drawn(),
                entries_copied_in_frame()
            );
        }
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
        s.copy_time += COPY_TIME.with(Cell::get);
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
            "pre-render ms avg/max over {} frames: total {:.1}/{:.1}, {} (tree rebuilt {}, layout computed {}, texts relaid {}, nodes animated a frame {:.0}, of them moving {:.0} and in still subtrees {:.0}, nodes drawn a frame {:.0}, entries copied a frame {:.0} in {:.1} ms, texts changed in frames: {})",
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
            ms(s.copy_time) / n,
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
