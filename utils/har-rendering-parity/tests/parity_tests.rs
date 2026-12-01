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

use har_platform_api::looper::{DisplayId, Looper, LooperOptions};
/// Hermetic visual regression test suite for HAR rendering.
///
/// These tests execute fully offline (hermetically) using pre-downloaded design layout
/// documents and figma screenshots checked into the `test_data/` directory. They run on
/// the host using Mesa's EGL headless drivers to render HAR outputs and verify them
/// pixel-by-pixel.
use har_rendering_parity::har_screenshot::{render_to_screenshot, LooperImpl};
use har_rendering_parity::renderer_setup::RendererManager;
use har_rendering_parity::tests::ParityTest;
use har_rendering_parity::tests::TESTS;
use image::GenericImageView;
use std::collections::HashMap;
use std::path::PathBuf;

/// The SSIM structural similarity threshold for visual regression
/// verification.
///
/// We set the threshold to `0.985` rather than `0.99` or higher because the
/// reference golden screenshots are generated on physical host GPU
/// hardware (which scores closer to the ideal Figma reference screenshots),
/// whereas headless test environments (such as sandboxed CI runs via the
/// `busytown/cargo.bash` script) force software rendering using Mesa's
/// `llvmpipe` driver.
///
/// Small subpixel variations in software-rasterized antialiasing (MSAA 4x)
/// compared to hardware GPU-rasterized antialiasing (particularly on thin
/// edges and diagonal strokes, e.g., in `layout_test_stuff` and
/// `shadows_test_strokes`) cause slight structural differences yielding
/// SSIM scores between `0.985` and `0.989`. Setting the threshold to
/// `0.985` keeps the check extremely strict while preventing false
/// regression failures on software drivers.
const PARITY_THRESHOLD: f64 = 0.985;

/// Locates the local hermetic test assets directory.
///
/// The path varies depending on the build system:
/// - Cargo (desktop target) runs the binary with CARGO_MANIFEST_DIR.
/// - Soong (Android host target) copies test assets to a specific run directory,
///   exposing them directly in the working directory of the test runner.
fn get_test_data_dir() -> PathBuf {
    #[cfg(not(soong))]
    {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("test_data")
    }
    #[cfg(soong)]
    {
        PathBuf::from("test_data")
    }
}

fn run_hermetic_test(
    looper: &mut LooperImpl<RendererManager>,
    test: &ParityTest,
) -> Result<(), String> {
    let test_data_dir = get_test_data_dir();
    let dcf_path = test_data_dir.join("design_docs").join(test.design_filename());
    let golden_path = test_data_dir.join("goldens").join(test.image_filename());

    if !dcf_path.exists() {
        return Err(format!("DCF file not found: {:?}", dcf_path));
    }
    if !golden_path.exists() {
        return Err(format!("Golden file not found: {:?}", golden_path));
    }

    // Create a unique temporary directory for this test case execution
    // to prevent conflicts with parallel test runs or other processes.
    let temp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let temp_output_path = temp_dir.path().join(test.image_filename());

    // 1. Render current HAR output
    render_to_screenshot(looper, &dcf_path, &temp_output_path, test)
        .map_err(|e| format!("Rendering failed: {:?}", e))?;

    // 2. Perform comparison
    let current_img = image::open(&temp_output_path).map_err(|e| e.to_string())?;
    let golden_img = image::open(&golden_path).map_err(|e| e.to_string())?;

    if current_img.dimensions() != golden_img.dimensions() {
        // Prevent deletion on failure so developers can inspect the incorrect render.
        let path = temp_dir.keep();
        return Err(format!(
            "Dimensions do not match golden. Failed output preserved at: {:?}",
            path.join(test.image_filename())
        ));
    }

    let comparison =
        image_compare::rgba_hybrid_compare(&current_img.to_rgba8(), &golden_img.to_rgba8())
            .map_err(|e| format!("SSIM comparison failed: {:?}", e))?;

    let diff_score = comparison.score;

    if diff_score >= PARITY_THRESHOLD {
        return Ok(());
    }

    // Try progression check against Figma reference
    let figma_path = test_data_dir.join("figma_screenshots").join(test.image_filename());
    if figma_path.exists() {
        let figma_img = image::open(&figma_path).map_err(|e| e.to_string())?;

        // Ensure dimensions match for comparison
        if current_img.dimensions() == figma_img.dimensions() {
            let new_figma_comp =
                image_compare::rgba_hybrid_compare(&current_img.to_rgba8(), &figma_img.to_rgba8())
                    .map_err(|e| format!("New SSIM figma comparison failed: {:?}", e))?;
            let old_figma_comp =
                image_compare::rgba_hybrid_compare(&golden_img.to_rgba8(), &figma_img.to_rgba8())
                    .map_err(|e| format!("Old SSIM figma comparison failed: {:?}", e))?;

            let new_figma_score = new_figma_comp.score;
            let old_figma_score = old_figma_comp.score;

            if new_figma_score > old_figma_score {
                println!(
                    "Progression detected for {}: SSIM score improved from \
                     {:.5} to {:.5} compared to Figma.",
                    test.name, old_figma_score, new_figma_score
                );

                if std::env::var("UPDATE_GOLDENS").is_ok() {
                    println!("Updating golden image for {}...", test.name);
                    std::fs::copy(&temp_output_path, &golden_path).map_err(|e| e.to_string())?;
                }
                return Ok(());
            } else {
                let path = temp_dir.keep();
                return Err(format!(
                    "Visual regression for {}: SSIM score got worse (from \
                     {:.5} to {:.5}) compared to Figma (diff score to \
                     golden: {:.5}). Failed output preserved at: {:?}",
                    test.name,
                    old_figma_score,
                    new_figma_score,
                    diff_score,
                    path.join(test.image_filename())
                ));
            }
        }
    }
    let path = temp_dir.keep();
    Err(format!(
        "Visual regression: SSIM score {:.5} is below threshold {:.3} and \
         no figma reference progression detected. Failed output preserved at: {:?}",
        diff_score,
        PARITY_THRESHOLD,
        path.join(test.image_filename())
    ))
}

#[test]
fn test_all_layout_parity_goldens() {
    // Initialize looper once with a large FBO (4096x4096).
    // The looper will be dynamically resized for each test case.
    let display_id = DisplayId::new(0);
    let looper_options = LooperOptions {
        display_id: Some(display_id),
        display_params: HashMap::new(),
        width: 4096,
        height: 4096,
        dpi: 160.0f32,
        root_node_id: "root".to_string(),
        take_screenshots: true,
        driverui_health_node_id: String::new(),
    };
    let mut looper =
        LooperImpl::new(looper_options, RendererManager, |_| {}).expect("Failed to create looper");

    let mut failures = Vec::new();

    for test in TESTS.iter() {
        println!("Running layout parity test: {} ...", test.name);
        let mut retries = 3;
        loop {
            match run_hermetic_test(&mut looper, test) {
                Ok(()) => {
                    break;
                }
                Err(e) => {
                    if retries > 0 {
                        retries -= 1;
                    } else {
                        failures.push((test.name, e));
                        break;
                    }
                }
            }
        }
    }

    // SAFETY: To bypass a known segmentation fault in the NVIDIA OpenGL driver during context
    // destruction, we explicitly leak the looper using `std::mem::forget` instead of dropping it.
    std::mem::forget(looper);

    if !failures.is_empty() {
        let mut error_msg = format!("{} layout parity tests failed:\n", failures.len());
        for (name, err) in failures {
            error_msg.push_str(&format!("  - {}: {}\n", name, err));
        }
        eprintln!("{}", error_msg);
        use std::io::Write;
        let _ = std::io::stderr().flush();
        unsafe {
            libc::_exit(1);
        }
    } else {
        unsafe {
            libc::_exit(0);
        }
    }
}
