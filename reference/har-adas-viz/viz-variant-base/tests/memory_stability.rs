// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Memory stability and resource tracking tests for `viz-variant-base`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct TrackingAllocator {
    allocations: AtomicUsize,
}

impl TrackingAllocator {
    const fn new() -> Self {
        Self { allocations: AtomicUsize::new(0) }
    }

    fn reset(&self) {
        self.allocations.store(0, Ordering::SeqCst);
    }

    fn get(&self) -> usize {
        self.allocations.load(Ordering::SeqCst)
    }
}

static TRACKING_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// SAFETY: This implementation of GlobalAlloc is safe because it directly delegates to
// the System allocator, which is itself safe.
unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.allocations.fetch_add(1, Ordering::SeqCst);
        if TRACKING_ENABLED.load(Ordering::SeqCst) {
            TRACKING_ENABLED.store(false, Ordering::SeqCst);
            let bt = std::backtrace::Backtrace::capture();
            println!("ALLOC: {} bytes\n{}", layout.size(), bt);
            TRACKING_ENABLED.store(true, Ordering::SeqCst);
        }
        System.alloc(layout)
    }

    // SAFETY: This implementation is safe because it delegates directly to the
    // system allocator (`System`). The safety contract of `GlobalAlloc::dealloc`,
    // which must be upheld by the caller, matches the requirements of `System::dealloc`.
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator::new();

mod common;

use oem_signals_reference::models::adas::{LaneBoundary, LaneSurface};
use oem_signals_reference::models::core::Blindspots;
use oem_signals_reference::FilteredVehicleSignals;
use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;
use viz_framework::Color;
use viz_variant_base::{
    update_assets, visualization_function, EgoCustomizations, VisualizationAssets,
    VisualizationState,
};

use common::{create_headless_renderer, get_adas_asset_base, get_ego_model};

#[allow(unreachable_code)]
fn main() {
    // TODO: Re-enable once the asset pipeline generates uncompressed KTX2 files instead of basislz.
    return;
    let width = 512;
    let height = 300;
    let (mut renderer, _gl_context, _gl_surface, _window, _event_loop) =
        create_headless_renderer(width, height);

    let base = get_adas_asset_base();
    let models = renderer
        .load_model_collection(io::BufReader::new(
            File::open(base.join("run/road_scene/visualization.modelcollection")).unwrap(),
        ))
        .unwrap();

    let mut assets = VisualizationAssets::new(&mut renderer, models).unwrap();
    let mut state = VisualizationState::new(get_ego_model());
    state.background_color = Color::from_u8s(240, 240, 240, 255);
    state.ego_customizations = EgoCustomizations::new();

    let x1 = -1.5;
    let x2 = 1.5;
    let points1: Vec<(f32, f32)> = vec![(x1, 0.0), (x1, 15.0), (x1, 30.0), (x1, 45.0)];
    let points2: Vec<(f32, f32)> = vec![(x2, 0.0), (x2, 15.0), (x2, 30.0), (x2, 45.0)];
    let mut lane = LaneSurface::new(points1.clone(), points2.clone());
    lane.color = Color::from_u8s(0, 0, 255, 255);

    let mut signals = FilteredVehicleSignals {
        speed: 45.0,
        steering_angle: 0.0,
        lanes: oem_signals_reference::models::adas::RoadLanes {
            lanes: vec![lane],
            lines: vec![
                LaneBoundary::new(points1.clone(), 0.2),
                LaneBoundary::new(points2.clone(), 0.2),
            ],
            front_lane_view_range: 50.0,
            rear_lane_view_range: 0.0,
            ..Default::default()
        },
        objects: vec![],
        shift_state: oem_signals_reference::models::core::ShiftState::D,
        ..Default::default()
    };
    let blindspots = Blindspots::default();

    update_assets(&mut assets, &mut renderer, &[], &[], 0.0);

    let mut frame_context = viz_framework::frame::FrameContext::new();

    // Warm-up phase to allocate buffers
    for i in 0..100 {
        let offset = (i as f32) * 0.1;
        let mut p1 = points1.clone();
        for p in &mut p1 {
            p.1 += offset;
        }
        let mut p2 = points2.clone();
        for p in &mut p2 {
            p.1 += offset;
        }

        signals.lanes.lines[0] = LaneBoundary::new(p1.clone(), 0.2);
        signals.lanes.lines[1] = LaneBoundary::new(p2.clone(), 0.2);
        signals.lanes.lanes[0] = LaneSurface::new(p1, p2);

        frame_context.begin_frame();
        let mut frame = viz_framework::Frame::new(&mut renderer, &mut frame_context);
        visualization_function(
            &mut frame,
            &signals,
            &assets,
            &blindspots,
            Duration::from_secs_f32(0.016),
            &mut state,
            1.0,
            1.0,
        );
        drop(frame);
    }

    // Now track allocations
    ALLOCATOR.reset();

    for i in 0..100 {
        if i == 0 {
            TRACKING_ENABLED.store(true, Ordering::SeqCst);
        } else {
            TRACKING_ENABLED.store(false, Ordering::SeqCst);
        }
        let offset = (i as f32) * 0.05;
        for p in &mut signals.lanes.lines[0].spline {
            p.1 += offset;
        }
        for p in &mut signals.lanes.lines[1].spline {
            p.1 += offset;
        }
        for p in &mut signals.lanes.lanes[0].left_spline {
            p.1 += offset;
        }
        for p in &mut signals.lanes.lanes[0].right_spline {
            p.1 += offset;
        }

        frame_context.begin_frame();
        let mut frame = viz_framework::Frame::new(&mut renderer, &mut frame_context);
        visualization_function(
            &mut frame,
            &signals,
            &assets,
            &blindspots,
            Duration::from_secs_f32(0.016),
            &mut state,
            1.0,
            1.0,
        );
        drop(frame);
    }

    let allocations_during_steady_state = ALLOCATOR.get();
    let frames = 100;
    let allocations_per_frame = allocations_during_steady_state / frames;

    println!(
        "Total Allocations: {} ({} per frame)",
        allocations_during_steady_state, allocations_per_frame
    );

    // We currently allocate ~0 objects per frame due to zero-allocation architecture.
    // This gate ensures it doesn't get worse.
    let baseline_max = 0;
    assert!(
        allocations_per_frame <= baseline_max,
        "Memory allocations exceeded baseline! Expected <= {} per frame, got {}",
        baseline_max,
        allocations_per_frame
    );
}
