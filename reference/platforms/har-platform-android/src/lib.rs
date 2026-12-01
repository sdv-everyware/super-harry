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
//! This crate provides a reference implementation of the HAR platform API for Android.

/// Provides audio functionality.
pub mod audio;
// These `target_os` directives are included to alleviate errors seen by `rust-analyzer`.
// As rust analyzer builds across all features, it's building these even in a linux dev environment.
// Sometimes that's okay, but in this case the generation of the Android utils lib fails for lack of
// android tooling.
/// Provides camera functionality.
#[cfg(target_os = "android")]
pub mod camera;
/// Provides a looper for event handling.
#[cfg(all(target_os = "android", not(feature = "headless")))]
pub mod looper;
/// The calls of the Power HAL that `power_hal` makes, without the library that the build
/// generates from the HAL's interface: that library is not allowed in an APEX.
#[cfg(all(target_os = "android", feature = "power-hal", not(feature = "headless")))]
mod power_aidl;
/// Tells the device's Power HAL of the work of a looper. Only the looper uses it, so it is built
/// only where the looper is.
#[cfg(all(target_os = "android", feature = "power-hal", not(feature = "headless")))]
mod power_hal;
/// Provides tracing functionality.
#[cfg(all(target_os = "android", feature = "tracing-android"))]
pub mod tracing;
/// Provides vehicle data functionality.
pub mod vehicle_data;

/// Provides test support for the platform.
#[cfg(feature = "platform-test-support")]
pub mod test_support;

#[cfg(feature = "platform-test-support")]
#[macro_use]
extern crate lazy_static;
