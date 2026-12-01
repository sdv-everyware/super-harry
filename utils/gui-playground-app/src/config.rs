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

use clap::Parser as _;
use har_platform_api::looper::DisplayId;

use std::collections::HashMap;

use clap_derive::Parser;
use har_types::color_format::ColorFormat;

/// The struct that defines command line args.
#[derive(Parser, Debug)]
pub struct CommandLineArgs {
    /// The path to the data folder
    #[arg(short, long, default_value = "utils/gui-playground-app/data")]
    pub data_path: String,

    /// The document id to load from the data folder
    #[arg(short = 'i', long, default_value = "gui-playground-app-doc")]
    pub document_id: String,
}

/// Defines data for displays.
#[derive(Debug)]
pub struct Display {
    pub id: DisplayId,
    pub width: u32,
    pub height: u32,
    pub dpi: f32,
    pub root_node_id: String,
    pub display_params: HashMap<String, String>,
    pub input_devices: Option<Vec<String>>,
}

/// Returns the display configuration.
pub fn get_display_config() -> Vec<Display> {
    vec![
        Display {
            id: DisplayId::new(1),
            width: 1920,
            height: 720,
            dpi: 160f32,
            root_node_id: "root/display_1".to_string(),
            display_params: {
                let mut display_params = HashMap::new();
                display_params.insert("connector_interface".to_string(), "Virtual".to_string());
                display_params.insert("interface_id".to_string(), "1".to_string());
                display_params.insert("use_exact_size".to_string(), false.to_string());
                display_params.insert("use_preferred_mode".to_string(), false.to_string());
                display_params
                    .insert("color_format".to_string(), ColorFormat::ABGR8888.to_string());
                display_params
            },
            input_devices: None,
        },
        Display {
            id: DisplayId::new(2),
            width: 1920,
            height: 720,
            dpi: 160f32,
            root_node_id: "root/display_2".to_string(),
            display_params: {
                let mut display_params = HashMap::new();
                display_params.insert("connector_interface".to_string(), "Virtual".to_string());
                display_params.insert("interface_id".to_string(), "2".to_string());
                display_params.insert("use_exact_size".to_string(), false.to_string());
                display_params.insert("use_preferred_mode".to_string(), false.to_string());
                display_params
                    .insert("color_format".to_string(), ColorFormat::ABGR8888.to_string());
                display_params
            },
            input_devices: None,
        },
    ]
}

pub fn get_commandline_args() -> CommandLineArgs {
    CommandLineArgs::parse()
}
