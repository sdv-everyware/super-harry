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
use crate::error::KtxError;

/// Represents the value in a Key/Value pair, which can be a String or raw bytes.
#[derive(Debug, Clone)]
pub enum KvdValue {
    /// The value is a UTF-8 string.
    String(String),
    /// The value is raw byte data.
    Bytes(Vec<u8>),
}

/// Parses the Key/Value Data block from a byte slice.
pub(crate) fn parse_kvd(data: &[u8]) -> Result<Vec<(String, KvdValue)>, KtxError> {
    let mut kvd = Vec::new();
    let mut offset = 0;
    while offset < data.len() {
        if offset + 4 > data.len() {
            return Err(KtxError::KvdTooShort);
        }
        // Length of the key and value data for this pair.
        let key_value_len = read_u32_le(&data[offset..offset + 4]) as usize;
        offset += 4;

        if offset + key_value_len > data.len() {
            return Err(KtxError::KvdTooShort);
        }
        let key_value_data = &data[offset..offset + key_value_len];

        // Key is a null-terminated string.
        let key_end =
            key_value_data.iter().position(|&b| b == 0).ok_or(KtxError::KvdMissingNull)?;
        let key = std::str::from_utf8(&key_value_data[0..key_end])
            .map_err(|_| KtxError::KvdInvalidKey)?;

        // Value is the rest of the bytes after the key's null terminator.
        let value_bytes = &key_value_data[key_end + 1..];
        let value = match std::str::from_utf8(value_bytes) {
            Ok(s) => {
                // Trim the null terminator if the value is also a null-terminated string.
                if let Some(stripped) = s.strip_suffix('\0') {
                    KvdValue::String(stripped.to_string())
                } else {
                    KvdValue::String(s.to_string())
                }
            }
            Err(_) => KvdValue::Bytes(value_bytes.to_vec()),
        };
        kvd.push((key.to_string(), value));

        offset += key_value_len;
        // Add padding to align to the next 4-byte boundary.
        let padding = (4 - (offset % 4)) % 4;
        offset += padding;
    }
    Ok(kvd)
}
