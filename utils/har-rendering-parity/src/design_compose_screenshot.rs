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

use std::fs;

use har_platform_api::error::Error;
use log::info;

use crate::runner::RenderingParityRunnerArgs;
use crate::tests::ParityTest;

pub fn copy_design_compose_screenshot(
    args: &RenderingParityRunnerArgs,
    test: &ParityTest,
) -> Result<(), Error> {
    let Some(design_compose_screenshot_path) =
        test.design_compose_screenshot_path.map(|path| args.design_compose_screenshots.join(path))
    else {
        info!("No design compose screenshot for test \"{}\"", test.name);
        return Ok(());
    };
    if !design_compose_screenshot_path.exists() {
        info!(
            "Design compose screenshot expected but not found \"{}\", \"{:?}\"",
            test.name, &design_compose_screenshot_path
        );
        return Ok(());
    }
    fs::copy(
        design_compose_screenshot_path,
        args.design_compose_screenshots_out.join(test.image_filename()),
    )?;
    Ok(())
}
