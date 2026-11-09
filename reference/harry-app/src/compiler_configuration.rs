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

#![allow(unused_import)]
use clap::Parser;
use har_platform_api::error::Error;
use log::info;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

// Default values that only pertain to the safety compiler (and are therefore not a part of
// config_defaults).
pub const APPASSETS_PATH: &str = "/data/vendor/com.google.display_safety.har/assets/sdv/config";
pub const DEFAULT_OPAQUE_PIXELS: bool = true;
/// The default DPI.
pub const DEFAULT_DPI: f32 = 160f32;
/// Harry Compiler Options
#[derive(Debug, Serialize, Deserialize)]
pub struct CompilerAppOptions {
    #[serde(default)]
    pub displays: Vec<DisplayConfig>,
    /// Cmd line argument to specify the config file location.
    /// This is not part of the config file.
    #[serde(skip_serializing, skip_deserializing)]
    pub config_file_path: Option<String>,
    /// Compiler Artifacts directory
    #[serde(default = "default_output_dir")]
    pub artifacts_output_dir: Option<String>,
    /// TODO: Remove this when `compiler-main` better handles rendering.
    #[serde(skip_serializing, skip_deserializing)]
    pub compiler_background_r: Option<u8>,
    #[serde(skip_serializing, skip_deserializing)]
    pub compiler_background_g: Option<u8>,
    #[serde(skip_serializing, skip_deserializing)]
    pub compiler_background_b: Option<u8>,
    #[serde(default = "default_resources_path")]
    pub resources_path: String,

    /// Override path to figma documents
    #[serde(skip_serializing, skip_deserializing)]
    pub documents_path: Option<String>,

    /// Override path to fonts
    #[serde(skip_serializing, skip_deserializing)]
    pub fonts_path: Option<String>,
}

/// Harry command line options
#[derive(Parser)]
pub struct CompilerAppCmdLineOptions {
    /// The path to the config file. Using a config file is optional.
    #[arg(short, long, default_value = None)]
    pub config_file_path: Option<String>,
    /// Path for saving generated artifacts
    #[arg(short = 'o', long, default_value = None)]
    pub artifacts_output_dir: Option<String>,
    /// Specify R of RGB background color for the design compiler
    #[arg(long, default_value = None)]
    pub compiler_background_r: Option<u8>,
    /// Specify G of RGB background color for the design compiler
    #[arg(long, default_value = None)]
    pub compiler_background_g: Option<u8>,
    /// Specify B of RGB background color for the design compiler
    #[arg(long, default_value = None)]
    pub compiler_background_b: Option<u8>,

    /// Override path to figma documents
    #[arg(long, default_value = None)]
    pub documents_path: Option<String>,

    /// Override path to fonts
    #[arg(long, default_value = None)]
    pub fonts_path: Option<String>,
}

/// Contains configuration for a display.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayConfig {
    /// The document id harry will load for this display.
    pub document_id: String,
    /// The ID of the display.
    pub id: u32,
    /// The width of the display.
    pub width: u32,
    /// The height of the display.
    pub height: u32,
    /// Display Dots Per Inch, used to scale content to the physical display.
    #[serde(default = "default_dpi")]
    pub dpi: f32,
    /// Test only opaque pixels in the telltales
    #[serde(default = "default_opaque_pixels")]
    pub opaque_pixels_only: bool,
}

impl CompilerAppOptions {
    pub fn parse_args(mut options: CompilerAppOptions) -> CompilerAppOptions {
        // Get the command line arguments
        let cmd_line_options = CompilerAppCmdLineOptions::parse();

        // Initialize CompilerAppOptions with these values
        options.config_file_path = options.config_file_path.or(cmd_line_options.config_file_path);
        options.artifacts_output_dir =
            options.artifacts_output_dir.or(cmd_line_options.artifacts_output_dir);
        options.compiler_background_r =
            options.compiler_background_r.or(cmd_line_options.compiler_background_r);
        options.compiler_background_g =
            options.compiler_background_g.or(cmd_line_options.compiler_background_g);
        options.compiler_background_b =
            options.compiler_background_b.or(cmd_line_options.compiler_background_b);

        // Return options
        options
    }
}

/// Tries to load the config file based on the args.
///
/// If a config file location is specified, we use that
/// If a config file location isn't specified, we try to load harry-config.json from the data folder.
/// If there is no config file, we use the defaults.
/// Once we have a config, we overwrite any values specified by the cmd args.
pub fn find_configuration() -> Result<CompilerAppOptions, Error> {
    // get cmd args only, to check if the config path was specified.
    let options = CompilerAppOptions::parse_args(get_default_config());
    let default_path = default_config_path();

    // guess config path
    let config_path = if let Some(path) = &options.config_file_path {
        Some(path)
    } else if Path::new(default_path.as_str()).exists() {
        Some(&default_path)
    } else {
        info!("No config file was specified or found. Using defaults.");
        None
    };

    config_path
        .map(|path| {
            load_configuration_or_default(Some(path.as_str())).map(|options| {
                // apply cmd-line args.
                let mut options = CompilerAppOptions::parse_args(options);

                if options.config_file_path.is_none() {
                    options.config_file_path = config_path.cloned();
                }

                options
            })
        })
        .unwrap_or_else(|| Ok(options))
}

/// Loads the configuration for the app.
/// If a path was given, we will try to load the config file. Otherwise it will return the default config.
fn load_configuration_or_default(path: Option<&str>) -> Result<CompilerAppOptions, Error> {
    path.map(|path| {
        File::open(path)
            .map_err(|e| Error::Msg(format!("Error reading file: {}. Err: {:?}", path, e)))
            .and_then(|file| {
                serde_json::from_reader(BufReader::new(&file)).map_err(|e| {
                    Error::Msg(format!("Error parsing file: {:?}. Err: {:?}", path, &e))
                })
            })
    })
    .unwrap_or_else(|| Ok(get_default_config()))
}

/// Provides the default configuration
fn get_default_config() -> CompilerAppOptions {
    serde_json::from_str("{}").expect("We should be able to create the default")
}
/// Provides the default config file path
fn default_config_path() -> String {
    format!("{}/safety-config.json", APPASSETS_PATH)
}
/// Provides the default config for display height
fn default_dpi() -> f32 {
    DEFAULT_DPI
}
/// Provides default setting for opaque pixel test
fn default_opaque_pixels() -> bool {
    DEFAULT_OPAQUE_PIXELS
}

/// Default path for resources
fn default_resources_path() -> String {
    "".to_string()
}

/// Default output dir
fn default_output_dir() -> Option<String> {
    Some("/data/vendor/com.google.display_safety.har/assets/common/artifacts/".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compiler_app_options_deserialization() {
        let json_data = r#"{
            "displays": [
                {
                    "document_id": "doc1",
                    "id": 1,
                    "width": 800,
                    "height": 600
                }
            ],
            "resources_path": "/tmp"
        }"#;
        let options: CompilerAppOptions = serde_json::from_str(json_data).unwrap();
        assert_eq!(options.displays.len(), 1);
        assert_eq!(options.displays[0].id, 1);
        assert_eq!(options.resources_path, "/tmp");
    }

    #[test]
    fn test_display_config_deserialization_with_defaults() {
        let json_data = r#"{
            "document_id": "doc1",
            "id": 1,
            "width": 800,
            "height": 600
        }"#;

        let display_config: DisplayConfig = serde_json::from_str(json_data).unwrap();
        assert_eq!(display_config.dpi, DEFAULT_DPI);
        assert_eq!(display_config.opaque_pixels_only, DEFAULT_OPAQUE_PIXELS);
    }

    #[test]
    fn test_get_default_config() {
        let default_config = get_default_config();
        assert!(default_config.displays.is_empty());
        assert!(default_config.config_file_path.is_none());
        assert_eq!(default_config.artifacts_output_dir, default_output_dir());
    }

    #[test]
    fn test_default_value_functions() {
        assert_eq!(default_dpi(), DEFAULT_DPI);
        assert_eq!(default_opaque_pixels(), DEFAULT_OPAQUE_PIXELS);
        assert_eq!(default_resources_path(), "");
    }

    #[test]
    fn test_compiler_app_options_override_paths() {
        let args = vec![
            "safety-design-compiler",
            "--documents-path",
            "/custom/documents",
            "--fonts-path",
            "/custom/fonts",
        ];
        let cmd_line_options = CompilerAppCmdLineOptions::parse_from(args);
        let mut options = get_default_config();

        options.documents_path = options.documents_path.or(cmd_line_options.documents_path);
        options.fonts_path = options.fonts_path.or(cmd_line_options.fonts_path);

        assert_eq!(options.documents_path, Some("/custom/documents".to_string()));
        assert_eq!(options.fonts_path, Some("/custom/fonts".to_string()));
    }
}
