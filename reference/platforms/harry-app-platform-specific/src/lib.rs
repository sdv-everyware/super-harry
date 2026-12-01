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

//! This crate implements a platform-agnostic package, selecting the correct dependencies and
//! implementations for the build target and features.

/// Assembles a `har_platform_api` implementation based on the current platform and whether or
/// not headless rendering is to be used.
pub mod har_platform {
    // 1. Core Subsystems (Audio, Camera, Vehicle Data, Tracing, Test Support):
    // Wildcard re-export inherits all active modules from the underlying host platform.
    // When the `headless` feature is enabled, the platform crates automatically
    // configure out their windowed looper module.
    #[cfg(target_os = "linux")]
    pub use har_platform_linux::*;

    #[cfg(target_os = "android")]
    pub use har_platform_android::*;

    // 2. Looper Subsystem Override:
    // When headless is active, splice in the headless looper implementation.
    #[cfg(feature = "headless")]
    pub use har_looper_headless::looper;

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    compile_error!("Unsupported target_os.");
}

use har_platform_api::error::Error;
use har_platform_api::looper::{Looper, LooperOptions, RenderToken, RendererHelper};

/// Creates a platform-specific looper implementation.
/// - `options`: The options to apply
/// - `renderer_factory`: The factory to use to load resources.
#[tracing::instrument(skip_all)]
pub fn create_looper<
    FactoryType: RendererHelper + 'static,
    FrameCallbackType: Fn(RenderToken) + 'static,
>(
    options: LooperOptions,
    renderer_factory: FactoryType,
    on_frame_complete_callback: FrameCallbackType,
) -> Result<impl Looper<FactoryType>, Error> {
    // Using the platform-specific import.
    har_platform::looper::LooperImpl::new(options, renderer_factory, on_frame_complete_callback)
}
