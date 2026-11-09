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

//! This module handles user input.

use har_platform_api::user_input::UserInputEvent;

/// Converts keyboard input to vehicle data.
pub mod keyboard_to_vehicle_data;
/// Handles touch input.
pub mod touch_handler;

/// Trait for converting user input to custom actions for Harry-app.
pub trait UserInputEventHandler {
    /// Processes a user input event.
    fn process_user_input_event(
        &mut self,
        event: UserInputEvent,
    ) -> Option<crate::state::actions::CustomActions>;
}
