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

//! HAR Tracing - Utilities for tracing.

/// HAR Tracing module
pub mod har_tracing;

#[cfg(test)]
mod tests {
    use crate::har_tracing::HarTracingError;

    #[test]
    fn test_error_display() {
        let err = HarTracingError::InitError("failed".to_string());
        assert_eq!(format!("{}", err), "Tracing initialization failed: failed");
    }
}
