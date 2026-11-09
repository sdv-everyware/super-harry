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
use crate::har_screenshot::render_to_screenshot;
use crate::report::generate_report;
use crate::report::TestResult;
use crate::tests::ParityTest;
use crate::tests::TESTS;
use har_platform_api::error::Error;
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
}

/// Run rendering tests and generate output report.
pub fn run_tests(args: RenderingParityRunnerArgs) -> Result<(), Error> {
    let results: Vec<Result<TestResult, String>> = TESTS
        .iter()
        .map(|test| run_test(&args, test).map_err(|err| format!("\"{:?}\" - {:?}", test.name, err)))
        .collect();

    let failed_tests: Vec<&String> = results.iter().filter_map(|res| res.as_ref().err()).collect();
    for error in failed_tests {
        error!("Test failed to run: {:?}", error);
    }
    let success_tests = results.into_iter().filter_map(|res| res.ok()).collect();

    // Dump the results to a report.
    generate_report(&args, &success_tests)?;
    Ok(())
}

/// Run a single rendering parity test.
///
/// This function will perform the following steps:
/// 1. Download the figma document from the figma API.
/// 2. Download the figma screenshot from the figma API.
/// 3. Copy the design compose screenshot from the local cache.
/// 4. Render a screenshot of the harry implementation.
/// 5. Return a TestResult with the paths to the screenshots.
pub fn run_test(args: &RenderingParityRunnerArgs, test: &ParityTest) -> Result<TestResult, Error> {
    info!(
        "Running Test: \"{}\" using document filename: {:?} and root node: {}",
        test.name,
        test.design_filename(),
        test.node
    );

    info!("[{}] Loading Design Compose Document", test.design_filename());
    design_compose_figma_doc::load_figma_doc(args, test)?;

    info!("[{}] Loading Design Compose Screenshot", test.design_filename());
    design_compose_screenshot::copy_design_compose_screenshot(args, test)?;

    info!("[{}] Loading Figma Screenshot", test.design_filename());
    figma::download_image(args, test)?;

    info!("[{}] Rendering Harry Screenshot", test.design_filename());
    render_to_screenshot(args, test)?;

    let result = TestResult {
        test: test.clone(),
        har_screenshot_path: args.harry_screenshots_out.join(test.image_filename()),
        has_design_compose_screenshot: test.design_compose_screenshot_path.is_some(),
        design_compose_screenshot_path: args
            .design_compose_screenshots_out
            .join(test.image_filename()),
        figma_screenshot_path: args.figma_screenshots_out.join(test.image_filename()),
    };
    info!("[{}] Finished", test.design_filename());
    Ok(result)
}
