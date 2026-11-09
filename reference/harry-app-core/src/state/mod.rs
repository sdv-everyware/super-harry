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

//! This module defines the application's state and actions.

/// Defines the custom actions that can be dispatched to the state.
pub mod actions;
/// Defines the application's state.
pub mod app_state;
/// Defines the side effects that can be triggered by actions.
pub mod side_effects;

/// Defines the state of the ego car.
#[cfg(feature = "ego-car")]
pub mod ego_car;
/// Locally-defined themes.
pub mod themes;
/// Defines time-based features, such as delayed actions.
pub mod timer;
