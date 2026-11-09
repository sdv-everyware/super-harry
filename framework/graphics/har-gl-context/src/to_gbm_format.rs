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

//! To GBM Format
//!
//! This converts ColorFormat to gbm::Format

use gbm::Format;
use har_types::color_format::ColorFormat;

/// Trait for converting a `ColorFormat` to a `gbm::Format`.
pub trait ToGbmFormat {
    /// Converts a `ColorFormat` to a `gbm::Format`.
    fn to_gbm_format(&self) -> Format;
}

impl ToGbmFormat for ColorFormat {
    fn to_gbm_format(&self) -> Format {
        match self {
            ColorFormat::ARGB8888 => Format::Argb8888,
            ColorFormat::ABGR8888 => Format::Abgr8888,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_format_to_gbm_format() {
        assert_eq!(ColorFormat::ARGB8888.to_gbm_format(), Format::Argb8888);
        assert_eq!(ColorFormat::ABGR8888.to_gbm_format(), Format::Abgr8888);
    }
}
