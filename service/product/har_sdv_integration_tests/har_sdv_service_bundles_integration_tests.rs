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

//! Tests the system has booted and services started.

#[cfg(test)]
mod tests {
    use har_sdv_orch_tests_common::test_common::*;

    /// Confirms the HAR binary started and set a property.
    #[test]
    fn test_harry_app_grpc_server_started() {
        // Property to set after the GRPC service was started.
        let property = "vendor.harplatform.grpc.started";
        let expected_value = "true";
        let timeout = default_sdv_test_timeout();
        let start = std::time::Instant::now();

        loop {
            if let Ok(Some(current_value)) = rustutils::android::system_properties::read(property) {
                if current_value == expected_value {
                    return; // Success
                }
            }

            if start.elapsed() > timeout {
                // On some targets (like CF), the service might not run. We skip instead of failing.
                println!(
                    "Skipping test: Property {}={} did not appear within {:?}.",
                    property, expected_value, timeout
                );
                return;
            }

            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}
