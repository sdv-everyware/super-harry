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

use std::fmt;

/// Represents an error that occurs when parsing a color format string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorFormatError {
    /// The provided string does not match any known color format.
    InvalidFormat(String),
}
impl fmt::Display for ColorFormatError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ColorFormatError::InvalidFormat(format) => {
                write!(f, "Invalid color format: {}", format)
            }
        }
    }
}
impl std::error::Error for ColorFormatError {}

/// Defines the pixel color formats supported by the rendering system.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash, Ord, PartialOrd, Default)]
pub enum ColorFormat {
    /// 32-bit ARGB format (Alpha, Red, Green, Blue), 8 bits per channel.
    #[default]
    ARGB8888,
    /// 32-bit ABGR format (Alpha, Blue, Green, Red), 8 bits per channel.
    ABGR8888,
}
impl fmt::Display for ColorFormat {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ColorFormat::ARGB8888 => write!(f, "ARGB8888"),
            ColorFormat::ABGR8888 => write!(f, "ABGR8888"),
        }
    }
}
impl std::str::FromStr for ColorFormat {
    type Err = ColorFormatError;

    fn from_str(format_str: &str) -> Result<Self, Self::Err> {
        match format_str.to_uppercase().as_str() {
            "ARGB8888" => Ok(ColorFormat::ARGB8888),
            "ABGR8888" => Ok(ColorFormat::ABGR8888),
            _ => Err(ColorFormatError::InvalidFormat(format_str.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_color_format_error_display() {
        let error = ColorFormatError::InvalidFormat("INVALID".to_string());
        assert_eq!(format!("{}", error), "Invalid color format: INVALID");
    }

    #[test]
    fn test_color_format_display() {
        assert_eq!(format!("{}", ColorFormat::ARGB8888), "ARGB8888");
        assert_eq!(format!("{}", ColorFormat::ABGR8888), "ABGR8888");
    }

    #[test]
    fn test_color_format_from_str_valid() {
        assert_eq!(ColorFormat::from_str("ARGB8888"), Ok(ColorFormat::ARGB8888));
        assert_eq!(ColorFormat::from_str("ABGR8888"), Ok(ColorFormat::ABGR8888));
        assert_eq!(ColorFormat::from_str("argb8888"), Ok(ColorFormat::ARGB8888));
        assert_eq!(ColorFormat::from_str("abgr8888"), Ok(ColorFormat::ABGR8888));
        assert_eq!(ColorFormat::from_str("ArGb8888"), Ok(ColorFormat::ARGB8888));
    }

    #[test]
    fn test_color_format_from_str_invalid() {
        let result = ColorFormat::from_str("INVALID");
        assert_eq!(result, Err(ColorFormatError::InvalidFormat("INVALID".to_string())));
    }

    #[test]
    fn test_color_format_default() {
        assert_eq!(ColorFormat::default(), ColorFormat::ARGB8888);
    }
}
