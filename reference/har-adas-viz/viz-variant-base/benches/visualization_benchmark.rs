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

#![allow(missing_docs)]
//! Benchmarks for visualization performance.

#[path = "../tests/common/mod.rs"]
mod common;

use criterion::{criterion_group, criterion_main, Criterion};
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

/// Core benchmark suite for `viz-variant-base` performance.
fn bench_visualization(c: &mut Criterion) {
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

    let signals = FilteredVehicleSignals {
        speed: 45.0,
        steering_angle: 0.0,
        lanes: oem_signals_reference::models::adas::RoadLanes {
            lanes: vec![lane],
            lines: vec![LaneBoundary::new(points1, 0.2), LaneBoundary::new(points2, 0.2)],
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

    c.bench_function("visualization_function_lateral_engaged", |b| {
        b.iter(|| {
            frame_context.skip_gl_upload = false;
            frame_context.begin_frame();
            let mut frame = viz_framework::Frame::new(&mut renderer, &mut frame_context);
            visualization_function(
                &mut frame,
                &signals,
                &assets,
                &blindspots,
                Duration::from_secs_f32(1.0),
                &mut state,
                1.0, // lane_keep_available
                1.0, // lane_keep_active
            );
            // We just want to measure generation, no rendering
            drop(frame);
        })
    });

    c.bench_function("visualization_tessellation_only", |b| {
        b.iter(|| {
            frame_context.skip_gl_upload = true;
            frame_context.begin_frame();
            let mut frame = viz_framework::Frame::new(&mut renderer, &mut frame_context);
            visualization_function(
                &mut frame,
                &signals,
                &assets,
                &blindspots,
                Duration::from_secs_f32(1.0),
                &mut state,
                1.0, // lane_keep_available
                1.0, // lane_keep_active
            );
            drop(frame);
        })
    });
}

criterion_group!(benches, bench_visualization);
criterion_main!(benches);
