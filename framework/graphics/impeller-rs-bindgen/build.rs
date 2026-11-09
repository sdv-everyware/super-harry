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

//! Generates Rust bindings against an Impeller SDK binary

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

/// The version of the Impeller SDK to fetch from Google Cloud Storage.
/// Prebuilt Impeller SDK packages can be downloaded from:
/// "https://storage.googleapis.com/flutter_infra_release/flutter/[commit hash]/[target os]-[target arch]/impeller_sdk.zip",
const IMPELLER_VERSION: &str = "20f82749394e68bcfbbeee96bad384abaae09c13";

/// This crate (impeller-rs-bindgen) will create unsafe Rust bindings for the
/// Impeller 2D rendering library.  Impeller is not currently a standalone
/// library, but ships as part of the Flutter engine (https://flutter.dev for
/// more about Flutter).
///
/// This crate uses the Impeller interop toolkit, a single-header C interface
/// to Impeller that makes it easy to create bindings for other languages.
fn main() {
    let _build_target: String = env::var("TARGET").expect("Build --target not specified");

    let output_dir = PathBuf::from(env::var("OUT_DIR").expect("Unable to read OUT_DIR"));
    let target_os: String = env::var("CARGO_CFG_TARGET_OS").unwrap_or("linux".to_string());
    let target_arch: String =
        match env::var("CARGO_CFG_TARGET_ARCH").unwrap_or("x86_64".to_string()).as_str() {
            "aarch64" if target_os == "android" => "arm64".to_string(),
            other => other.to_string(),
        };

    let cargo_manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set");

    let output = Command::new("git")
        .arg("rev-parse")
        .arg("--show-toplevel")
        .current_dir(&cargo_manifest_dir) // Run the git command from within your crate's directory
        .output()
        .expect("Failed to execute git command. Is Git installed and in your PATH?");

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprintln!("Git command failed: {}", stderr);
        eprintln!("Ensure your build script is running within a Git repository.");
        std::process::exit(1);
    }

    // Check if the SDK has already been downloaded.
    let version_path = output_dir.join("VERSION");
    let h_path = output_dir.join("include/impeller.h");
    let lib_path = output_dir.join("lib/libimpeller.so");

    let local_version = if version_path.as_path().is_file() {
        fs::read_to_string(&version_path).unwrap_or("".to_string())
    } else {
        "".to_string()
    };

    // Fetch the Impeller SDK, if necessary.
    println!("Impeller target version: {:?}, local version: {:?}", IMPELLER_VERSION, local_version);
    if !h_path.as_path().is_file()
        || !lib_path.as_path().is_file()
        || local_version != IMPELLER_VERSION
    {
        // Unzip the SDK.
        #[cfg(soong)]
        {
            let repo_root = String::from_utf8_lossy(&output.stdout).trim().to_string();

            /// on Android, the git command above will return the framework folder
            /// Move up one directory from there.
            let zip_path = PathBuf::from(repo_root)
                .parent()
                .join("prebuilts/impeller")
                .join(target_os)
                .join(target_arch)
                .join("impeller_sdk.zip");

            execute_command(
                Command::new("unzip")
                    //.env("PATH", zip_path.clone().to_str().unwrap())
                    .current_dir(output_dir.clone())
                    .arg("-o")
                    .arg(zip_path.clone().to_str().unwrap()),
            )
            .unwrap();
        }

        #[cfg(not(soong))]
        {
            let output = Command::new("cargo")
                .arg("locate-project")
                .arg("--workspace")
                .arg("--message-format=plain")
                .current_dir(&cargo_manifest_dir) // Run the cargo command from within your crate's directory
                .output()
                .expect("Failed to execute cargo locate-project");
            // cargo locate-project returns the path to Cargo.toml, so we get the parent of that.
            let manifest_path = String::from_utf8_lossy(&output.stdout);
            let repo_root = Path::new(manifest_path.trim()).parent().unwrap();

            let zip_path = repo_root
                .join("prebuilts/impeller")
                .join(&target_os)
                .join(&target_arch)
                .join("impeller_sdk.zip");

            println!("cargo:warning= Impeller Zip Path: {:#?}", zip_path);

            if !zip_path.exists() {
                panic!(
                    "Impeller SDK zip file not found at the expected path: {:#?}\n\
                    Please check that the file exists and that `repo_root`, `target_os`, and `target_arch` are correctly identifying the path.",
                    zip_path
                );
            }

            execute_command(
                Command::new("unzip")
                    .current_dir(output_dir.clone())
                    .arg("-o")
                    .arg(zip_path.clone().to_str().unwrap()),
            )
            .unwrap();
        }

        // Stamp the library version, so we know when we need to update it.
        fs::write(&version_path, IMPELLER_VERSION).expect("Failed to write impeller version stamp");
    }

    println!("cargo:rerun-if-changed=build.rs");

    // Bindgen imports and generates rust bindings.
    let include_dir = output_dir.join("include");
    let mut include_arg = "-I".to_string();
    include_arg.push_str(include_dir.to_str().unwrap());
    let bindings = bindgen::Builder::default()
        .header("impeller-wrapper.h")
        .clang_arg("-v")
        .clang_arg(include_arg)
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .generate_comments(false)
        .rustified_enum("Impeller.*")
        .allowlist_item("Impeller.*")
        .generate()
        .expect("Unable to generate Impeller bindings");

    // Write the bindings to a rust source file.
    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap());
    let out_file = out_path.join("impeller-bindgen.rs");
    bindings.write_to_file(out_path.join("impeller-bindgen.rs")).expect("Couldn't write bindings!");

    println!("Bindings generated: {}", out_file.to_str().unwrap());

    // Tell cargo to link in the impeller library
    // TODO: b/365036096 - Use the correct build configuration (currently, this
    // will always build a debug version for the host arch).
    let lib_dir = output_dir.join("lib");
    println!("cargo:rustc-link-search=native={}", lib_dir.to_str().unwrap());
    println!("cargo:rustc-link-lib=impeller");
}

/// Executes the provided command, and panics if command is invalid or returns non 0 status.
fn execute_command(command: &mut Command) -> Result<String, String> {
    let start = Instant::now();
    let result = command.output();
    match result {
        Err(err) => Err(format!("Failed to execute command {:?}\n{:?}", command, err)),
        Ok(output) => {
            if !&output.status.success() {
                io::stdout().write_all(&output.stdout).unwrap();
                io::stderr().write_all(&output.stderr).unwrap();
                Err(format!("Error, command {:?} returned non 0 status", command))
            } else {
                println!("Executed in {:?}, command {:?}", start.elapsed(), command);
                Ok(String::from_utf8(output.stdout).map_err(|err| err.to_string())?)
            }
        }
    }
}
