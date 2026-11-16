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

//! Per-pass timing of `PreRenderer::render`, for finding where a frame goes on slow CPUs.
//!
//! Off unless the process runs with `HAR_PASS_TIMING=1`. When on, one info line every
//! `REPORT_EVERY` frames with the average and the maximum of each pass in milliseconds, and
//! one for the reducer's phases around the pre-render (`Phase`): the presenter, the model's
//! customizations, the frame's send, the time between frames and how many nodes a frame
//! walks.

use customizations::render_customizations::RenderCustomizations;
use customizations::Customized;
use std::sync::atomic::{AtomicU64, Ordering};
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
    /// The whole time, the resolve pass and the layout pass of those frames.
    text_sum: [Duration; 3],
    text_max: Duration,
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

/// Times one call of `PreRenderer::render`. All methods are no-ops when timing is off.
pub(crate) struct FrameTimer {
    start: Option<Instant>,
    last: Option<Instant>,
    passes: [Duration; PASSES],
    /// The subtrees this frame built again in the kept tree, and the views they replaced.
    updated: Option<(usize, usize)>,
}

impl FrameTimer {
    pub(crate) fn start() -> Self {
        let now = enabled().then(Instant::now);
        Self { start: now, last: now, passes: [Duration::ZERO; PASSES], updated: None }
    }

    /// The frame updated the kept tree in place: it built `subtrees` again, which replaced
    /// `views_replaced` views.
    pub(crate) fn tree_updated(&mut self, subtrees: usize, views_replaced: usize) {
        self.updated = Some((subtrees, views_replaced));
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
        // A frame that built the tree again or updated it is rare and slow: said one by one.
        if rebuilt || self.updated.is_some() {
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            let passes = (0..PASSES)
                .map(|i| format!("{} {:.1}", NAMES[i], ms(self.passes[i])))
                .collect::<Vec<_>>()
                .join(", ");
            match self.updated {
                Some((subtrees, views)) => log::info!(
                    "pre-render tree updated in place: {subtrees} subtree(s) built again, \
                     {views} view(s) replaced, {:.1} ms ({passes}; layout {})",
                    ms(total),
                    if relaid { "computed" } else { "updated" }
                ),
                None => log::info!("pre-render tree built again: {:.1} ms ({passes})", ms(total)),
            }
        }
        let Ok(mut s) = stats().lock() else { return };
        s.frames += 1;
        s.tree_rebuilds += rebuilt as u32;
        s.layout_computes += relaid as u32;
        s.text_relayouts += texts_relaid as u32;
        for (i, d) in self.passes.iter().enumerate() {
            s.sum[i] += *d;
            s.max[i] = s.max[i].max(*d);
        }
        s.total_sum += total;
        s.total_max = s.total_max.max(total);
        if texts_relaid {
            s.text_sum[0] += total;
            s.text_sum[1] += self.passes[Pass::Resolve as usize];
            s.text_sum[2] += self.passes[Pass::Layout as usize];
            s.text_max = s.text_max.max(total);
        }
        if s.frames < REPORT_EVERY {
            return;
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let n = s.frames as f64;
        let passes = (0..PASSES)
            .map(|i| format!("{} {:.1}/{:.1}", NAMES[i], ms(s.sum[i]) / n, ms(s.max[i])))
            .collect::<Vec<_>>()
            .join(", ");
        let texts = s.text_relayouts.max(1) as f64;
        log::info!(
            "pre-render ms avg/max over {} frames: total {:.1}/{:.1}, {} (tree rebuilt {}, layout computed {}, texts relaid {}: total {:.1}/{:.1}, resolve {:.1}, layout {:.1})",
            s.frames,
            ms(s.total_sum) / n,
            ms(s.total_max),
            passes,
            s.tree_rebuilds,
            s.layout_computes,
            s.text_relayouts,
            ms(s.text_sum[0]) / texts,
            ms(s.text_max),
            ms(s.text_sum[1]) / texts,
            ms(s.text_sum[2]) / texts
        );
        *s = Stats::default();
    }
}

/// The reducer's phases of a frame, around `PreRenderer::render` (reducer.rs), in order.
#[derive(Clone, Copy)]
pub(crate) enum Phase {
    /// `Presenter::present`: the state onto the UI model. Runs per batch of actions, so it
    /// may run more than once per frame (the report says how often).
    Present,
    /// `DesignDocument::apply`: the model's fields through their customizers into the table.
    Apply,
    /// `PreRenderer::new`.
    New,
    /// `PreRenderer::render`: the passes of the other line.
    PreRender,
    /// The frame's customizations and helpers dropped.
    Drop,
    /// The display list sent to the looper.
    Send,
}

const PHASES: usize = 6;
const PHASE_NAMES: [&str; PHASES] = ["present", "apply", "new", "pre-render", "drop", "send"];
/// Frames this close together are one animation: the time between them is its frame time.
const IN_A_ROW: Duration = Duration::from_millis(100);
/// The upper bounds of the frame-time buckets: one, two and three periods of a 60 Hz display.
const BUCKETS_MS: [u64; 3] = [18, 35, 52];

#[derive(Default)]
struct ReducerStats {
    frames: u32,
    presents: u32,
    sum: [Duration; PHASES],
    max: [Duration; PHASES],
    last_frame: Option<Instant>,
    in_a_row: u32,
    in_a_row_sum: Duration,
    buckets: [u32; 4],
    entries: u64,
}

fn reducer_stats() -> &'static Mutex<ReducerStats> {
    static STATS: OnceLock<Mutex<ReducerStats>> = OnceLock::new();
    STATS.get_or_init(|| Mutex::new(ReducerStats::default()))
}

/// Nodes the layout pass set bounds on, nodes the animation pass worked on and subtrees it
/// skipped, since the last report.
static NODES_LAID: AtomicU64 = AtomicU64::new(0);
static NODES_ANIMATED: AtomicU64 = AtomicU64::new(0);
static SUBTREES_SKIPPED: AtomicU64 = AtomicU64::new(0);

/// A node got its layout bounds (`DynamicLayout::apply_to_view`).
pub(crate) fn node_laid() {
    if enabled() {
        NODES_LAID.fetch_add(1, Ordering::Relaxed);
    }
}

/// The animation pass worked on a node, or skipped a subtree that is not drawn.
pub(crate) fn node_animated(skipped: bool) {
    if enabled() {
        (if skipped { &SUBTREES_SKIPPED } else { &NODES_ANIMATED }).fetch_add(1, Ordering::Relaxed);
    }
}

/// The start of a phase: None when timing is off.
pub(crate) fn clock() -> Option<Instant> {
    enabled().then(Instant::now)
}

/// Ends a phase that started at `since` (`clock`).
pub(crate) fn phase(phase: Phase, since: Option<Instant>) {
    let Some(since) = since else { return };
    let spent = since.elapsed();
    let Ok(mut s) = reducer_stats().lock() else { return };
    let i = phase as usize;
    s.sum[i] += spent;
    s.max[i] = s.max[i].max(spent);
    if matches!(phase, Phase::Present) {
        s.presents += 1;
    }
}

/// A frame of `entries` display list entries went to the looper.
pub(crate) fn frame_sent(entries: usize) {
    if !enabled() {
        return;
    }
    let now = Instant::now();
    let Ok(mut s) = reducer_stats().lock() else { return };
    s.frames += 1;
    s.entries += entries as u64;
    if let Some(last) = s.last_frame.replace(now) {
        let gap = now - last;
        if gap < IN_A_ROW {
            s.in_a_row += 1;
            s.in_a_row_sum += gap;
            let bucket =
                BUCKETS_MS.iter().position(|ms| gap <= Duration::from_millis(*ms)).unwrap_or(3);
            s.buckets[bucket] += 1;
        }
    }
    if s.frames < REPORT_EVERY {
        return;
    }
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let n = s.frames as f64;
    let phases = (0..PHASES)
        .map(|i| format!("{} {:.1}/{:.1}", PHASE_NAMES[i], ms(s.sum[i]) / n, ms(s.max[i])))
        .collect::<Vec<_>>()
        .join(", ");
    let per_frame = |counter: &AtomicU64| counter.swap(0, Ordering::Relaxed) as f64 / n;
    log::info!(
        "reducer ms avg/max over {} frames: {} ({:.1} presents a frame); frames in a row {}: {:.1} ms apart, <=18 ms {}, <=35 ms {}, <=52 ms {}, more {}; a frame: {:.0} entries, {:.0} nodes laid out, {:.0} animated, {:.0} subtrees skipped",
        s.frames,
        phases,
        s.presents as f64 / n,
        s.in_a_row,
        if s.in_a_row > 0 { ms(s.in_a_row_sum) / s.in_a_row as f64 } else { 0.0 },
        s.buckets[0],
        s.buckets[1],
        s.buckets[2],
        s.buckets[3],
        s.entries as f64 / n,
        per_frame(&NODES_LAID),
        per_frame(&NODES_ANIMATED),
        per_frame(&SUBTREES_SKIPPED),
    );
    let last_frame = s.last_frame;
    *s = ReducerStats { last_frame, ..ReducerStats::default() };
}

/// What of a node's customizations makes harry build its tree again when it changes, each
/// with a hash of its value: the same parts `customization_hashes` puts into the structural
/// hash (keep the two in step; this one is for the log only).
fn structural_parts(collection: &impl Customized) -> Vec<(&'static str, u64)> {
    use std::hash::{Hash, Hasher};
    let hash = |value: &dyn Fn(&mut std::collections::hash_map::DefaultHasher)| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        value(&mut hasher);
        hasher.finish()
    };
    let mut parts = Vec::new();
    if let Some(variant) = collection.get_override() {
        parts.push(("variant", hash(&|h| variant.hash(h))));
    }
    if let Some(list) = collection.get_list_customization() {
        parts.push((
            "list",
            hash(&|h| {
                for item in list.items() {
                    item.unique_id().hash(h);
                    format!("{:?}", item.node_selector()).hash(h);
                    crate::pre_render_cache::customization_hashes(item.render_customization())
                        .structural
                        .hash(h);
                }
            }),
        ));
    }
    if collection.get_text().is_some() {
        parts.push(("a text", 0));
    }
    if let Some(image) = collection.get_image_content() {
        parts.push(("image", hash(&|h| format!("{image:?}").hash(h))));
    }
    if let Some(image) = collection.get_external_image_content() {
        parts.push(("external image", hash(&|h| format!("{image:?}").hash(h))));
    }
    if let Some(size) = collection.get_node_size_override() {
        parts.push(("size", hash(&|h| format!("{size:?}").hash(h))));
    }
    if collection.get_display() == Some(customizations::render_customizations::DisplayState::Gone) {
        parts.push(("gone", 0));
    }
    parts
}

/// What changed in a list between two frames, in words: the number of items, or the first
/// item that is another one, another variant, or has other structural customizations.
fn list_change(
    before: &customizations::render_customizations::ListCustomization,
    now: &customizations::render_customizations::ListCustomization,
) -> String {
    if before.len() != now.len() {
        return format!("{} items, were {}", now.len(), before.len());
    }
    for (index, (was, is)) in before.items().iter().zip(now.items()).enumerate() {
        if was.unique_id() != is.unique_id() {
            return format!("item {index} is '{}', was '{}'", is.unique_id(), was.unique_id());
        }
        if was.node_selector() != is.node_selector() {
            return format!(
                "item {index} '{}' is {:?}, was {:?}",
                is.unique_id(),
                is.node_selector(),
                was.node_selector()
            );
        }
        let inside = changed_parts(Some(was.render_customization()), is.render_customization());
        if let Some(first) = inside.first() {
            return format!("item {index} '{}': {first}", is.unique_id());
        }
    }
    "the same items".to_string()
}

/// The nodes whose structural customizations differ between two frames, each with what
/// differs: "#wifi/networks: list: 7 items, were 6".
fn changed_parts(before: Option<&RenderCustomizations>, now: &RenderCustomizations) -> Vec<String> {
    let mut changed = Vec::new();
    let mut keys: Vec<&String> = now.iter().map(|(key, _)| key).collect();
    if let Some(before) = before {
        keys.extend(
            before.iter().map(|(key, _)| key).filter(|key| now.get(key.as_str()).is_none()),
        );
    }
    keys.sort_unstable();
    for key in keys {
        let was =
            before.and_then(|before| before.get(key)).map(structural_parts).unwrap_or_default();
        let is = now.get(key).map(structural_parts).unwrap_or_default();
        if was == is {
            continue;
        }
        let mut what: Vec<String> = Vec::new();
        for (part, hash) in &is {
            match was.iter().find(|(name, _)| name == part) {
                Some((_, old)) if old == hash => {}
                Some(_) if *part == "list" => {
                    let lists = before
                        .and_then(|before| before.get(key))
                        .and_then(|c| c.get_list_customization())
                        .zip(now.get(key).and_then(|c| c.get_list_customization()));
                    what.push(match lists {
                        Some((before, now)) => format!("list: {}", list_change(before, now)),
                        None => "list".to_string(),
                    });
                }
                Some(_) => what.push(format!("{part} changed")),
                None => what.push(format!("{part} is new")),
            }
        }
        what.extend(
            was.iter()
                .filter(|(part, _)| !is.iter().any(|(name, _)| name == part))
                .map(|(part, _)| format!("{part} is gone")),
        );
        changed.push(format!("{key}: {}", what.join(", ")));
    }
    changed
}

/// Logs why the pre-renderer builds its tree again: `other` when it is not the customizations
/// (the first frame, another root, design tokens or variables), else the nodes whose structural
/// customizations changed since the last frame and what changed in each. Only with timing on.
pub(crate) fn log_rebuild_cause(
    other: Option<&str>,
    before: Option<&RenderCustomizations>,
    now: &RenderCustomizations,
) {
    if !enabled() {
        return;
    }
    if let Some(other) = other {
        log::info!("pre-render tree rebuild: {other}");
        return;
    }
    let changed = changed_parts(before, now);
    let shown: Vec<&str> = changed.iter().take(6).map(String::as_str).collect();
    log::info!(
        "pre-render tree rebuild: {} node(s) changed their structure: {}{}",
        changed.len(),
        shown.join("; "),
        if changed.len() > shown.len() { "; ..." } else { "" }
    );
}
