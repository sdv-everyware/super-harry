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

//! This crate is the core of the Harry reference application.
//! It contains the application's state, actions, and UI model.

/// Handles audio assets and playback.
pub mod audio;
/// Handles application configuration.
pub mod configuration;
/// A vehicle data service abstraction.
pub mod data_channel;
/// Watches heartbeat messages and triggers timeouts.
pub mod heartbeat_watchdog;
/// Defines the application's state and actions.
pub mod state;
/// Provides logging for tests.
pub mod test_log;
/// Defines the UI model and presenter.
pub mod ui;
/// Handles user input.
pub mod user_input;
