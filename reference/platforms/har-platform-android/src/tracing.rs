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

use har_platform_api::tracing::PlatformTracing;
use tracing_android_trace::AndroidTraceLayer;
use tracing_subscriber::prelude::*;
use tracing_subscriber::util::TryInitError;

/// Tracing struct for Android targets
///
/// This struct is used to initialize tracing for Android targets.
/// It uses the `AndroidTraceLayer` to send tracing events to the Android tracing system.
pub struct Tracing {
    pub layer: AndroidTraceLayer,
}

impl Tracing {
    pub fn new() -> Tracing {
        Tracing { layer: AndroidTraceLayer::new() }
    }
}

/// Tracing implementation for android targets
/// We use ATrace, traces are collected for instrumented functions only when
/// trace recording is turned on in Android
impl PlatformTracing for Tracing {
    fn init(self) -> Result<(), TryInitError> {
        Ok(tracing_subscriber::registry().with(self.layer).try_init().unwrap())
    }
}
