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

use crate::runner::RenderingParityRunnerArgs;
use har_platform_api::error::Error;
use log::info;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use tera::Context;
use tera::Tera;

/// The results of a single test.
#[derive(Clone, Debug, Serialize)]
pub struct TestResult {
    /// The test name.
    pub name: String,
    /// Indicates whether this was an SVG-based test case.
    pub is_svg: bool,
    /// Figma document ID (None for SVG tests).
    pub figma_doc_id: Option<String>,
    /// Path of reference screenshot (Figma download or resvg output).
    pub reference_screenshot_path: PathBuf,
    /// Path of test screenshot (Harry or headless Impeller).
    pub har_screenshot_path: PathBuf,
    /// Whether a Design Compose screenshot was verified.
    pub has_design_compose_screenshot: bool,
    /// Path of Design Compose screenshot.
    pub design_compose_screenshot_path: Option<PathBuf>,
    /// Hybrid comparison similarity score (only populated for SVG tests).
    pub comparison_score: Option<f64>,
    /// Whether the comparison score meets the test threshold.
    pub passed: bool,
    /// The score threshold for this test case.
    pub threshold: f64,
}

/// Generate an html report describing test results at the provided output path.
pub fn generate_report(
    args: &RenderingParityRunnerArgs,
    results: &Vec<TestResult>,
) -> Result<(), Error> {
    fn relative_to_report(
        args: &RenderingParityRunnerArgs,
        path: &PathBuf,
    ) -> Result<PathBuf, Error> {
        let report_dir = args.report_dir.to_str().ok_or("Failed to convert path to string")?;
        let rel_path =
            path.to_str().ok_or("Failed to convert path to string")?.replace(report_dir, "");
        Ok(PathBuf::from(rel_path))
    }

    let results_with_relative_paths: Result<Vec<TestResult>, Error> = results
        .iter()
        .map(|result| {
            Ok(TestResult {
                name: result.name.clone(),
                is_svg: result.is_svg,
                figma_doc_id: result.figma_doc_id.clone(),
                reference_screenshot_path: relative_to_report(
                    args,
                    &result.reference_screenshot_path,
                )?,
                har_screenshot_path: relative_to_report(args, &result.har_screenshot_path)?,
                has_design_compose_screenshot: result.has_design_compose_screenshot,
                design_compose_screenshot_path: match &result.design_compose_screenshot_path {
                    Some(path) => Some(relative_to_report(args, path)?),
                    None => None,
                },
                comparison_score: result.comparison_score,
                passed: result.passed,
                threshold: result.threshold,
            })
        })
        .collect();

    let mut context = Context::new();
    context.insert("test_results", &results_with_relative_paths?);
    context.insert(
        "run_name",
        format!("{:?}", args.report_dir.file_name().ok_or("Failed to get report file name")?)
            .as_str(),
    );

    // Tera doesn't apparently let you instantiate without a glob path, so I'm faking it.
    let templates = Tera::new("utils/har-rendering-parity/templates/**/*")
        .expect("Failed to instantiate templates.");

    let html = match templates.render("report.html", &context) {
        Ok(html) => html,
        Err(e) => format!("Failed to render report with error {:?}", e),
    };

    let report_path = args.report_dir.join("report.html");
    fs::write(&report_path, html)?;
    info!("Rendering Parity Report generated at: {:?}", &report_path);

    Ok(())
}
