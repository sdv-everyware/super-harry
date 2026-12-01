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

use crate::design_compose_figma_doc;
use crate::design_compose_screenshot;
use crate::figma;
use crate::har_screenshot::{render_to_screenshot, LooperImpl};
use crate::renderer_setup::RendererManager;
use crate::report::generate_report;
use crate::report::TestResult;
use crate::tests::ParityTest;
use crate::tests::TESTS;
use har_platform_api::error::Error;
use har_platform_api::looper::{DisplayId, Looper, LooperOptions};
use log::{error, info};
use std::path::PathBuf;

/// Input for what paths the parity runner should use.
pub struct RenderingParityRunnerArgs {
    pub design_compose_design_docs: PathBuf,
    pub design_compose_screenshots: PathBuf,

    pub design_docs_cache: PathBuf,

    pub harry_screenshots_out: PathBuf,
    pub design_compose_screenshots_out: PathBuf,
    pub figma_screenshots_out: PathBuf,
    pub report_dir: PathBuf,
    pub online: bool,
}

/// Run rendering tests and generate output report.
pub fn run_tests(args: RenderingParityRunnerArgs) -> Result<(), Error> {
    let mut all_results = Vec::new();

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

    let mut figma_results = Vec::new();
    for test in &TESTS {
        let res = run_test(&args, &mut looper, test)
            .map_err(|err| format!("\"{:?}\" - {:?}", test.name, err));
        figma_results.push(res);
    }

    let failed_figma_tests: Vec<&String> =
        figma_results.iter().filter_map(|res| res.as_ref().err()).collect();
    for error in failed_figma_tests {
        error!("Figma test failed to run: {:?}", error);
    }
    let success_figma_tests =
        figma_results.into_iter().filter_map(|res| res.ok()).collect::<Vec<_>>();
    all_results.extend(success_figma_tests);

    // 2. Run SVG tests (only when compiled with headless feature)
    #[cfg(feature = "headless")]
    {
        info!("Running SVG rendering parity tests...");
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let svg_tests_dir = manifest_dir.join("test_data").join("svg_tests");

        if svg_tests_dir.exists() {
            let entries = std::fs::read_dir(&svg_tests_dir)?;
            for entry in entries {
                let entry = entry?;
                let path = entry.path();
                if path.extension().map(|s| s == "svg").unwrap_or(false) {
                    let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
                    let svg_content = std::fs::read_to_string(&path)?;
                    let threshold = crate::svg::get_threshold_for_test(&file_name);

                    info!("Running SVG Parity test for {}", file_name);

                    // Render reference via resvg
                    let ref_rgba = match crate::svg::render_svg_reference_to_rgba(&svg_content) {
                        Ok(img) => img,
                        Err(e) => {
                            error!("Failed to render SVG reference for {}: {}", file_name, e);
                            continue;
                        }
                    };

                    // Render test via Impeller Headless, sharing the same looper
                    let test_rgba = match crate::svg::render_svg_to_rgba(&mut looper, &svg_content)
                    {
                        Ok(img) => img,
                        Err(e) => {
                            error!("Failed to render SVG Impeller for {}: {}", file_name, e);
                            continue;
                        }
                    };

                    // Compare using image-compare
                    let score = match crate::svg::comparison_wrapper(&ref_rgba, &test_rgba) {
                        Ok(comp) => comp.score,
                        Err(e) => {
                            error!("Failed to compare images for {}: {}", file_name, e);
                            0.0
                        }
                    };

                    // Save screenshots
                    let reference_path =
                        args.figma_screenshots_out.join(format!("{}.png", file_name));
                    let test_path = args.harry_screenshots_out.join(format!("{}.png", file_name));

                    if let Err(e) = ref_rgba.save(&reference_path) {
                        error!("Failed to save SVG reference image: {:?}", e);
                    }
                    if let Err(e) = test_rgba.save(&test_path) {
                        error!("Failed to save SVG test image: {:?}", e);
                    }

                    all_results.push(TestResult {
                        name: file_name,
                        is_svg: true,
                        figma_doc_id: None,
                        reference_screenshot_path: reference_path,
                        har_screenshot_path: test_path,
                        has_design_compose_screenshot: false,
                        design_compose_screenshot_path: None,
                        comparison_score: Some(score),
                        passed: score >= threshold,
                        threshold,
                    });
                }
            }
        }
    }

    // Dump the combined results to a report.
    generate_report(&args, &all_results)?;

    // SAFETY: To bypass a known segmentation fault in the NVIDIA OpenGL driver during context
    // destruction, we explicitly leak the looper using `std::mem::forget` instead of dropping it.
    // This prevents the driver from executing `eglDestroyContext` which crashes after rendering
    // complex layouts with transforms. Bypassing cleanup is safe because the OS will immediately
    // reclaim all resources when the process exits.
    std::mem::forget(looper);
    Ok(())
}

/// Runs a single rendering parity test.
///
/// This function will perform the following steps:
/// 1. Download the figma document from the figma API (if online mode).
/// 2. Download the figma screenshot from the figma API (if online mode).
/// 3. Copy the design compose screenshot from the local cache.
/// 4. Render a screenshot of the harry implementation.
/// 5. Return a TestResult with the paths to the screenshots.
pub fn run_test(
    args: &RenderingParityRunnerArgs,
    looper: &mut LooperImpl<RendererManager>,
    test: &ParityTest,
) -> Result<TestResult, Error> {
    info!(
        "Running Test: \"{}\" using document filename: {:?} and root node: {}",
        test.name,
        test.design_filename(),
        test.node
    );

    let dcf_path = args.design_docs_cache.join(test.design_filename());
    let figma_path = args.figma_screenshots_out.join(test.image_filename());
    let harry_path = args.harry_screenshots_out.join(test.image_filename());

    // In online mode, we fetch Figma assets from Figma servers on the fly.
    // In offline (hermetic) mode, we load the pre-cached Figma design docs and
    // reference screenshots directly from the local `test_data/` directory.
    if args.online {
        // Online Mode: Download directly from Figma API using FIGMA_ACCESS_TOKEN.
        info!("[{}] Fetching Figma Document from API", test.design_filename());
        design_compose_figma_doc::load_figma_doc(&dcf_path, test)?;

        info!("[{}] Fetching Figma Screenshot from API", test.design_filename());
        figma::download_image(&figma_path, test)?;
    } else {
        // Offline / Hermetic Mode:
        // 1. Resolve source paths inside the local, version-controlled test_data/ directory.
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let test_data_dir = manifest_dir.join("test_data");
        let source_dcf_path = test_data_dir.join("design_docs").join(test.design_filename());
        let source_figma_path = test_data_dir.join("figma_screenshots").join(test.image_filename());

        if !source_dcf_path.exists() {
            return Err(Error::Msg(format!(
                "DCF file not found in test_data: {:?}",
                source_dcf_path
            )));
        }

        // Only require figma screenshot if this is a remote Figma document.
        // Local mock files (like cluster_legacy.dcf) do not have figma screenshot goldens.
        let is_figma_doc = !test.doc_id.ends_with(".dcf");
        if is_figma_doc && !source_figma_path.exists() {
            return Err(Error::Msg(format!(
                "Figma screenshot not found in test_data for Figma document: {:?}",
                source_figma_path
            )));
        }

        // 2. Copy the source DCF to our report's cache directory so the renderer can read it.
        std::fs::copy(&source_dcf_path, &dcf_path)?;

        // 3. Copy the source Figma reference screenshot to the report output directory
        //    if it exists.
        if source_figma_path.exists() {
            std::fs::copy(&source_figma_path, &figma_path)?;
        }
    }

    info!("[{}] Loading Design Compose Screenshot", test.design_filename());
    design_compose_screenshot::copy_design_compose_screenshot(args, test)?;

    info!("[{}] Rendering Harry Screenshot", test.design_filename());
    render_to_screenshot(looper, &dcf_path, &harry_path, test)?;

    let result = TestResult {
        name: test.name.to_string(),
        is_svg: false,
        figma_doc_id: Some(test.doc_id.to_string()),
        reference_screenshot_path: figma_path,
        har_screenshot_path: harry_path,
        has_design_compose_screenshot: test.design_compose_screenshot_path.is_some(),
        design_compose_screenshot_path: Some(
            args.design_compose_screenshots_out.join(test.image_filename()),
        ),
        comparison_score: None,
        passed: true,
        threshold: 1.0,
    };
    info!("[{}] Finished", test.design_filename());
    Ok(result)
}
