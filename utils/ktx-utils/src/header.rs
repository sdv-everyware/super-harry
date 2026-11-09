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

use crate::common::*;

/// The main header of a KTX2 file.
#[derive(Debug, Clone, Default)]
pub struct Ktx2Header {
    /// KTX2 file identifier.
    pub identifier: [u8; 12],
    /// The Vulkan format of the image data.
    pub vk_format: KtxVulkanFormat,
    /// The size of the element type in bytes.
    pub type_size: u32,
    /// Width of the base level image in pixels.
    pub pixel_width: u32,
    /// Height of the base level image in pixels.
    pub pixel_height: u32,
    /// Depth of the base level image in pixels (0 for 2D).
    pub pixel_depth: u32,
    /// Number of layers in the array texture (0 for non-array).
    pub layer_count: u32,
    /// Number of faces (1 for 2D, 6 for cubemaps).
    pub face_count: u32,
    /// Number of mipmap levels.
    pub level_count: u32,
    /// Supercompression scheme used.
    pub supercompression_scheme: u32,

    // Index to other sections
    /// Offset to the Data Format Descriptor.
    pub dfd_byte_offset: u32,
    /// Length of the Data Format Descriptor.
    pub dfd_byte_length: u32,
    /// Offset to the Key/Value Data.
    pub kvd_byte_offset: u32,
    /// Length of the Key/Value Data.
    pub kvd_byte_length: u32,
    /// Offset to the Supercompression Global Data.
    pub sgd_byte_offset: u64,
    /// Length of the Supercompression Global Data.
    pub sgd_byte_length: u64,

    /// Index for each mip level.
    pub levels: Vec<LevelIndexEntry>,
}

/// Entry in the Level Index, providing offset and size for a mip level's data.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct LevelIndexEntry {
    /// Byte offset of the level's image data from the start of the file.
    pub byte_offset: u64,
    /// Byte length of the level's image data (including padding for this level).
    pub byte_length: u64,
    /// Byte length of the level's image data after decompression, if supercompressed.
    pub uncompressed_byte_length: u64,
}

impl LevelIndexEntry {
    pub(crate) fn from_bytes(data: &[u8]) -> Self {
        Self {
            byte_offset: read_u64_le(&data[0..8]),
            byte_length: read_u64_le(&data[8..16]),
            uncompressed_byte_length: read_u64_le(&data[16..24]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_level_index_entry_from_bytes() {
        let mut data = vec![];
        data.extend_from_slice(&10u64.to_le_bytes()); // offset
        data.extend_from_slice(&20u64.to_le_bytes()); // length
        data.extend_from_slice(&30u64.to_le_bytes()); // uncompressed len

        let entry = LevelIndexEntry::from_bytes(&data);
        assert_eq!(entry.byte_offset, 10);
        assert_eq!(entry.byte_length, 20);
        assert_eq!(entry.uncompressed_byte_length, 30);
    }
}
