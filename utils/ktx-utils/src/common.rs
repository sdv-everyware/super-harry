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

use std::convert::TryInto;
/// The standard 12-byte identifier for KTX 2.0 files.
pub const KTX2_IDENTIFIER: [u8; 12] =
    [0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];
/// Size of the fixed part of the KTX2 header, before the Level Index.
pub const HEADER_FIXED_SIZE: usize = 80;
/// Size of a single Level Index entry.
pub const LEVEL_INDEX_ENTRY_SIZE: usize = 24;

/// Vulkan format codes relevant to KTX2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum KtxVulkanFormat {
    /// Vulkan format not specified.
    #[default]
    Undefined = 0,
    /// Vulkan VK_FORMAT_R8G8B8A8_UNORM.
    R8g8b8a8Unorm = 37,
    /// Vulkan VK_FORMAT_R8G8B8A8_SRGB.
    R8g8b8a8Srgb = 43,
    // Add other formats as needed
    /// Represents an unknown or unsupported Vulkan format.
    Unknown = 9999,
}

impl From<u32> for KtxVulkanFormat {
    fn from(value: u32) -> Self {
        match value {
            0 => Self::Undefined,
            37 => Self::R8g8b8a8Unorm,
            43 => Self::R8g8b8a8Srgb,
            _ => Self::Unknown,
        }
    }
}

impl From<KtxVulkanFormat> for u32 {
    fn from(value: KtxVulkanFormat) -> Self {
        value as u32
    }
}

/// Reads a u16 from a byte slice in little-endian order.
pub fn read_u16_le(input: &[u8]) -> u16 {
    u16::from_le_bytes(input[0..2].try_into().unwrap())
}

/// Reads a u32 from a byte slice in little-endian order.
pub fn read_u32_le(input: &[u8]) -> u32 {
    u32::from_le_bytes(input[0..4].try_into().unwrap())
}

/// Reads a u64 from a byte slice in little-endian order.
pub fn read_u64_le(input: &[u8]) -> u64 {
    u64::from_le_bytes(input[0..8].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_u16_le() {
        let data = [0x01, 0x02];
        assert_eq!(read_u16_le(&data), 0x0201);
    }

    #[test]
    fn test_read_u32_le() {
        let data = [0x01, 0x02, 0x03, 0x04];
        assert_eq!(read_u32_le(&data), 0x04030201);
    }

    #[test]
    fn test_read_u64_le() {
        let data = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
        assert_eq!(read_u64_le(&data), 0x0807060504030201);
    }

    #[test]
    fn test_ktx_vulkan_format_conversions() {
        assert_eq!(KtxVulkanFormat::from(0), KtxVulkanFormat::Undefined);
        assert_eq!(KtxVulkanFormat::from(37), KtxVulkanFormat::R8g8b8a8Unorm);
        assert_eq!(KtxVulkanFormat::from(43), KtxVulkanFormat::R8g8b8a8Srgb);
        assert_eq!(KtxVulkanFormat::from(9999), KtxVulkanFormat::Unknown);
        assert_eq!(KtxVulkanFormat::from(12345), KtxVulkanFormat::Unknown);

        assert_eq!(u32::from(KtxVulkanFormat::Undefined), 0);
        assert_eq!(u32::from(KtxVulkanFormat::R8g8b8a8Unorm), 37);
    }
}
