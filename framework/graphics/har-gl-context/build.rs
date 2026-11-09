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

//! Builds glContext bindings against libgbm.so
use std::path::Path;
use std::process::Command;

fn main() {
    let project_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let output = Command::new("cargo")
        .arg("locate-project")
        .arg("--workspace")
        .arg("--message-format=plain")
        .current_dir(&project_dir) // Run the cargo command from within your crate's directory
        .output()
        .expect("Failed to execute cargo locate-project");
    // cargo locate-project returns the path to Cargo.toml, so we get the parent of that.
    let manifest_path = String::from_utf8_lossy(&output.stdout);
    let repo_root = Path::new(manifest_path.trim()).parent().unwrap().to_str().unwrap();

    let target = std::env::var("TARGET").unwrap();
    println!("cargo:rustc-link-search={repo_root}/prebuilts/gbm/{target}/");
    println!("cargo:rustc-link-search={project_dir}/lib/{target}/");

    if let Ok(android_build_top) = std::env::var("ANDROID_BUILD_TOP") {
        println!("cargo:rustc-link-search={android_build_top}/device/google/cuttlefish_vmm/");
    }

    println!("cargo:rustc-link-lib=gbm");
    println!("cargo:rerun-if-changed=build.rs");
}
