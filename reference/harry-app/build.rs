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

//! Build script for harry_app.

//! This script is responsible for configuring the build for different targets.
//! It detects the target platform and applies platform-specific configurations.

//! Currently supported platforms:
//! - Android (both x86_64 and arm64)

use std::env;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS")
        .expect("Required environment variable CARGO_CFG_TARGET_OS not defined.");

    if target_os == "android" {
        android_config();
    }
}

// Android supports both our Android emulator build (x86_64 linux) and SDVMedia (arm64 linux)
fn android_config() {
    // Statically linked C++ stdlib
    println!("cargo:rustc-link-lib=static=c++_static");
    println!("cargo:rustc-link-lib=static=c++abi");
}
