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

//! This crate provides a grpcio based client implementation for the Harry services.

/// Contains the individual gRPC client implementations.
mod clients;

/// A channel builder.
pub(crate) mod channel;

/// The combined client that provides a unified interface for all Harry gRPC services.
pub use clients::combined_client;
/// A gRPC client for the debug service.
pub use clients::debug_client;
/// A gRPC client for the driver UI service.
pub use clients::driver_ui_client;
/// A gRPC client for the legacy vehicle data service.
pub use clients::vehicle_data_client;
