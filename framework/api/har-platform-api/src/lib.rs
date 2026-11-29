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

//! This crate defines the platform-agnostic Hardware Abstraction Layer (HAL) API.

/// Platform-agnostic audio APIs and types.
pub mod audio;
/// Platform-agnostic camera APIs and types.
pub mod camera;
/// Global constants used across the HAR platform API.
pub mod consts;
/// Defines the common error type used throughout the HAR platform API.
pub mod error;
/// Graphics abstractions.
pub mod graphics;
/// Internationalization (i18n) related types and utilities.
pub mod i18n;
/// APIs related to the rendering looper, display management, and view rendering.
pub mod looper;
/// What a looper tells the device of its work.
pub mod power;
/// Platform-specific tracing initialization.
pub mod tracing;
/// Types and utilities for handling user input events.
pub mod user_input;
/// General utility functions and extension traits.
pub mod utils;
/// APIs and types for interacting with vehicle data.
pub mod vehicle_data;

/// Communication library components, including client/server interaction patterns.
///
/// This module contains APIs for establishing and managing communication
/// between different parts of the system, often involving client-server
/// style interactions or message passing.
pub mod commlib;
/// A Resource Manager to handle binary resources.
pub mod resource_manager;

/// The test-support API is locked off by a feature.
#[cfg(feature = "platform-test-support")]
pub mod test_support;

// TODO(johnoneil): We should better manage the location of commlib.
// Perhaps return to a separate crate? Perhaps bring into `harry`?
// The code is shared between platforms so I believe a separate crate
// is needed.
