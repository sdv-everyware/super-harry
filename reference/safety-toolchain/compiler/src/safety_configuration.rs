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

use std::collections::HashMap;

use crate::compiler_configuration::DEFAULT_DPI;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
/// This struct specified the display target of a design and the telltale nodes that should be parsed from the design file.
pub struct SafetyDocumentConfiguration {
    /// the root node of the design
    pub root_node_id: String,
    /// the targeted display id for the design
    pub display_id: u32,
    /// a mapping from vehicle signal states to node names.
    pub states: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
/// A struct to specify the dimensions of each display being used for a design.
pub struct SafetyDisplayConfiguration {
    /// the display ID number
    pub id: u32,
    /// the width of the display in pixels
    pub width: u32,
    /// the height of the display in pixels
    pub height: u32,
    /// the Display Scaling in dots per inch
    #[serde(default = "default_dpi")]
    pub dpi: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
/// This is the struct that a config file is parsed to.  A file may specify one or more documents, as we support single or multiple displays.
pub struct SafetyConfiguration {
    /// the ID of the root design document
    pub document_id: String,
    /// a list of all of the documents containing telltale nodes used in the specified designs.
    pub documents: Vec<SafetyDocumentConfiguration>,
    /// display info for the designs.  ID numbers should correspond to what is specified in the display_id fields.
    pub displays: Vec<SafetyDisplayConfiguration>,
    /// DriverUI health telltale node ID
    pub driverui_health_node_id: Option<String>,
}

// Provides the default Dots Per Inch for a given display.
fn default_dpi() -> f32 {
    DEFAULT_DPI
}

#[cfg(test)]
mod tests {
    use std::{fs::File, io::BufReader};

    use super::*;

    fn get_test_path(relative_path: &str) -> String {
        if let Ok(top) = std::env::var("ANDROID_BUILD_TOP") {
            return format!("{}/packages/services/display_safety/{}", top, relative_path);
        }
        let candidate = format!("../../../{}", relative_path);
        if std::path::Path::new(&candidate).exists() {
            return candidate;
        }
        let candidate = format!("../../{}", relative_path);
        if std::path::Path::new(&candidate).exists() {
            return candidate;
        }
        relative_path.to_string()
    }

    #[test]
    fn test_load_config() {
        let file_path = get_test_path("reference/harry-app/assets/safety-config.json");

        let safety_config_json = File::open(&file_path)
            .unwrap_or_else(|_| panic!("Could not find safety config JSON file {:?}", file_path));

        let safety_config: Result<SafetyConfiguration, serde_json::Error> =
            serde_json::from_reader(BufReader::new(safety_config_json));
        assert!(safety_config.is_ok());
    }

    #[test]
    fn test_load_multi_display_config() {
        let file_path = get_test_path("reference/harry-app/assets/safety-dual-display-config.json");

        let safety_config_json = File::open(&file_path)
            .unwrap_or_else(|_| panic!("Could not find safety config JSON file {:?}", file_path));

        let safety_config: Result<SafetyConfiguration, serde_json::Error> =
            serde_json::from_reader(BufReader::new(safety_config_json));
        assert!(safety_config.is_ok());
    }

    #[test]
    fn test_safety_configuration_deserialization_with_defaults() {
        let json_data = r#"{
            "document_id": "doc123",
            "documents": [
                {
                    "root_node_id": "stage",
                    "display_id": 1,
                    "states": {
                        "state1": "node1"
                    }
                }
            ],
            "displays": [
                {
                    "id": 1,
                    "width": 1920,
                    "height": 720
                }
            ],
            "driverui_health_node_id": "health"
        }"#;
        let config: Result<SafetyConfiguration, _> = serde_json::from_str(json_data);
        assert!(config.is_ok());
        let config = config.unwrap();
        assert_eq!(config.document_id, "doc123");
        assert_eq!(config.documents.len(), 1);
        assert_eq!(config.displays[0].dpi, crate::compiler_configuration::DEFAULT_DPI);
    }

    #[test]
    fn test_safety_configuration_deserialization_missing_health_node() {
        let json_data = r#"{
            "document_id": "doc123",
            "documents": [
                {
                    "root_node_id": "stage",
                    "display_id": 1,
                    "states": {
                        "state1": "node1"
                    }
                }
            ],
            "displays": [
                {
                    "id": 1,
                    "width": 1920,
                    "height": 720
                }
            ]
        }"#;
        let config: Result<SafetyConfiguration, _> = serde_json::from_str(json_data);
        assert!(config.is_ok(), "Should deserialize without driverui_health_node_id");
        let config = config.unwrap();
        assert_eq!(config.driverui_health_node_id, None);
    }
}
