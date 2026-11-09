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

//! Layout engine for the High Availability Renderer (HAR).
//!
//! This crate provides the layout calculation logic, utilizing the Taffy crate.

extern crate log;
mod debug;
/// Traits for converting Squoosh types into Taffy types.
pub mod into_taffy;
/// The main layout manager that coordinates layout calculations.
pub mod layout_manager;
/// Logic for converting Squoosh Views into Taffy Nodes.
pub mod squoosh_conversion;

pub use layout_manager::{ComputedLayout, LayoutManager};
