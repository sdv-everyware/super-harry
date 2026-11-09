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

// Make platform specific implementations available to client code.
// NOTE: It is not yet possible to cleanly do this by aliasing crates
// in Cargo.toml, as different crates can't be aliased to the same name.
#[cfg(feature = "linux")]
pub use har_platform_linux::*;

#[cfg(feature = "android")]
pub use har_platform_android::*;

#[cfg(feature = "headless")]
pub use har_looper_headless::*;
