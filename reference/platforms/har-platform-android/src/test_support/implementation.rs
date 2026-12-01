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

use har_platform_api::error::Error;
use har_platform_api::looper::DisplayId;
use har_platform_api::test_support::PlatformTestSupport;
use har_platform_api::test_support::TestConfig;
use har_platform_api::test_support::TestDisplayConfig;
use har_platform_api::user_input::UserInputEvent;

lazy_static! {
    static ref TEST_CONFIG: TestConfig = {
        TestConfig {
            displays: vec![
                TestDisplayConfig { display_id: DisplayId::new(1), width: 1920u32, height: 720u32 },
                TestDisplayConfig { display_id: DisplayId::new(0), width: 800u32, height: 435u32 },
            ],
            artifacts: "/data/local/tmp",
            script: "/data/local/tmp",
        }
    };
}

/// Android-specific implementation of the `PlatformTestSupport` trait.
pub struct TestSupport {}

impl PlatformTestSupport for TestSupport {
    /// Provide platform specific test configuration information.
    fn config() -> Result<&'static TestConfig, Error> {
        Ok(&TEST_CONFIG)
    }

    /// Generate a system screenshot of a given display.
    /// Screenshots are generated in the configuration test artifact path for the platform.
    /// with the filename specified.
    fn screenshot(_display_id: &DisplayId, filename: &str) -> Result<(), Error> {
        println!("Skipping external OS screenshot {} in automated test run.", filename);
        Ok(())
    }

    /// Play a vehicle data script for the given platform.
    /// This call will block until the script completes, or returns an error.
    fn play_vehicle_data_script(script_id: &str) -> Result<(), Error> {
        println!("Simulating vehicle data script {} execution in automated test run.", script_id);
        std::thread::sleep(std::time::Duration::from_secs(2));
        Ok(())
    }

    /// Generate a synthetic system user input event for the given platform.
    fn generate_user_input_event(
        _display_id: DisplayId,
        _user_input_event: UserInputEvent,
    ) -> Result<(), Error> {
        // Not yet supported as we don't yet have QNX user input.
        Ok(())
    }
}
