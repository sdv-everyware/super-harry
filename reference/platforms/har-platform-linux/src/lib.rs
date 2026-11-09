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

//! Platform-specific (Linux) implementation of the High Availability Renderer (HAR) interfaces.

/// Linux audio platform implementation.
pub mod audio;
/// Linux camera platform implementation.
pub mod camera;
#[cfg(not(feature = "headless"))]
/// Linux looper platform implementation.
pub mod looper;
#[cfg(target_os = "linux")]
/// Linux tracing platform implementation.
pub mod tracing;
/// Linux vehicle data platform implementation.
pub mod vehicle_data;

#[cfg(feature = "platform-test-support")]
pub mod test_support;

#[cfg(feature = "platform-test-support")]
#[macro_use]
extern crate lazy_static;
