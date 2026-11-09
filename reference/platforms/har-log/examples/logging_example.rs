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

//! A simple example to print some log statements on the guest or host.

/// Main function. Just prints some statements with various log levels.
pub fn main() {
    har_log::init_logger("har_logger_example");
    log::info!("This is an info log!");
    log::warn!("This is a warning log!");
    log::error!("This is an error log!");
    log::trace!("This is a trace log!");
    log::debug!("This is a debug log!");
}
