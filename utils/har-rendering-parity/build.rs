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

//! Build script which defines paths to design compose screenshots and design documents.
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("Failed to read OUT_DIR"));

    let design_compose_screenshots_dir = out_dir.join("design-compose-roborazzi");
    let design_compose_documents_dir = out_dir.join("design-compose-design-documents");

    fs::create_dir_all(&design_compose_screenshots_dir).unwrap();
    fs::create_dir_all(&design_compose_documents_dir).unwrap();

    let dest_path = out_dir.join("design_compose_parity.rs");
    fs::write(
        &dest_path,
        format!(
            "
              pub const DESIGN_COMPOSE_SCREENSHOTS_DIR: &str = \"{}\";
              pub const DESIGN_COMPOSE_DOCUMENTS_DIR: &str = \"{}\";
            ",
            design_compose_screenshots_dir.display(),
            design_compose_documents_dir.display()
        ),
    )
    .unwrap();
}
