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

//! Build script for the monitoring crate.
//! Generates code from the monitoring proto file

fn main() {
    protobuf_codegen::Codegen::new()
        .pure()
        .out_dir(std::env::var("OUT_DIR").unwrap())
        .inputs(["proto/monitoring.proto"])
        .include("proto/")
        .run_from_script();
}
