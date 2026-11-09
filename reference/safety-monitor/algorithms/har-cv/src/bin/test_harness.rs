/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! CV Robustness Test Harness
//!
//! A standalone tool that automates the "Composite -> Capture -> Detect" pipeline.

use anyhow::{bail, Context, Result};
use har_cv::{CvProcessor, Watcher, WatcherTask};
use har_screencap::{DisplayBuffer, DrmFourcc, Rect};
use image::{imageops, RgbaImage};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

#[derive(Deserialize, Debug)]
struct TestSuite {
    scenes: Vec<TestScene>,
}

#[derive(Deserialize, Debug)]
struct TestScene {
    name: String,
    background: String,
    telltales: Vec<TelltalePlacement>,
}

#[derive(Deserialize, Debug)]
struct TelltalePlacement {
    name: String,
    template_path: String,
    x: u32,
    y: u32,
    opacity: f32,
    cv_task: WatcherTask,
}

struct Harness {
    test_data_dir: PathBuf,
}

impl Harness {
    fn new(test_data_dir: PathBuf) -> Self {
        Self { test_data_dir }
    }

    fn run_scene(&mut self, scene: &TestScene) -> Result<bool> {
        println!("Running Scene: {}", scene.name);

        // 1. Load Background
        let bg_path = self.test_data_dir.join(&scene.background);
        let mut composite = image::open(&bg_path)
            .with_context(|| format!("Failed to load background: {:?}", bg_path))?
            .to_rgba8();

        let (width, height) = composite.dimensions();
        println!("  Background size: {}x{}", width, height);

        let mut watchers = Vec::new();

        // 2. Layer Telltales
        for placement in &scene.telltales {
            let template_path = self.test_data_dir.join(&placement.template_path);
            let mut template = image::open(&template_path)
                .with_context(|| format!("Failed to load template: {:?}", template_path))?
                .to_rgba8();

            println!("  Layering {} at ({}, {})", placement.name, placement.x, placement.y);

            // Apply opacity if needed (simple alpha multiplication)
            if placement.opacity < 1.0 {
                for pixel in template.pixels_mut() {
                    pixel[3] = (pixel[3] as f32 * placement.opacity) as u8;
                }
            }

            imageops::overlay(&mut composite, &template, placement.x as i64, placement.y as i64);

            watchers.push(Watcher {
                id: placement.name.clone(),
                roi: Rect {
                    x: placement.x,
                    y: placement.y,
                    width: template.width(),
                    height: template.height(),
                },
                task: placement.cv_task.clone(),
            });
        }

        // 3. Convert to DisplayBuffer
        // The safety monitor treats Argb8888 as RGBA in its internal processing for some platforms.
        let buffer = self.create_display_buffer(composite, DrmFourcc::Argb8888)?;

        // 4. Run Detection
        let mut processor = CvProcessor::new(watchers);
        let results = processor.process(&buffer)?;

        let mut all_passed = true;
        for res in results {
            println!(
                "  Result for {}: {}",
                res.watcher_id,
                if res.is_matched { "PASS" } else { "FAIL" }
            );
            if !res.is_matched {
                all_passed = false;
                for (k, v) in res.metadata {
                    println!("    {}: {}", k, v);
                }
            }
        }

        Ok(all_passed)
    }

    fn create_display_buffer(&self, img: RgbaImage, format: DrmFourcc) -> Result<DisplayBuffer> {
        let (width, height) = img.dimensions();
        let data = img.into_raw();

        Ok(DisplayBuffer::new(data, width as usize, height as usize, format, None, 0))
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        println!("Usage: har_cv_test_harness <test_data_dir> <test_suite.json>");
        bail!("Missing arguments");
    }

    let test_data_dir = PathBuf::from(&args[1]);
    let suite_path = PathBuf::from(&args[2]);

    let suite_content = fs::read_to_string(&suite_path)?;
    let suite: TestSuite = serde_json::from_str(&suite_content)?;

    let mut harness = Harness::new(test_data_dir);

    let mut total_passed = 0;
    for scene in &suite.scenes {
        if harness.run_scene(scene)? {
            total_passed += 1;
        }
    }

    println!("Total Passed: {}/{}", total_passed, suite.scenes.len());

    if total_passed == suite.scenes.len() {
        Ok(())
    } else {
        bail!("Some tests failed")
    }
}
