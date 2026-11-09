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
use crate::tests::ParityTest;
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
    /// The test information that generated this result.
    pub test: ParityTest,
    /// The system path of a Harry rendered screenshot.
    pub har_screenshot_path: PathBuf,
    pub has_design_compose_screenshot: bool,
    /// The system path of a Figma rendered golden image.
    pub design_compose_screenshot_path: PathBuf,
    /// The filename of a Figma rendered golden image in the output directory.
    pub figma_screenshot_path: PathBuf,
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
                test: result.test.clone(),
                har_screenshot_path: relative_to_report(args, &result.har_screenshot_path)?,
                has_design_compose_screenshot: result.test.design_compose_screenshot_path.is_some(),
                design_compose_screenshot_path: relative_to_report(
                    args,
                    &result.design_compose_screenshot_path,
                )?,
                figma_screenshot_path: relative_to_report(args, &result.figma_screenshot_path)?,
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
