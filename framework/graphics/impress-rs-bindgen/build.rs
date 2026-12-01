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

//! Generates Rust bindings against an Impress SDK binary

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let output_dir = PathBuf::from(env::var("OUT_DIR").expect("Unable to read OUT_DIR"));
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| "linux".to_string());
    let target_arch =
        match env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_string()).as_str() {
            "aarch64" if target_os == "android" => "arm64".to_string(),
            other => other.to_string(),
        };

    let cargo_manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set");

    let repo_root = Path::new(&cargo_manifest_dir)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .expect("Failed to find repo root relative to CARGO_MANIFEST_DIR");

    let candidate_dirs = [
        env::var("IMPRESS_PREBUILTS_DIR").ok().map(PathBuf::from),
        Some(repo_root.join("../../external/impress-prebuilts")),
        Some(repo_root.join("../../../external/impress-prebuilts")),
        Some(repo_root.join("external/impress-prebuilts")),
    ];

    let impress_dir = candidate_dirs
        .into_iter()
        .flatten()
        .find(|p| p.exists())
        .expect("Could not find external/impress-prebuilts directory");

    let src_lib_so = if target_os == "linux" && target_arch == "x86_64" {
        if impress_dir.join("libimpress_linux_x86_64.so").exists() {
            impress_dir.join("libimpress_linux_x86_64.so")
        } else {
            impress_dir.join("libimpress.so")
        }
    } else if target_os == "android" {
        if target_arch == "arm64" && impress_dir.join("libimpress_arm64.so").exists() {
            impress_dir.join("libimpress_arm64.so")
        } else if target_arch == "x86_64" && impress_dir.join("libimpress_x86_64.so").exists() {
            impress_dir.join("libimpress_x86_64.so")
        } else {
            impress_dir.join("libimpress.so")
        }
    } else {
        impress_dir.join("libimpress.so")
    };

    println!("cargo:rerun-if-changed={}", src_lib_so.display());
    println!("cargo:rerun-if-changed={}", impress_dir.join("include/impress.h").display());

    let out_lib_dir = output_dir.join("lib");
    let out_include_dir = output_dir.join("include");
    fs::create_dir_all(&out_lib_dir).expect("Failed to create out lib dir");
    fs::create_dir_all(&out_include_dir).expect("Failed to create out include dir");

    let dest_lib_so = out_lib_dir.join("libimpress.so");
    let dest_header = out_include_dir.join("impress.h");

    let _ = fs::copy(&src_lib_so, &dest_lib_so);
    let _ = fs::copy(impress_dir.join("include/impress.h"), &dest_header);

    println!("cargo:rustc-link-search=native={}", out_lib_dir.display());
    println!("cargo:rustc-link-lib=dylib=impress");
    if target_os == "linux" {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", out_lib_dir.display());
        println!("cargo:rustc-link-arg=-Wl,-rpath,$$ORIGIN");
    }

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=impress-wrapper.h");

    let include_arg = format!("-I{}", out_include_dir.display());

    let bindings = bindgen::Builder::default()
        .header("impress-wrapper.h")
        .clang_arg("-v")
        .clang_arg(include_arg)
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .generate_comments(false)
        .rustified_enum("Impress.*")
        .allowlist_item("Impress.*")
        .generate()
        .expect("Unable to generate Impress bindings");

    let out_file = output_dir.join("impress_bindgen.rs");
    bindings.write_to_file(&out_file).expect("Couldn't write bindings!");

    println!("Bindings generated: {}", out_file.to_str().unwrap());
}
