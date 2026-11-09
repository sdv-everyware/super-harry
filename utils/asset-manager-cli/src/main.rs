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

//! CLI front end for asset manager.

/// The input is a directory containing a list of JSON files,
/// containing a structure representing a desired folder and file hierarchy.
/// Files in the hierarchy are relative or absolute, or can contain env vars
/// To locate the files on the file system.

///  The asset manager processes the JSON files in the folder and generates the
///  asset folder hierarchy at the DS root level in a timestamped assets folder.

///  The config JSON structure is described at go/ds-asset-management
///  Args: -b <config-folder> , where <config-folder> is the folder containing
///  the config files to be read.
use chrono::Utc;
use clap::Parser;
use std::env;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version = "1", about = "Asset Management Packaging Tool")]
///  Asset Manager CLI struct for clap
struct AssetManagerCli {
    /// Build display safety resources for production
    #[arg(short, long, value_name = "DIR")]
    build_path: PathBuf,

    /// Folder location for generated asset package
    #[arg(short, long, value_name = "DIR")]
    output_path: Option<PathBuf>,
}

fn main() {
    let cli = AssetManagerCli::parse();

    let parent_dir_path = cli.output_path.unwrap_or_else(|| {
        let mut path = env::current_dir().expect("Failed to get current directory");
        path.push(format!("assets_{}", Utc::now().format("%Y-%m-%d-%H%M%S")));
        println!("Output directory: {}", path.display());
        path
    });

    asset_manager::asset_manager::process_assets(
        cli.build_path.display().to_string(),
        parent_dir_path.display().to_string(),
    );
}
