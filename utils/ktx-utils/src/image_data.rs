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

use crate::error::KtxError;
use crate::Ktx2Info;

/// Retrieves a slice of the image data for a specific mip level.
///
/// The returned slice points directly into the `file_data` provided to `decode`.
pub fn get_level_image_data<'a>(
    info: &Ktx2Info,
    level: u32,
    file_data: &'a [u8],
) -> Result<&'a [u8], KtxError> {
    if level >= info.header.level_count {
        return Err(KtxError::InvalidLevelIndex(level));
    }

    let level_entry = &info.header.levels[level as usize];
    let start = level_entry.byte_offset as usize;
    let end = start + level_entry.byte_length as usize;
    if end > file_data.len() {
        return Err(KtxError::DataTooShort(format!("Level {} image data", level)));
    }
    Ok(&file_data[start..end])
}

/// Copies the image data for a specific mip level into the provided `target` buffer.
pub fn copy_level_image_data(
    info: &Ktx2Info,
    level: u32,
    file_data: &[u8],
    target: &mut [u8],
) -> Result<usize, KtxError> {
    let level_data = get_level_image_data(info, level, file_data)?;
    let data_len = level_data.len();
    if target.len() < data_len {
        return Err(KtxError::BufferTooSmall { needed: data_len, got: target.len() });
    }
    target[..data_len].copy_from_slice(level_data);
    Ok(data_len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::header::{Ktx2Header, LevelIndexEntry};
    use crate::Ktx2Info;

    fn create_test_info(levels: Vec<LevelIndexEntry>) -> Ktx2Info {
        Ktx2Info {
            header: Ktx2Header { level_count: levels.len() as u32, levels, ..Default::default() },
            ..Default::default()
        }
    }

    #[test]
    fn test_get_level_image_data_success() {
        let level0_data = vec![1, 2, 3, 4];
        let level1_data = vec![5, 6];
        // file layout: [padding: 10 bytes] [level0: 4 bytes] [level1: 2 bytes]
        let offset0 = 10;
        let offset1 = 14;

        let mut file_data = vec![0u8; 16]; // 10 + 4 + 2 = 16
        file_data[offset0..offset0 + 4].copy_from_slice(&level0_data);
        file_data[offset1..offset1 + 2].copy_from_slice(&level1_data);

        let levels = vec![
            LevelIndexEntry {
                byte_offset: offset0 as u64,
                byte_length: 4,
                uncompressed_byte_length: 4,
            },
            LevelIndexEntry {
                byte_offset: offset1 as u64,
                byte_length: 2,
                uncompressed_byte_length: 2,
            },
        ];
        let info = create_test_info(levels);

        let result0 = get_level_image_data(&info, 0, &file_data).unwrap();
        assert_eq!(result0, &level0_data);

        let result1 = get_level_image_data(&info, 1, &file_data).unwrap();
        assert_eq!(result1, &level1_data);
    }

    #[test]
    fn test_get_level_image_data_invalid_level() {
        let info = create_test_info(vec![]);
        let file_data = vec![];
        let result = get_level_image_data(&info, 0, &file_data);
        assert!(matches!(result, Err(KtxError::InvalidLevelIndex(0))));
    }

    #[test]
    fn test_get_level_image_data_out_of_bounds() {
        let levels =
            vec![LevelIndexEntry { byte_offset: 10, byte_length: 5, uncompressed_byte_length: 5 }];
        let info = create_test_info(levels);
        let file_data = vec![0u8; 10]; // Too short (need 15)

        let result = get_level_image_data(&info, 0, &file_data);
        assert!(matches!(result, Err(KtxError::DataTooShort(_))));
    }

    #[test]
    fn test_copy_level_image_data_success() {
        let level_data = vec![10, 20, 30];
        let offset = 5;
        let mut file_data = vec![0u8; 10];
        file_data[offset..offset + 3].copy_from_slice(&level_data);

        let levels = vec![LevelIndexEntry {
            byte_offset: offset as u64,
            byte_length: 3,
            uncompressed_byte_length: 3,
        }];
        let info = create_test_info(levels);

        let mut target = vec![0u8; 3];
        let copied_len = copy_level_image_data(&info, 0, &file_data, &mut target).unwrap();

        assert_eq!(copied_len, 3);
        assert_eq!(target, level_data);
    }

    #[test]
    fn test_copy_level_image_data_buffer_too_small() {
        let levels =
            vec![LevelIndexEntry { byte_offset: 0, byte_length: 5, uncompressed_byte_length: 5 }];
        let info = create_test_info(levels);
        let file_data = vec![0u8; 5];
        let mut target = vec![0u8; 4]; // Too small.

        let result = copy_level_image_data(&info, 0, &file_data, &mut target);
        assert!(matches!(result, Err(KtxError::BufferTooSmall { needed: 5, got: 4 })));
    }
}
