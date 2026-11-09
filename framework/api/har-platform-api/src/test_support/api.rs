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

use crate::error::Error;
use crate::looper::DisplayId;
use crate::user_input::UserInputEvent;

/// Test display metadata.
/// This structure provides tests with information about the target platform.
///
pub struct TestDisplayConfig {
    /// The ID of the display.
    pub display_id: DisplayId,
    /// The width of the display in pixels.
    pub width: u32,
    /// The height of the display in pixels.
    pub height: u32,
}

/// Test configuration metadata.
/// This structure provides tests with information about target configuration.
/// The generic parameter DISPLAY_COUNT allows us to have a static array of known size.
pub struct TestConfig {
    /// The 0th display is the primary display of interest for the platform.
    /// The others in the vector (if they exist) may be used for multi-display setups.
    pub displays: Vec<TestDisplayConfig>,
    /// A string path describing where test artifacts are to be written on this platform.
    pub artifacts: &'static str,
    /// A string path describing where test scripts are to be accessed on this platform.
    pub script: &'static str,
}

/// Trait for platform-specific test support functionality.
pub trait PlatformTestSupport {
    /// Platform implementations should be able to provide system metadata to guide test code.
    ///
    fn config() -> Result<&'static TestConfig, Error>;

    /// Platform implementations should be able to generate screenshots of a known display for testing/verification purposes.
    ///
    /// # Arguments
    ///
    /// * `display_id` - A `har_platform_api::looper::DisplayID` describing the display to screenshot.
    /// * `filename` - Filename of screenshot to be generated. Full path not required as it should be generated in a known artifacts dir.
    /// * `window_id` - An optional string used to identify the window to screenshot on platforms that require it.
    ///
    /// # Writes a full display screenshot to the specified file path on success and a `har_platform_api::error::Error` on Error.
    /// Platforms should provide an adequately descriptive error to aid debugging.
    ///
    fn screenshot(display_id: &DisplayId, filename: &str) -> Result<(), Error>;

    /// Platform implementations should be able to start scripted Vehicle Data scenarios.
    ///
    /// # Arguments
    ///
    /// * `script_id` - A string identifier for the vehicle data script to be played.
    ///
    /// # Returns `Ok(())` on success and a `har_platform_api::error::Error` on Error.
    /// Platforms should provide an adequately descriptive error to aid debugging.
    ///
    fn play_vehicle_data_script(script_id: &str) -> Result<(), Error>;

    /// Platform implementations should be able to generate synthetic test user input events for testing/verification purposes.
    ///
    /// # Arguments
    ///
    /// * `display_id` - A `har_platform_api::looper::DisplayID describing the display to generate the UserInputEvent.
    /// * `user_input_event` - A `har_platform_api::user_input::UserInputEvent` representing the synthetic user input event..
    ///
    /// # Returns `Ok(())` on success and a `har_platform_api::error::Error` on Error.
    /// Platforms should provide an adequately descriptive error to aid debugging.
    ///
    fn generate_user_input_event(
        display_id: DisplayId,
        user_input_event: UserInputEvent,
    ) -> Result<(), Error>;
}
