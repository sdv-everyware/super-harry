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

//! Common utils for testing.

use log::debug;
use std::fmt::Debug;
use std::thread;
use std::time::Duration;
use std::time::Instant;

const SDV_DEFAULT_TEST_TIMEOUT_SECONDS: u64 = 30;

/// Returns the default timeout for SDV service bundle tests.
/// This timeout should be long enough to have SDV services
/// start after boot.
pub fn default_sdv_test_timeout() -> Duration {
    Duration::from_secs(SDV_DEFAULT_TEST_TIMEOUT_SECONDS)
}

/// Waits for a property value to become the given `expected_value`.
pub fn assert_property_value(property: &str, expected_value: &str, timeout: Duration) {
    assert_poll_condition(
        format!("Waiting for property: {property:?}={expected_value:?} failed"),
        timeout,
        || {
            // Get the property value.
            if let Ok(Some(current_value)) = rustutils::android::system_properties::read(property) {
                if current_value == expected_value {
                    Some(Ok::<(), ()>(()))
                } else {
                    None
                }
            } else {
                None
            }
        },
    );
}

/// Polls the `condition`` for the given `duration`.
/// The condition might return None to flag it's not ready to give a result.
/// The result can be `Ok(())` or an `Err(ERR)`.
pub fn assert_poll_condition<ERR: Debug, FN: Fn() -> Option<Result<(), ERR>>>(
    message: String,
    duration: Duration,
    condition: FN,
) {
    let start = Instant::now();
    while start.elapsed() < duration {
        if let Some(result) = condition() {
            result.unwrap_or_else(|_| panic!("{}", message));
            return;
        } else {
            debug!("Not ready yet: {message:?}");
            thread::sleep(Duration::from_millis(500));
        }
    }
    panic!("{}", message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_assert_poll_condition_immediate_success() {
        assert_poll_condition(
            "Should succeed immediately".to_string(),
            Duration::from_secs(1),
            || Some(Ok(())),
        );
    }

    #[test]
    #[should_panic(expected = "Should fail")]
    fn test_assert_poll_condition_failure() {
        assert_poll_condition("Should fail".to_string(), Duration::from_millis(100), || {
            Some(Err("Error"))
        });
    }
    #[test]
    #[should_panic(expected = "Timeout")]
    fn test_assert_poll_condition_timeout() {
        assert_poll_condition(
            "Timeout".to_string(),
            Duration::from_millis(100),
            || None, // Never ready
        );
    }

    #[test]
    fn test_assert_poll_condition_eventual_success() {
        let start = Instant::now();
        assert_poll_condition(
            "Should succeed eventually".to_string(),
            Duration::from_secs(2),
            || {
                if start.elapsed() > Duration::from_millis(100) {
                    Some(Ok(()))
                } else {
                    None
                }
            },
        );
    }

    #[test]
    fn test_default_sdv_test_timeout() {
        assert_eq!(default_sdv_test_timeout(), Duration::from_secs(30));
    }

    #[test]
    #[should_panic(expected = "Waiting for property")]
    fn test_assert_property_value_timeout() {
        // This test expects to panic because the property likely doesn't exist or won't match.
        // This covers the logic inside assert_property_value that handles failure/timeout.
        assert_property_value("non.existent.property", "some_value", Duration::from_millis(10));
    }
}
