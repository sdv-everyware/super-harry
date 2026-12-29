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

/// Ego car state.
/// Updated from vehicle state.
/// From this struct, animation states will
/// be driven in the UiModel.
#[derive(Debug)]
pub struct EgoCarState {
    /// Is the driver door open or closed?
    pub driver_door_open: bool,
    /// Is the scene of the car on a display? Its renderer says so.
    pub on_screen: bool,
}

/// Provide a default
impl Default for EgoCarState {
    fn default() -> Self {
        EgoCarState { driver_door_open: false, on_screen: false }
    }
}
