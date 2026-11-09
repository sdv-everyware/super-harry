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

use crate::config_defaults::default_config_path;
use clap::Parser;
use log::info;

/// Harry command line options
#[derive(Parser, Debug)]
pub struct HarryAppCmdLineOptions {
    /// The path to the config file. Using a config file is optional.
    #[arg(short = 'c', long = "config", default_value = None)]
    pub config_file_path: Option<String>,
}

/// Returns the config file path.
pub fn get_config_file_path() -> String {
    // Load options or return an error immediately.
    // get cmd args only, to check if the config path was specified.
    HarryAppCmdLineOptions::parse().config_file_path.clone().unwrap_or_else(|| {
        let default_config_path = default_config_path();
        info!("No config file was specified or found. Using default path: {default_config_path}.");
        default_config_path
    })
}
