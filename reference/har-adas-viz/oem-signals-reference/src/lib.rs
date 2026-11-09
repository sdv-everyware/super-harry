// Copyright (C) 2024 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Reference implementation of vehicle state and ADAS signal models.
//!
//! This crate contains common representations for various vehicle states,
//! ranging from core body data (doors, lights) to advanced driver
//! assistance signals (lanes, external objects).

/// Data models representing various vehicle states and objects.
pub mod models;
/// Processing logic for vehicle signals.
pub mod signals;

pub use signals::{filter_signals, FilterState, FilteredVehicleSignals, RawVehicleSignals};
