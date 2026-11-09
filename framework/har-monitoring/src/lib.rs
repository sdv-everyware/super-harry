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

//! The HAR Monitoring crate aims to provide a well integrated toolkit enabling users to monitor
//! performance and latencies within the HAR Framework, as well as in applications using the
//! HAR Framework.

/// Provides a default implementation for performance monitoring.
pub mod default_performance_monitor;
/// Utilities for tracking the rate of events.
pub mod event_rate;
/// A simple FPS monitor implementation.
pub mod fps_monitor;
/// Utilities for tracking and aggregating time to render frames.
pub mod frame_time;
/// Core traits and structures for HAR performance monitoring.
pub mod har_performance_monitor;
/// Tools for creating and managing latency histograms.
pub mod latency_histogram;
/// Defines tokens used for tracking latencies across different stages.
pub mod latency_tokens;
/// A simple FPS monitor implementation.
pub use fps_monitor::*;
/// Defines error types specific to the monitoring crate.
pub mod monitoring_error;
/// Utility for periodic logging of performance metrics.
pub mod performance_logger;
pub(crate) mod time_provider;
// Includes generated Protobuf code from the build script.
// This contains message definitions used for monitoring data.
#[cfg(not(soong))]
include!(concat!(env!("OUT_DIR"), "/mod.rs"));
#[cfg(soong)]
pub use har_monitoring_proto::monitoring;
