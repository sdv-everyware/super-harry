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

//! Generates TinyAlsa bindings

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn main() {
    let build_target: String = env::var("TARGET").expect("Build --target not specified");
    let output_dir = PathBuf::from(env::var("OUT_DIR").expect("Unable to read OUT_DIR"));
    let workspace_dir = env::var("CARGO_WORKSPACE_ROOT").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"))
            .join("../../..")
    });
    let scripts_dir = workspace_dir.join("scripts");
    let tinyalsa_out = output_dir.join("tinyalsa").join(&build_target);

    let tinyalsa_out_version_file = PathBuf::from(&tinyalsa_out).join("version");
    let tinyalsa_version = get_tinyalsa_version(workspace_dir.clone());

    // Skips running the tinyalsa build script if it's already built, and version has not changed.
    let previous_built_tinyalsa_version =
        fs::read_to_string(&tinyalsa_out_version_file).unwrap_or(String::from("NONE"));
    if previous_built_tinyalsa_version != tinyalsa_version {
        build_tinyalsa(&scripts_dir, &tinyalsa_out, &build_target, &workspace_dir);
    }

    // Tell cargo to look for shared libraries in the output directory.
    println!("cargo:rustc-link-search={}", tinyalsa_out.join("lib").display());
    println!("cargo:rustc-link-lib=tinyalsav2");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=tinyalsa.h");
    println!("cargo:rerun-if-changed={}", scripts_dir.join("build-tinyalsa.sh").display());

    let bindings_file = output_dir.join("tinyalsa.rs");
    if bindings_file.exists() && previous_built_tinyalsa_version == tinyalsa_version {
        let bindings_time = fs::metadata(&bindings_file)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let header_time = fs::metadata("tinyalsa.h")
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let script_time = fs::metadata(scripts_dir.join("build-tinyalsa.sh"))
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if bindings_time >= header_time && bindings_time >= script_time {
            return;
        }
    }

    // Bindgen imports and generates rust bindings.
    let mut builder = bindgen::Builder::default()
        .header("tinyalsa.h")
        .layout_tests(false)
        .allowlist_function("pcm_.*")
        .allowlist_function("mixer_.*")
        .allowlist_type("pcm_.*")
        .allowlist_type("mixer_.*")
        .allowlist_type("tinyalsa_.*")
        .allowlist_var("pcm_.*")
        .allowlist_var("mixer_.*")
        .allowlist_var("tinyalsa_.*")
        .allowlist_var("PCM_.*")
        .allowlist_var("MIXER_.*")
        .allowlist_var("TINYALSA_.*")
        .opaque_type("pcm")
        .opaque_type("mixer")
        .opaque_type("mixer_ctl")
        .opaque_type("pcm_params")
        .opaque_type("snd_node")
        .clang_arg(format!("-I{}", tinyalsa_out.join("include").display()));

    if build_target == "aarch64-linux-android" {
        builder = builder.blocklist_type("__float128");
    }

    let bindings = builder
        // Blocklists a number of functions which use non stable u128 in generated bindings.
        // Using auto-generated mappings here could produce unreliable behaviors.
        .blocklist_function("strtold")
        .blocklist_function("strtold_l")
        .blocklist_function("qecvt")
        .blocklist_function("qfcvt")
        .blocklist_function("qgcvt")
        .blocklist_function("qecvt_r")
        .blocklist_function("qfcvt_r")
        .blocklist_function("vfprintf")
        .blocklist_function("vprintf")
        .blocklist_function("vdprintf")
        .blocklist_function("vasprintf")
        .blocklist_function("vsprintf")
        .blocklist_function("vfscanf")
        .blocklist_function("vscanf")
        .blocklist_function("vsnprintf")
        .blocklist_function("vsscanf")
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .generate_comments(true) // Explicitly enable doc comment generation
        .generate()
        .expect("Unable to generate bindings");

    // Write the bindings to the $OUT_DIR/tinyalsa.rs file.
    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap());
    bindings.write_to_file(out_path.join("tinyalsa.rs")).expect("Couldn't write bindings!");

    // Note: Stores version as last step of build to ensure it's only there after successful build.
    fs::write(tinyalsa_out_version_file, tinyalsa_version)
        .expect("Failed to write tinyalsa version to output directory");
}

/// Executes the provided tinyalsa version.sh script to get the current version
fn get_tinyalsa_version(workspace_dir: PathBuf) -> String {
    let mut search_paths = vec![
        workspace_dir.join("../../../external/tinyalsa_new"), // AOSP structure
    ];

    if let Ok(top) = env::var("ANDROID_BUILD_TOP") {
        search_paths.push(PathBuf::from(top).join("external/tinyalsa_new"));
    }

    let tinyalsa_dir = search_paths
        .into_iter()
        .find(|p| p.exists())
        .expect("Failed to find tinyalsa_new directory in expected locations");

    String::from_utf8(
        Command::new(tinyalsa_dir.join("scripts/version.sh"))
            .current_dir(&tinyalsa_dir)
            .arg("print")
            .output()
            .expect("Failed to read tinyalsa version")
            .stdout,
    )
    .expect("Failed to parse tinyalsa version output")
}

fn build_tinyalsa(
    scripts_dir: &Path,
    tinyalsa_out: &Path,
    build_target: &str,
    workspace_dir: &Path,
) {
    let script = scripts_dir.join("build-tinyalsa.sh");
    let build_output = Command::new("bash")
        .env("CARGO_WORKSPACE_ROOT", workspace_dir.as_os_str())
        .arg(script)
        .arg(build_target)
        .arg(tinyalsa_out)
        .output()
        .expect("Failed to run tinyalsa build");

    if !&build_output.status.success() {
        io::stdout().write_all(&build_output.stdout).unwrap();
        io::stderr().write_all(&build_output.stderr).unwrap();
        panic!("Failed to build tinyalsa")
    }
}
