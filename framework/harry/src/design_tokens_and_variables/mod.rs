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
//! This module handles design tokens and variables, including their resolution.

// ### How variable resolution works using Collections and Modes ###
// Design Compose uses data structures such as ColorOrVar/NumOrVar to refer to
// a specific value, or a variable which defines a value. Variable values are grouped in
// "Collections" (themes) and Modes (e.g. Light/Dark mode)
//
// Variables define a default Collection, and Collections define a default Mode, which can
// be overridden on an app / view level. Resolving values on a high level is done as.
// For a given variable and current collection:
// 1. If it has a value for current collection -> Use this value.
// 2. If there is another variable matching by name in current collection -> Use its value.
// 3. If neither 1 or 2, fall back to value in variables default collection -> Use this.
// 4. If none above -> Use fallback value defined on Figma element.
//
// See variable_value_resolution for details on resolving which variable mode to use.
//
// In HAR variable references are resolved into values before rendering, so rendering code
// does not depend on, or need to be aware of how variables are resolved etc.

#[allow(clippy::module_inception)]
mod design_tokens_and_variables;
/// Defines a collection of local variables for UI theming.
pub mod local_variable_collection;
pub(crate) mod variable_resolution;
pub(crate) mod variable_value_resolution;

#[cfg(test)]
pub(crate) mod testing;

pub use design_tokens_and_variables::*;
