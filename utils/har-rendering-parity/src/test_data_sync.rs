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

use clap::Parser;
use har_platform_api::error::Error;
use har_platform_api::looper::{DisplayId, Looper, LooperOptions};
use har_rendering_parity::design_compose_figma_doc;
use har_rendering_parity::figma;
use har_rendering_parity::har_screenshot;
use har_rendering_parity::har_screenshot::LooperImpl;
use har_rendering_parity::renderer_setup::RendererManager;
use har_rendering_parity::tests::TESTS;
use log::LevelFilter;
use simple_logger::SimpleLogger;
use std::fs;
use std::path::PathBuf;

/// Sync Figma designs and screenshots, and render golden screenshots.
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct SyncArgs {
    /// Optional filter to sync only tests whose names contain this substring.
    #[arg(short, long)]
    test: Option<String>,

    /// Optional filter to sync only a specific test index.
    #[arg(short, long)]
    index: Option<usize>,
}

fn main() -> Result<(), Error> {
    SimpleLogger::new().with_level(LevelFilter::Info).env().init().unwrap();

    let args = SyncArgs::parse();

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let test_data_dir = manifest_dir.join("test_data");

    let design_docs_dir = test_data_dir.join("design_docs");
    let figma_screenshots_dir = test_data_dir.join("figma_screenshots");
    let goldens_dir = test_data_dir.join("goldens");

    fs::create_dir_all(&design_docs_dir).expect("Failed to create design_docs dir");
    fs::create_dir_all(&figma_screenshots_dir).expect("Failed to create figma_screenshots dir");
    fs::create_dir_all(&goldens_dir).expect("Failed to create goldens dir");

    // Initialize the headless looper with a large GL context (4096x4096).
    // The looper will be dynamically resized for each test case.
    let display_id = DisplayId::new(0);
    let looper_options = LooperOptions {
        display_id: Some(display_id),
        display_params: std::collections::HashMap::new(),
        width: 4096,
        height: 4096,
        dpi: 160.0f32,
        root_node_id: "root".to_string(),
        take_screenshots: true,
        driverui_health_node_id: String::new(),
    };
    let mut looper = LooperImpl::new(looper_options, RendererManager, |_| {})
        .map_err(|e| Error::from(e.to_string()))?;

    let mut synced_count = 0;
    for (idx, test) in TESTS.iter().enumerate() {
        if let Some(ref filter) = args.test {
            if !test.name.to_lowercase().contains(&filter.to_lowercase()) {
                continue;
            }
        }
        if let Some(index) = args.index {
            if idx != index {
                continue;
            }
        }
        synced_count += 1;

        let dcf_path = design_docs_dir.join(test.design_filename());
        let figma_path = figma_screenshots_dir.join(test.image_filename());
        let golden_path = goldens_dir.join(test.image_filename());

        log::info!("--- Syncing test: {} ---", test.name);

        // 1. Download figma doc.
        if let Err(e) = design_compose_figma_doc::load_figma_doc(&dcf_path, test) {
            log::warn!("Failed to download Figma document for {}: {:?}", test.name, e);
            if !dcf_path.exists() {
                log::error!("DCF file not found locally either. Skipping test sync.");
                continue;
            }
            log::info!("Using cached local DCF.");
        }

        // 2. Download figma reference screenshot.
        if test.design_compose_screenshot_path.is_some() || test.doc_id.len() > 20 {
            // Only try to download if it is a figma doc (avoiding local mock files
            // like cluster_legacy).
            if let Err(e) = figma::download_image(&figma_path, test) {
                log::warn!("Failed to download Figma screenshot for {}: {:?}", test.name, e);
                if !figma_path.exists() {
                    log::warn!("No local Figma reference screenshot cached either.");
                }
            }
        }

        // 3. Render new HAR golden screenshot.
        log::info!("Rendering HAR golden for: {}", test.name);
        if let Err(e) =
            har_screenshot::render_to_screenshot(&mut looper, &dcf_path, &golden_path, test)
        {
            log::error!("Failed to render HAR golden for {}: {:?}", test.name, e);
        }
    }

    log::info!("Parity test data sync finished. Synced {} tests.", synced_count);

    // SAFETY: To bypass a known segmentation fault in the NVIDIA OpenGL driver during context
    // destruction, we explicitly leak the looper using `std::mem::forget` instead of dropping it.
    std::mem::forget(looper);
    Ok(())
}
