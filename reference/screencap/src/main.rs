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

//! A tool to dump DRM framebuffers to BMP files.

use clap::Parser;
use std::path::PathBuf;

/// Command line arguments for the har_screencap_dump tool.
#[derive(Parser, Debug)]
#[clap(about = "A tool to dump DRM framebuffers to BMP files.", long_about = None)]
pub struct Args {
    /// Path to the DRM device (e.g., /dev/dri/card0)
    #[clap(long, default_value = "/dev/dri/card0")]
    pub device: PathBuf,

    /// Directory to save the screenshots
    #[clap(long, default_value = "/data/local/tmp")]
    pub output: PathBuf,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    println!("Dumping framebuffers from {} to {}", args.device.display(), args.output.display());
    har_screencap::screencap_device(&args.device, &args.output)?;
    Ok(())
}
