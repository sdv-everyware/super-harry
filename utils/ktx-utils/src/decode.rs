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

use crate::common::KtxVulkanFormat;
use crate::common::*;
use crate::dfd::*;
use crate::error::KtxError;
use crate::header::*;
use crate::kvd::*;
use crate::Ktx2Info;

/// Determines whether the given data is in KTX2 format.
pub fn is_ktx2(data: &[u8]) -> bool {
    data.starts_with(&KTX2_IDENTIFIER)
}

/// Decodes KTX2 file data from a byte slice.
pub fn decode(data: &[u8]) -> Result<Ktx2Info, KtxError> {
    // --- Header Parsing ---
    if data.len() < HEADER_FIXED_SIZE {
        return Err(KtxError::DataTooShort("Fixed Header".to_string()));
    }

    let mut header = Ktx2Header::default();
    header.identifier.copy_from_slice(&data[0..12]);
    if header.identifier != KTX2_IDENTIFIER {
        return Err(KtxError::InvalidIdentifier);
    }

    // Read the fixed part of the header
    header.vk_format = KtxVulkanFormat::from(read_u32_le(&data[12..16]));
    header.type_size = read_u32_le(&data[16..20]);
    header.pixel_width = read_u32_le(&data[20..24]);
    header.pixel_height = read_u32_le(&data[24..28]);
    header.pixel_depth = read_u32_le(&data[28..32]);
    header.layer_count = read_u32_le(&data[32..36]);
    header.face_count = read_u32_le(&data[36..40]);
    header.level_count = read_u32_le(&data[40..44]);
    header.supercompression_scheme = read_u32_le(&data[44..48]);
    header.dfd_byte_offset = read_u32_le(&data[48..52]);
    header.dfd_byte_length = read_u32_le(&data[52..56]);
    header.kvd_byte_offset = read_u32_le(&data[56..60]);
    header.kvd_byte_length = read_u32_le(&data[60..64]);
    header.sgd_byte_offset = read_u64_le(&data[64..72]);
    header.sgd_byte_length = read_u64_le(&data[72..80]);

    // --- Level Index Parsing ---
    let num_levels = header.level_count.max(1) as usize;
    let levels_size = num_levels * LEVEL_INDEX_ENTRY_SIZE;
    let header_end = HEADER_FIXED_SIZE + levels_size;
    if data.len() < header_end {
        return Err(KtxError::DataTooShort("Level Index".to_string()));
    }

    for i in 0..num_levels {
        let start = HEADER_FIXED_SIZE + i * LEVEL_INDEX_ENTRY_SIZE;
        header
            .levels
            .push(LevelIndexEntry::from_bytes(&data[start..start + LEVEL_INDEX_ENTRY_SIZE]));
    }

    // --- DFD Parsing ---
    let dfd_start = header.dfd_byte_offset as usize;
    let dfd_end = dfd_start + header.dfd_byte_length as usize;
    if dfd_start < header_end || dfd_end > data.len() || header.dfd_byte_length == 0 {
        return Err(KtxError::InvalidDfdBounds);
    }
    let dfd_data = &data[dfd_start..dfd_end];

    if dfd_data.len() < 4 {
        return Err(KtxError::DataTooShort("DFD Total Size".to_string()));
    }
    let dfd_total_size = read_u32_le(&dfd_data[0..4]) as usize;
    if dfd_total_size != header.dfd_byte_length as usize {
        return Err(KtxError::DfdSizeMismatch);
    }

    let mut dfd_info = DfdInfo::default();
    let mut offset = 4; // Start after dfdTotalSize
    while offset < dfd_total_size {
        if offset + std::mem::size_of::<DfdBlockHeader>() > dfd_total_size {
            return Err(KtxError::DataTooShort("DFD Block Header".to_string()));
        }
        let block_header = DfdBlockHeader::from_bytes(&dfd_data[offset..]);
        let block_size = block_header.descriptor_block_size() as usize;
        let next_offset = offset + block_size;
        if block_size < std::mem::size_of::<DfdBlockHeader>() || next_offset > dfd_total_size {
            return Err(KtxError::InvalidDfdBlockSize);
        }

        if block_header.descriptor_type() == 0 {
            // Basic Data Format Descriptor
            if dfd_info.basic_block.is_some() {
                println!("Warning: Multiple Basic DFD blocks found, using the first one.");
            } else {
                let basic_block_offset = offset + std::mem::size_of::<DfdBlockHeader>();
                if basic_block_offset + std::mem::size_of::<DfdBasicBlock>() > next_offset {
                    return Err(KtxError::InvalidDfdBlockSize);
                }
                dfd_info.basic_block =
                    Some(DfdBasicBlock::from_bytes(&dfd_data[basic_block_offset..]));

                let samples_offset = basic_block_offset + std::mem::size_of::<DfdBasicBlock>();
                let num_samples = (block_size
                    - std::mem::size_of::<DfdBlockHeader>()
                    - std::mem::size_of::<DfdBasicBlock>())
                    / std::mem::size_of::<DfdSampleInfo>();

                if samples_offset + num_samples * std::mem::size_of::<DfdSampleInfo>() > next_offset
                {
                    return Err(KtxError::InvalidDfdBlockSize);
                }

                for i in 0..num_samples {
                    let sample_start = samples_offset + i * std::mem::size_of::<DfdSampleInfo>();
                    dfd_info.samples.push(DfdSampleInfo::from_bytes(&dfd_data[sample_start..]));
                }
            }
        } else {
            println!(
                "Warning: Skipping unsupported DFD block type: {}",
                block_header.descriptor_type()
            );
        }
        offset = next_offset;
    }

    // --- KVD Parsing ---
    let kvd_start = header.kvd_byte_offset as usize;
    let kvd_end = kvd_start + header.kvd_byte_length as usize;
    let kvd = if header.kvd_byte_length > 0 {
        if kvd_start < header_end || kvd_end > data.len() || kvd_start < dfd_end {
            return Err(KtxError::InvalidKvdBounds);
        }
        let kvd_data = &data[kvd_start..kvd_end];
        parse_kvd(kvd_data)?
    } else {
        Vec::new()
    };

    // --- SGD Parsing (Bounds Check Only) ---
    if header.sgd_byte_length > 0 {
        let sgd_start = header.sgd_byte_offset as usize;
        let sgd_end = sgd_start + header.sgd_byte_length as usize;
        let first_level_offset = header.levels[0].byte_offset as usize;

        if sgd_start < kvd_end || sgd_end > data.len() || sgd_end > first_level_offset {
            return Err(KtxError::InvalidSgdBounds);
        }
        println!(
            "Note: Supercompression Global Data found, {} bytes at offset {}.",
            header.sgd_byte_length, sgd_start
        );
    }

    Ok(Ktx2Info { header, dfd: dfd_info, kvd })
}
