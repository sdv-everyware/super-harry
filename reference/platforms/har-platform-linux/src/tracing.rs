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
use tracing_subscriber::util::TryInitError;

#[cfg(feature = "tracing")]
use {
    chrono::offset::Local,
    std::fs::File,
    std::sync::Mutex,
    tracing_perfetto::PerfettoLayer,
    tracing_subscriber::{filter::LevelFilter, prelude::*, Layer},
};

/// Tracing struct for Linux targets
///
/// This struct is used to initialize tracing for Linux targets
/// It uses the `PerfettoLayer` to write tracing events to a Perfetto file
pub struct Tracing {
    #[cfg(feature = "tracing")]
    pub layer: PerfettoLayer<Mutex<File>>,
}

impl Default for Tracing {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracing {
    /// Creates and returns a new `Tracing` instance
    pub fn new() -> Tracing {
        /// Create layer with perfetto trace file if `tracing` feature is turned on
        #[cfg(feature = "tracing")]
        {
            let now = Local::now();
            let prefix = "/tmp/har_";
            let timestamp = now.format("%Y%m%y_%H%M%S");
            let extension = "pftrace";
            let filename = format!("{}{}.{}", prefix, timestamp, extension); // Construct the filename

            let file = File::create(&filename);
            let _layer = PerfettoLayer::new(Mutex::new(file.unwrap()));
            Tracing { layer: _layer }
        }

        #[cfg(not(feature = "tracing"))]
        Tracing {}
    }
}

/// Tracing implementation for linux targets
/// Traces are written directly to a Perfetto file
/// Logging to stdout is enabled using a layer
/// To turn on traces, we use the "tracing" feature, exposed on the CLI as "harry-tracing"
impl PlatformTracing for Tracing {
    fn init(self) -> Result<(), TryInitError> {
        /// Enable tracing and write traces to a perfetto file and write logs to stdout
        /// if `tracing` feature is turned on
        #[cfg(feature = "tracing")]
        {
            let mut tracing: Result<(), TryInitError> = Ok(());
            let stdout_log = tracing_subscriber::fmt::layer().with_filter(LevelFilter::INFO);
            tracing = tracing_subscriber::registry().with(self.layer).with(stdout_log).try_init();

            Ok(tracing.unwrap())
        }

        #[cfg(not(feature = "tracing"))]
        Ok(())
    }
}
