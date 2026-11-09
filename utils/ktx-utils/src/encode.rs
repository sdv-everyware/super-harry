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
use crate::dfd::*;
use crate::encode_api::*;
use crate::error::KtxError;
use crate::header::*;
use std::cmp::max;

// --- Helper functions for writing ---
fn write_u16_le(value: u16, buffer: &mut Vec<u8>) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn write_u32_le(value: u32, buffer: &mut Vec<u8>) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn write_u64_le(value: u64, buffer: &mut Vec<u8>) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

// Aligns the given value up to the nearest multiple of alignment.
fn align_up(value: usize, alignment: usize) -> usize {
    if alignment == 0 {
        return value;
    }
    (value + alignment - 1) & !(alignment - 1)
}

// --- DFD Serialization ---
// Converts the DfdInfo struct into a byte vector representing the DFD block.
fn serialize_dfd(dfd_info: &DfdInfo) -> Result<Vec<u8>, KtxError> {
    let mut content_buffer = Vec::new();
    if let Some(basic_block) = &dfd_info.basic_block {
        let num_samples = dfd_info.samples.len();
        // Calculate the size of the DFD block content (header + basic block + all samples)
        let block_content_size = std::mem::size_of::<DfdBlockHeader>()
            + std::mem::size_of::<DfdBasicBlock>()
            + num_samples * std::mem::size_of::<DfdSampleInfo>();

        // --- DfdBlockHeader ---
        let header = DfdBlockHeader {
            vendor_id_descriptor_type: 0, // Khronos Basic DFD type
            version_number_descriptor_block_size: ((block_content_size as u32) << 16) | 2, // v. 2
        };
        write_u32_le(header.vendor_id_descriptor_type, &mut content_buffer);
        write_u32_le(header.version_number_descriptor_block_size, &mut content_buffer);
        // --- DfdBasicBlock ---
        content_buffer.push(basic_block.color_model);
        content_buffer.push(basic_block.color_primaries);
        content_buffer.push(basic_block.transfer_function);
        content_buffer.push(basic_block.flags.bits());
        content_buffer.push(basic_block.texel_block_dimension0);
        content_buffer.push(basic_block.texel_block_dimension1);
        content_buffer.push(basic_block.texel_block_dimension2);
        content_buffer.push(basic_block.texel_block_dimension3);
        content_buffer.push(basic_block.bytes_plane0);
        content_buffer.push(basic_block.bytes_plane1);
        content_buffer.push(basic_block.bytes_plane2);
        content_buffer.push(basic_block.bytes_plane3);
        content_buffer.push(basic_block.bytes_plane4);
        content_buffer.push(basic_block.bytes_plane5);
        content_buffer.push(basic_block.bytes_plane6);
        content_buffer.push(basic_block.bytes_plane7);

        // --- DfdSampleInfo array ---
        for sample in &dfd_info.samples {
            write_u16_le(sample.bit_offset_low, &mut content_buffer);
            content_buffer.push(sample.bit_length_minus_1);
            content_buffer.push(sample.channel_id_qualifiers);
            content_buffer.push(sample.sample_position0);
            content_buffer.push(sample.sample_position1);
            content_buffer.push(sample.sample_position2);
            content_buffer.push(sample.sample_position3);
            write_u32_le(sample.sample_lower, &mut content_buffer);
            write_u32_le(sample.sample_upper, &mut content_buffer);
        }
    } else {
        // Should not happen if build_dfd is correct
    }
    // The total size of the DFD section includes the dfdTotalSize field itself.
    let dfd_total_size = content_buffer.len() + 4;
    let mut buffer = Vec::with_capacity(dfd_total_size);
    write_u32_le(dfd_total_size as u32, &mut buffer); // dfdTotalSize
    buffer.extend_from_slice(&content_buffer);
    Ok(buffer)
}

// --- KVD Serialization ---
// Converts the Key/Value data vector into a byte vector.
fn serialize_kvd(kvd: &[(String, Vec<u8>)]) -> Result<Vec<u8>, KtxError> {
    let mut buffer = Vec::new();
    for (key, value) in kvd {
        let key_bytes = key.as_bytes();
        let key_value_len = key_bytes.len() + 1 + value.len(); // key + null + value
        write_u32_le(key_value_len as u32, &mut buffer);
        buffer.extend_from_slice(key_bytes);
        buffer.push(0); // Null terminator for key
        buffer.extend_from_slice(value);

        // Add padding to ensure the next KVD pair starts on a 4-byte boundary.
        let padding = (4 - (buffer.len() % 4)) % 4;
        buffer.resize(buffer.len() + padding, 0); // valuePadding
    }
    Ok(buffer)
}

// Generates a DfdInfo struct based on the EncodeParams.
fn build_dfd(params: &EncodeParams) -> Result<DfdInfo, KtxError> {
    if let Some(dfd) = &params.dfd_override {
        return Ok(dfd.clone());
    }

    if params.vk_format == KtxVulkanFormat::Undefined {
        return Err(KtxError::EncodingError(
            "vk_format cannot be UNDEFINED without dfd_override".to_string(),
        ));
    }
    let mut samples = Vec::new();
    let flags =
        if params.premultiplied { DfdFlags::ALPHA_PREMULTIPLIED } else { DfdFlags::ALPHA_STRAIGHT };
    let bytes_per_pixel;
    // Currently only supports RGBA8 formats
    if params.vk_format == KtxVulkanFormat::R8g8b8a8Unorm
        || params.vk_format == KtxVulkanFormat::R8g8b8a8Srgb
    {
        bytes_per_pixel = 4;
        samples.push(DfdSampleInfo {
            bit_offset_low: 0,
            bit_length_minus_1: 7,
            channel_id_qualifiers: RgbsdaChannelId::Red as u8,
            sample_position0: 0,
            sample_position1: 0,
            sample_position2: 0,
            sample_position3: 0,
            sample_lower: 0,
            sample_upper: 255,
        });
        samples.push(DfdSampleInfo {
            bit_offset_low: 8,
            bit_length_minus_1: 7,
            channel_id_qualifiers: RgbsdaChannelId::Green as u8,
            sample_position0: 0,
            sample_position1: 0,
            sample_position2: 0,
            sample_position3: 0,
            sample_lower: 0,
            sample_upper: 255,
        });
        samples.push(DfdSampleInfo {
            bit_offset_low: 16,
            bit_length_minus_1: 7,
            channel_id_qualifiers: RgbsdaChannelId::Blue as u8,
            sample_position0: 0,
            sample_position1: 0,
            sample_position2: 0,
            sample_position3: 0,
            sample_lower: 0,
            sample_upper: 255,
        });
        // Alpha channel is linear even if RGB is sRGB, as per KTX spec for VK_FORMAT_R8G8B8A8_SRGB
        let alpha_qualifiers = SampleQualifiers::LINEAR.bits();
        samples.push(DfdSampleInfo {
            bit_offset_low: 24,
            bit_length_minus_1: 7,
            channel_id_qualifiers: (RgbsdaChannelId::Alpha as u8) | alpha_qualifiers,
            sample_position0: 0,
            sample_position1: 0,
            sample_position2: 0,
            sample_position3: 0,
            sample_lower: 0,
            sample_upper: 255,
        });
    } else {
        return Err(KtxError::NotImplemented("DFD generation for this format".to_string()));
    }
    let basic_block = DfdBasicBlock {
        color_model: params.color_model as u8,
        color_primaries: params.color_primaries as u8,
        transfer_function: params.transfer_function as u8,
        flags,
        texel_block_dimension0: 0, // 1x1x1x1 texel block
        texel_block_dimension1: 0,
        texel_block_dimension2: 0,
        texel_block_dimension3: 0,
        bytes_plane0: bytes_per_pixel,
        ..Default::default()
    };
    Ok(DfdInfo { basic_block: Some(basic_block), samples })
}
/// Encodes image data into a KTX2 byte vector.
///
/// `params`: Defines the texture format and metadata.
/// `levels_data`: A slice of byte slices, one for each mip level, ordered from
/// level 0 (largest) to level_count - 1 (smallest).
pub fn encode(params: &EncodeParams, levels_data: &[&[u8]]) -> Result<Vec<u8>, KtxError> {
    if params.width == 0 || params.height == 0 {
        return Err(KtxError::EncodingError("Width and height must be non-zero".to_string()));
    }
    if levels_data.is_empty() {
        return Err(KtxError::EncodingError("levels_data cannot be empty".to_string()));
    }
    let level_count = levels_data.len() as u32;

    // Generate the DFD and KVD byte blobs to know their sizes.
    let dfd_info = build_dfd(params)?;
    let dfd_bytes = serialize_dfd(&dfd_info)?;
    let dfd_byte_length = dfd_bytes.len() as u32;

    let kvd_bytes = serialize_kvd(&params.kvd)?;
    let kvd_byte_length = kvd_bytes.len() as u32;

    // Calculate section offsets.
    let header_size = HEADER_FIXED_SIZE + (level_count as usize * LEVEL_INDEX_ENTRY_SIZE);
    let dfd_byte_offset = header_size as u32;
    let kvd_byte_offset = dfd_byte_offset + dfd_byte_length;
    let sgd_byte_offset = (kvd_byte_offset + kvd_byte_length) as u64; // No SGD support yet.

    if params.supercompression_scheme != 0 {
        return Err(KtxError::NotImplemented("Supercompression".to_string()));
    }

    let type_size = match params.vk_format {
        KtxVulkanFormat::R8g8b8a8Unorm => 1,
        KtxVulkanFormat::R8g8b8a8Srgb => 1,
        _ => return Err(KtxError::NotImplemented("Type size for this format".to_string())),
    };
    // --- Prepare Level Index Entries ---
    let mut level_entries = Vec::with_capacity(level_count as usize);
    let mut current_data_offset = sgd_byte_offset;
    let bytes_per_pixel = dfd_info.basic_block.map_or(0, |b| b.bytes_plane0 as usize);
    let texel_block_size = bytes_per_pixel; // For uncompressed formats.

    for i in 0..level_count {
        let level_data = levels_data[i as usize];
        let byte_length = level_data.len() as u64;

        if i > 0 {
            // mipPadding is required to align the start of each level's data
            // (after the first) to lcm(texel_block_size, 4).
            // Simplified for now, assumes texel_block_size is a multiple of 1, 2, or 4.
            let required_alignment = max(texel_block_size, 4);
            let padding = align_up(current_data_offset as usize, required_alignment) as u64
                - current_data_offset;
            current_data_offset += padding;
        }

        level_entries.push(LevelIndexEntry {
            byte_offset: current_data_offset,
            byte_length,
            uncompressed_byte_length: byte_length,
        });
        current_data_offset += byte_length;
    }

    let total_file_size = current_data_offset as usize;
    let mut buffer = Vec::with_capacity(total_file_size);

    // --- Write Header ---
    buffer.extend_from_slice(&KTX2_IDENTIFIER);
    write_u32_le(params.vk_format as u32, &mut buffer);
    write_u32_le(type_size, &mut buffer);
    write_u32_le(params.width, &mut buffer);
    write_u32_le(params.height, &mut buffer);
    write_u32_le(params.depth, &mut buffer);
    write_u32_le(params.layers, &mut buffer);
    write_u32_le(params.faces, &mut buffer);
    write_u32_le(level_count, &mut buffer);
    write_u32_le(params.supercompression_scheme, &mut buffer);

    write_u32_le(dfd_byte_offset, &mut buffer);
    write_u32_le(dfd_byte_length, &mut buffer);
    write_u32_le(kvd_byte_offset, &mut buffer);
    write_u32_le(kvd_byte_length, &mut buffer);
    write_u64_le(sgd_byte_offset, &mut buffer);
    write_u64_le(0, &mut buffer); // sgd_byte_length

    // --- Write Level Index ---
    for entry in &level_entries {
        write_u64_le(entry.byte_offset, &mut buffer);
        write_u64_le(entry.byte_length, &mut buffer);
        write_u64_le(entry.uncompressed_byte_length, &mut buffer);
    }

    // --- Write DFD ---
    buffer.extend_from_slice(&dfd_bytes);

    // --- Write KVD ---
    buffer.extend_from_slice(&kvd_bytes);

    // --- Write SGD --- (Skipped as length is 0)

    // --- Write Image Data ---
    for i in 0..level_count {
        let level_data = levels_data[i as usize];

        if i > 0 {
            let required_alignment = max(texel_block_size, 4);
            let current_pos = buffer.len();
            let padding = align_up(current_pos, required_alignment) - current_pos;
            buffer.resize(buffer.len() + padding, 0);
        }
        buffer.extend_from_slice(level_data);
    }

    Ok(buffer)
}
