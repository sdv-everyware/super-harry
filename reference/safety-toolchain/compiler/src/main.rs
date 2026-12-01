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

#![allow(missing_docs)]

use har_platform_api::error::Error;

fn main() -> Result<(), Error> {
    har_log::init_logger("HAR_Design_Compiler");

    // Parse options from command line args/default JSON files
    let options = har_design_compiler::compiler_configuration::find_configuration()?;

    // Execute core compiler loop
    har_design_compiler::run_compiler(options)
}
