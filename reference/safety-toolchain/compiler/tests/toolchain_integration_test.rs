/*
 * Copyright (C) 2026 The Android Open Source Project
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

#![cfg(feature = "headless")]
#![allow(missing_docs)]

use har_design_compiler::compiler_configuration::CompilerAppOptions;
use har_design_compiler::run_compiler;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

fn get_test_path(relative_path: &str) -> String {
    if let Ok(top) = std::env::var("ANDROID_BUILD_TOP") {
        let path = format!("{}/packages/services/display_safety/{}", top, relative_path);
        if std::path::Path::new(&path).exists() {
            return path;
        }
    }
    let candidate = format!("{}/../../../{}", env!("CARGO_MANIFEST_DIR"), relative_path);
    if std::path::Path::new(&candidate).exists() {
        return candidate;
    }
    let candidate = format!("../../../{}", relative_path);
    if std::path::Path::new(&candidate).exists() {
        return candidate;
    }
    let candidate = format!("../../{}", relative_path);
    if std::path::Path::new(&candidate).exists() {
        return candidate;
    }
    if std::path::Path::new(relative_path).exists() {
        return relative_path.to_string();
    }
    let stripped_path = relative_path.replace("service/harry-prebuilt/", "");
    if std::path::Path::new(&stripped_path).exists() {
        return stripped_path;
    }
    format!("../../../{}", relative_path)
}

#[test]
fn test_har_design_compiler_e2e() {
    let handle = std::thread::Builder::new()
        .name("compiler_test_thread".to_string())
        .stack_size(8 * 1024 * 1024) // 8 MB stack to avoid stack overflows on Android test runner
        .spawn(|| {
            har_log::init_logger("har_design_compiler_test");

            // Writing to a temporary directory on host / target
            let test_out_dir = if cfg!(target_os = "android") {
                "/data/local/tmp/test_artifacts"
            } else {
                "/tmp/test_artifacts"
            };
            let _ = fs::remove_dir_all(test_out_dir);
            fs::create_dir_all(test_out_dir).unwrap();

            let config_path = get_test_path(
                "service/harry-prebuilt/data/assets/sdv/config/cluster_display/safety-config.json",
            );
            let documents_path = get_test_path("service/harry-prebuilt/data/assets/common/figma");
            let fonts_path = get_test_path("service/harry-prebuilt/data/assets/common/localization/fonts");
            let resources_path = get_test_path("service/harry-prebuilt/data/assets");

            // Load CompilerAppOptions from the safety-config.json file.
            let file = File::open(&config_path).expect("Failed to open safety-config.json");
            let reader = BufReader::new(file);
            let mut options: CompilerAppOptions =
                serde_json::from_reader(reader).expect("Failed to parse safety-config.json");

            // Override test-specific configuration paths and parameters
            options.config_file_path = Some(config_path);
            options.artifacts_output_dir = Some(test_out_dir.to_string());
            options.resources_path = resources_path;
            options.documents_path = Some(documents_path);
            options.fonts_path = Some(fonts_path);

            // 2. Execute the design compiler in-process
            let result = run_compiler(options);
            assert!(result.is_ok(), "Design compiler execution failed: {:?}", result.err());

            // 3. Parse and verify generated data.json coordinate manifest
            let generated_json_path = format!("{}/display-2/data.json", test_out_dir);
            assert!(Path::new(&generated_json_path).exists(), "generated data.json was not found!");

            let file = File::open(&generated_json_path).expect("Failed to open generated data.json");
            let reader = BufReader::new(file);
            let json_data: serde_json::Value =
                serde_json::from_reader(reader).expect("Failed to parse generated data.json");

            // Verify layout nodes and structural integrity of figma compile metadata
            assert_eq!(json_data["screen"]["display"], 2);
            assert_eq!(json_data["screen"]["width"], 1920);
            assert_eq!(json_data["screen"]["height"], 720);

            // Compare against baseline baseline file if present in standard apex assets path
            let baseline_json_path =
                "/apex/com.google.sdv.display_safety.har/etc/harry/assets/common/artifacts/display-2/data.json";
            if Path::new(baseline_json_path).exists() {
                let baseline_file = File::open(baseline_json_path).unwrap();
                let baseline_data: serde_json::Value =
                    serde_json::from_reader(BufReader::new(baseline_file)).unwrap();

                // Compare the number of generated telltale nodes
                assert_eq!(
                    json_data["static_ui_elements"].as_array().unwrap().len(),
                    baseline_data["static_ui_elements"].as_array().unwrap().len(),
                    "Number of safety critical elements mismatched baseline!"
                );
            }
        })
        .unwrap();

    handle.join().unwrap();
}
