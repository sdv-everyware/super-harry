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

use impeller_rs_bindgen::ImpellerGetVersion;

/// Get the version of Impeller standalone API. This is the API that
/// will be accepted for validity checks when provided to the
/// context creation methods.
///
/// The current version of the API  is denoted by the
/// `IMPELLER_VERSION` macro. This version must be passed to APIs
/// that create top-level objects like graphics contexts.
/// Construction of the context may fail if the API version expected
/// by the caller is not supported by the library.
///
/// Since there are no API stability guarantees today, passing a
/// version that is different to the one returned by
/// `ImpellerGetVersion` will always fail.
///
/// Returns the version of the standalone API encoded as a 32-bit unsigned integer.
pub fn get_version() -> u32 {
    // SAFETY: Simple FFI call with no parameters.
    unsafe { ImpellerGetVersion() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_version() {
        assert_ne!(get_version(), 0);
    }
}
