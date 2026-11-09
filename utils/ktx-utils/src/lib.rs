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

//! # KTX 2.0 Utility Crate
//!
//! This crate provides utilities for decoding and encoding Khronos KTX 2.0 texture files.
//! It focuses on uncompressed formats, particularly RGBA8, and supports features like
//! premultiplied alpha.

mod common;
mod decode;
mod dfd;
mod encode;
mod encode_api;
mod error;
mod header;
mod image_data;
mod kvd;

pub use common::*;
pub use decode::*;
pub use dfd::*;
pub use encode::*;
pub use encode_api::*;
pub use error::*;
pub use header::*;
pub use image_data::*;
pub use kvd::*;

/// Holds the decoded information from a KTX2 file.
#[derive(Debug, Clone, Default)]
pub struct Ktx2Info {
    /// The main KTX2 header.
    pub header: Ktx2Header,
    /// The Data Format Descriptor information.
    pub dfd: DfdInfo,
    /// Key/Value data pairs.
    pub kvd: Vec<(String, KvdValue)>,
}

impl Ktx2Info {
    /// Extracts the image data for a specific mip level from the original byte slice.
    ///
    /// # Arguments
    /// * `level` - The 0-based index of the mip level to retrieve.
    /// * `original_bytes` - The full byte slice of the KTX2 file.
    ///
    /// # Returns
    /// A slice of the image data for the requested level, or None if the level index is out of bounds
    /// or the data range is invalid.
    pub fn get_image_data<'a>(&self, level: usize, original_bytes: &'a [u8]) -> Option<&'a [u8]> {
        if level >= self.header.levels.len() {
            return None;
        }
        let level_info = &self.header.levels[level];
        let start = level_info.byte_offset as usize;
        let end = start + level_info.byte_length as usize;
        if end > original_bytes.len() {
            return None;
        }
        Some(&original_bytes[start..end])
    }

    /// Checks if the alpha channel is premultiplied into the color channels.
    pub fn is_premultiplied(&self) -> bool {
        self.dfd.is_premultiplied()
    }

    /// Gets the value of a key from the Key/Value Data.
    pub fn get_kvd_value(&self, key: &str) -> Option<&KvdValue> {
        self.kvd.iter().find_map(|(k, v)| if k == key { Some(v) } else { None })
    }
}

/// Loads a KTX2 file from the given path and decodes it.
pub fn load_and_decode(file_path: &str) -> Result<Ktx2Info, KtxError> {
    let data = std::fs::read(file_path)?;
    decode(&data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{KtxVulkanFormat, HEADER_FIXED_SIZE, LEVEL_INDEX_ENTRY_SIZE};

    fn get_valid_encoded_rgba8() -> Vec<u8> {
        let width = 16;
        let height = 16;
        let params = EncodeParams::new_rgba8(width, height, true, true);
        let pixel_data_size = (width * height * 4) as usize;
        let level0_data: Vec<u8> = (0..pixel_data_size as u8).collect();
        let levels_data = vec![level0_data.as_slice()];
        encode(&params, &levels_data).expect("Encoding failed for test setup")
    }

    #[test]
    fn encode_decode_rgba8() {
        let width = 16;
        let height = 16;
        let is_srgb = true;
        let premultiplied = true;

        let params = EncodeParams::new_rgba8(width, height, is_srgb, premultiplied);

        let pixel_data_size = (width * height * 4) as usize;
        let level0_data: Vec<u8> = (0..pixel_data_size as u8).collect();

        let levels_data = vec![level0_data.as_slice()];

        let encoded_data = encode(&params, &levels_data).expect("Encoding failed");

        let decoded_info = decode(&encoded_data).expect("Decoding failed");

        // Check header fields
        assert_eq!(decoded_info.header.vk_format, KtxVulkanFormat::R8g8b8a8Srgb);
        assert_eq!(decoded_info.header.pixel_width, width);
        assert_eq!(decoded_info.header.pixel_height, height);
        assert_eq!(decoded_info.header.level_count, 1);

        // Check DFD
        let basic_block = decoded_info.dfd.basic_block.expect("DFD basic block missing");
        assert_eq!(basic_block.color_model, ColorModel::Rgbsda as u8);
        assert_eq!(basic_block.transfer_function, TransferFunction::Srgb as u8);
        assert!(basic_block.flags.contains(DfdFlags::ALPHA_PREMULTIPLIED));
        assert_eq!(decoded_info.dfd.samples.len(), 4);

        // Check image data
        let decoded_level0_data =
            decoded_info.get_image_data(0, &encoded_data).expect("Failed to get level 0 data");
        assert_eq!(decoded_level0_data, level0_data.as_slice());
    }

    #[test]
    fn test_is_premultiplied() {
        let width = 16;
        let height = 16;

        // Test with premultiplied = true
        let params_true = EncodeParams::new_rgba8(width, height, true, true);
        let pixel_data_size = (width * height * 4) as usize;
        let level0_data: Vec<u8> = (0..pixel_data_size as u8).collect();
        let levels_data = vec![level0_data.as_slice()];
        let encoded_true = encode(&params_true, &levels_data).expect("Encoding failed");
        let decoded_true = decode(&encoded_true).expect("Decoding failed");
        assert!(decoded_true.is_premultiplied());

        // Test with premultiplied = false
        let params_false = EncodeParams::new_rgba8(width, height, true, false);
        let encoded_false = encode(&params_false, &levels_data).expect("Encoding failed");
        let decoded_false = decode(&encoded_false).expect("Decoding failed");
        assert!(!decoded_false.is_premultiplied());
    }

    #[test]
    fn test_dfd_helpers() {
        let encoded_data = get_valid_encoded_rgba8();
        let decoded_info = decode(&encoded_data).expect("Decoding failed");
        assert!(decoded_info.dfd.is_premultiplied());
        assert_eq!(decoded_info.dfd.transfer_function(), Some(TransferFunction::Srgb));
        assert_eq!(decoded_info.dfd.color_model(), Some(ColorModel::Rgbsda));
    }

    #[test]
    fn test_kvd_helper() {
        let mut params = EncodeParams::new_rgba8(8, 8, true, true);
        let test_key = "MyKey";
        let test_value = vec![0, 159, 146, 150]; // Invalid UTF-8 sequence
                                                 // Ensure the value is stored as Bytes for this test
        params.kvd.push((test_key.to_string(), test_value.clone()));

        let test_key_str = "MyStringKey";
        let test_value_str = "Hello KTX";
        params.kvd.push((test_key_str.to_string(), test_value_str.as_bytes().to_vec()));

        let level0_data: Vec<u8> = vec![0; 8 * 8 * 4];
        let levels_data = vec![level0_data.as_slice()];
        let encoded_data = encode(&params, &levels_data).unwrap();
        let decoded_info = decode(&encoded_data).expect("Decoding failed");

        match decoded_info.get_kvd_value(test_key) {
            Some(KvdValue::Bytes(b)) => assert_eq!(b, &test_value),
            _ => panic!("Expected KvdValue::Bytes for MyKey"),
        }
        match decoded_info.get_kvd_value(test_key_str) {
            Some(KvdValue::String(s)) => assert_eq!(s, test_value_str),
            _ => panic!("Expected KvdValue::String for MyStringKey"),
        }
        assert!(decoded_info.get_kvd_value("NotFound").is_none());
    }

    #[test]
    fn test_decode_invalid_identifier() {
        let mut data = get_valid_encoded_rgba8();
        data[0] = 0; // Corrupt identifier
        let result = decode(&data);
        assert!(matches!(result, Err(KtxError::InvalidIdentifier)));
    }

    #[test]
    fn test_decode_header_too_short() {
        let data = get_valid_encoded_rgba8();
        let result = decode(&data[0..HEADER_FIXED_SIZE - 1]);
        assert!(matches!(result, Err(KtxError::DataTooShort(_))));
    }

    #[test]
    fn test_decode_level_index_too_short() {
        let data = get_valid_encoded_rgba8();
        let header_size = HEADER_FIXED_SIZE + LEVEL_INDEX_ENTRY_SIZE;
        let result = decode(&data[0..header_size - 1]);
        assert!(matches!(result, Err(KtxError::DataTooShort(_))));
    }

    #[test]
    fn test_decode_dfd_too_short() {
        let mut data = get_valid_encoded_rgba8();
        let info = decode(&data).unwrap();
        let dfd_offset = info.header.dfd_byte_offset as usize;
        data.truncate(dfd_offset + 4 - 1);
        let result = decode(&data);

        // Should fail bounds check first
        assert!(matches!(result, Err(KtxError::InvalidDfdBounds)));

        let mut data = get_valid_encoded_rgba8();
        data.truncate(dfd_offset + info.header.dfd_byte_length as usize - 1);
        let result = decode(&data);
        assert!(matches!(result, Err(KtxError::InvalidDfdBounds)));
    }

    #[test]
    fn test_decode_kvd_too_short() {
        let mut params = EncodeParams::new_rgba8(8, 8, true, true);
        params.kvd.push(("Test".to_string(), vec![1, 2, 3, 4]));
        let level0_data: Vec<u8> = vec![0; 8 * 8 * 4];
        let levels_data = vec![level0_data.as_slice()];
        let mut data = encode(&params, &levels_data).unwrap();

        let info = decode(&data).unwrap();
        let kvd_offset = info.header.kvd_byte_offset as usize;
        data.truncate(kvd_offset + info.header.kvd_byte_length as usize - 1);
        let result = decode(&data);
        assert!(matches!(result, Err(KtxError::InvalidKvdBounds)));
    }
}
