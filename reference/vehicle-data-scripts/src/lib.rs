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

//! This crate contains a reference implementation of a vehicle data provider.

// Suppressing all unused values in this crate.
// This should be removed when this crate is integrated in Harry.
#![allow(missing_docs)]
#![allow(noop_method_call)]
#![allow(unused)]
#![allow(clippy::assign_op_pattern)]
#![allow(clippy::derivable_impls)]
#![allow(clippy::field_reassign_with_default)]
#![allow(clippy::manual_clamp)]
#![allow(clippy::match_like_matches_macro)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::redundant_field_names)]
#![allow(clippy::vec_init_then_push)]

mod adas_models;
mod carviz_objects;
/// Module that contains the data models for the demo vehicle.
pub mod models;
/// Module that contains the demo vehicle script.
pub mod script;
mod vs_demo;
