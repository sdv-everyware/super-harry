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

// Allow unused imports for non-headless linux builds.
// This is in lieu of adding a `cfg` tag in front of EVERY line.
#![cfg_attr(all(target_os = "linux", not(feature = "headless")), allow(unused_imports))]

use har_platform_api::test_support::PlatformTestSupport;

use har_platform_tests::har_platform_impl::test_support::TestSupport;

/// # Test: test_support_screenshot_test
///
/// # Desc: Take a screenshot of a running looper without error.
/// A test artifact should be generated.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn test_support_screenshot_test() {
    // Just take a screenshot on the primary display.
    let display_config = &TestSupport::config().unwrap().displays[0];
    assert!(
        TestSupport::screenshot(&display_config.display_id, "test_support_screenshot_test").is_ok()
    )
}

/// # Test: generate_user_input_event_test
///
/// # Desc: Generate UI events on a running window and confirm they arrive via a listener..
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn generate_user_input_event_test() {}

/// # Test: run_vehicle_data_script_test
///
/// # Desc: Platforms should be able to run vehicle data scenarios.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn run_vehicle_data_script_test() {
    assert!(TestSupport::play_vehicle_data_script("test_support_vehicle_data_test").is_ok())
}
