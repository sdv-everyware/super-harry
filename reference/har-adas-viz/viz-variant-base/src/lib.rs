// Copyright (C) 2026 The Android Open Source Project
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

//! `viz-variant-base` provides the foundational assets, shaders, and vehicle
//! visual configurations for rendering ADAS visualization features.
//!
//! This crate contains definitions for displaying ego structures, lane paths,
//! blindspots, and lateral indicators, operating as a reusable rendering base
//! for derived vehicle display variants.

#![allow(clippy::needless_range_loop)]
#![allow(clippy::type_complexity)]
// Strict rules for LLM generated code to prevent easy panics
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![deny(clippy::todo)]
#![deny(clippy::unimplemented)]

mod blindspot;
mod ego_customizations;
mod lane_highlight;
mod lane_line;
mod lateral_control_indicator;
mod parking_spline;
mod variant_base;

pub use crate::variant_base::*;
pub use ego_customizations::EgoCustomizations;
pub use lateral_control_indicator::LateralControlIndicatorSettings;
