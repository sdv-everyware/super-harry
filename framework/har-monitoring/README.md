# HAR Monitoring

This crate provides a toolkit for monitoring performance and latencies within
the High Availability Renderer (HAR) framework and applications built using it.

## Overview

The `monitoring` crate offers tools to track key performance indicators (KPIs),
measure latencies of critical operations, and gather data for performance
analysis and debugging. It aims to be well-integrated with the HAR framework,
allowing developers to easily instrument their code.

## Key Components

- **`har_performance_monitor::HarPerformanceMonitor` Trait**: Defines the
  interface for a performance monitor. Implementations of this trait are
  responsible for recording performance events, calculating metrics, and
  potentially logging or exposing this data.

- **`default_performance_monitor::DefaultPerformanceMonitor`**: A default
  implementation of the `HarPerformanceMonitor` trait. It provides common
  monitoring functionalities like tracking frame times, event processing
  latencies, and other metrics.

- **`latency_tokens` Module**: This module introduces a token-based system for
  measuring latencies.

  - `ResolutionToken`: A token that is created when an operation starts. When
    the operation finishes, the token is "resolved" (often by being dropped),
    and the duration is recorded.
  - `DropToken`: A specialized token that automatically records latency when it
    goes out of scope (is dropped). This is useful for RAII-style latency
    tracking.

- **`latency_histogram::LatencyHistogram`**: A data structure for collecting and
  analyzing a distribution of latency measurements. It can provide statistics
  like mean, median, percentiles (e.g., 90th, 99th), and maximum latency.

- **`event_rate::EventRateMonitor`**: A utility for monitoring the rate of
  occurrence of specific events over time (e.g., frames per second, events
  processed per second).

- **`time_provider` Module**: Provides an abstraction for time sources, allowing
  for consistent time measurements across the monitoring system and facilitating
  testing with mock time.

- **`monitoring_error` Module**: Defines error types specific to the monitoring
  crate.

- **`proto` Module**: Contains Protocol Buffer definitions (generated from
  `.proto` files at build time via `prost-build`). This suggests that
  performance data might be serializable into a structured format for external
  consumption or analysis (e.g., by telemetry systems or performance
  dashboards).

- **`tracing` Feature**: When this Cargo feature is enabled, the crate
  integrates with the `tracing` ecosystem, allowing performance events to be
  emitted as trace spans or events. This can be very useful for correlating
  performance data with other application logs and traces.

## Usage

Developers can use this crate in several ways:

1. **Instantiate a `HarPerformanceMonitor`**: An instance of
   `DefaultPerformanceMonitor` (or a custom implementation) is created at
   application startup.

1. **Record Events**: Throughout the application code, especially in
   performance-critical sections, methods on the `HarPerformanceMonitor` are
   called to record events (e.g., `frame_start`, `frame_end`, `event_received`,
   `event_processed`).

1. **Measure Latencies with Tokens**:

   ```rust
   use crates::framework::monitoring::default_performance_monitor::DefaultPerformanceMonitor;
   use crates::framework::monitoring::har_performance_monitor::HarPerformanceMonitor;

   // Create a DefaultPerformanceMonitor
   let mut performance_monitor: DefaultPerformanceMonitor = DefaultPerformanceMonitor::new();

   // Using ResolutionToken
   let token = performance_monitor.start_latency_measurement("my_operation");
   // ... perform the operation ...
   performance_monitor.resolve_token(token);

   // Using DropToken
   {
       let _drop_token = performance_monitor.latency_drop_token("scoped_operation");
       // ... operation happens here ...
   } // Latency recorded when _drop_token is dropped
   ```

1. **Collect Histograms**: Latency measurements can be fed into
   `LatencyHistogram` instances for statistical analysis.

1. **Monitor Event Rates**: `EventRateMonitor` can be used to track frequencies
   of important events.

1. **Integration with Tracing**: If the `tracing` feature is enabled, these
   performance events and latencies can also be viewed in distributed tracing
   systems.

This crate is useful for understanding the performance characteristics of HAR
applications, identifying bottlenecks, and ensuring that real-time rendering
deadlines are met.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
