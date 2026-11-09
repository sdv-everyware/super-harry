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

//! Build script which copies design compose screenshots and design documents to the crate out_dir.
use std::env;
use std::fs;
use std::io;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;
use url::Url;

/// Build process which locates the cargo cache for automotive-design-compose, and
/// copies screenshots and design_compose figma docments from there to the crate "out_dir".
fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("Failed to read OUT_DIR"));

    let figma_import_revision = get_figma_import_revision();
    let cargo_git_checkout_dir = get_cargo_git_checkout_dir(&figma_import_revision);

    let design_compose_screenshots_dir = out_dir.join("design-compose-roborazzi");
    let design_compose_documents_dir = out_dir.join("design-compose-design-documents");

    copy_directory(
        &cargo_git_checkout_dir.join("integration-tests/validation/src/testDebug/roborazzi"),
        &design_compose_screenshots_dir,
    );

    copy_directory(
        &cargo_git_checkout_dir.join("integration-tests/validation/src/main/assets/figma"),
        &design_compose_documents_dir,
    );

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

/// Gets currently used figma_import git revision using the "cargo metadata" command
/// https://doc.rust-lang.org/cargo/commands/cargo-metadata.html
fn get_figma_import_revision() -> String {
    let cargo_metadata_output = Command::new("cargo")
        .arg("metadata")
        .output()
        .expect("Failed to read impeller-cmake-git-revision");

    if !cargo_metadata_output.status.success() {
        panic!(
            "Failed to get cargo metadata: {}",
            String::from_utf8(cargo_metadata_output.stderr).expect("Cannot read stderr")
        );
    }

    let cargo_metadata_json = String::from_utf8(cargo_metadata_output.stdout)
        .expect("Failed to get cargo metadata output");
    let cargo_metadata: Value = serde_json::from_str(cargo_metadata_json.as_str()).expect(
        format!("Failed to parse cargo metadata output as json. {cargo_metadata_json:?}").as_str(),
    );
    let packages: &Vec<Value> = cargo_metadata["packages"]
        .as_array()
        .expect("cargo metadata \"packages\" failed to parse as array");
    let figma_metadata_package = packages
        .iter()
        .find(|package| {
            package["name"].as_str().unwrap_or_else(|| {
                panic!("Failed to read package \"name\" from json {:?}", package)
            }) == "figma_import"
        })
        .expect("No package found with name \"figma_import\"");
    let figma_metadata_source = figma_metadata_package["source"]
        .as_str()
        .expect("Failed to parse figma_import source as string");
    // Source will look something like
    // git+https://github.com/google/automotive-design-compose.git?tag=v0.29.1#cd9a8de7d54128ab498743036a92f50213d771a6
    let github_url = Url::parse(figma_metadata_source).expect("Failed to parse GitHub URL");

    github_url
        .fragment()
        .unwrap_or_else(|| {
            panic!("Unable to read # fragment of figma URL {}", figma_metadata_source)
        })
        .to_string()
}

/// Locates the Cargo git source cache directory for a given automotive-design-compose-checkout.
/// Cargo uses $CARGO_HOME/git/checkouts to store github dependencies, under which there's one subdirectory per repo
/// And under this one directory per revision which is checked out.
/// https://doc.rust-lang.org/cargo/guide/cargo-home.html
fn get_cargo_git_checkout_dir(revision: &String) -> PathBuf {
    let cargo_home = PathBuf::from(env::var("CARGO_HOME").expect("Failed to read CARGO_HOME"));
    let cargo_github_checkouts = cargo_home.join("git/checkouts");
    let automotive_design_compose_dir = fs::read_dir(cargo_github_checkouts)
        .expect("Failed to read cargo git checkouts dir")
        .filter_map(|dir| dir.ok())
        .find(|dir| dir.file_name().into_string().unwrap().starts_with("automotive-design-compose"))
        .expect("Unable to find git checkouts directory for automotive-design-compose");

    let revision_checkout_dir = fs::read_dir(automotive_design_compose_dir.path())
        .expect("Failed to read cargo git checkouts dirs")
        .filter_map(|dir| dir.ok())
        .find(|dir| revision.starts_with(&dir.file_name().into_string().unwrap()))
        .unwrap_or_else(|| {
            println!("Warning! Using any dir found in {automotive_design_compose_dir:?}, because directory: {revision:?} was not found.");
            fs::read_dir(automotive_design_compose_dir.path())
                .expect("Failed to read cargo git checkouts dirs")
                .filter_map(|dir| dir.ok())
                .next()
                .unwrap_or_else(|| panic!("Unable to find git checkouts directory: {automotive_design_compose_dir:?}"))
        });

    revision_checkout_dir.path()
}

/// Recursively copies the "from" directory to "to" or panics.
fn copy_directory(from: &PathBuf, to: &PathBuf) {
    let copy_output = Command::new("cp")
        .arg("-r")
        .arg(from.to_str().expect("Failed to read copy-from directory"))
        .arg(to.to_str().expect("Failed to read copy-to directory"))
        .output()
        .expect("Failed to copy directory");

    if !&copy_output.status.success() {
        io::stdout().write_all(&copy_output.stdout).unwrap();
        io::stderr().write_all(&copy_output.stderr).unwrap();
        panic!("Failed to copy screenshots")
    }
}
