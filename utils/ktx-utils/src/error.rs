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

/// Errors that can occur during KTX2 encoding or decoding.
#[derive(Debug, thiserror::Error)]
pub enum KtxError {
    /// The file identifier does not match the KTX2 signature.
    #[error("Invalid KTX2 identifier")]
    InvalidIdentifier,
    /// The provided data is too short to contain the expected section.
    #[error("Data too short: {0}")]
    DataTooShort(String),
    /// The DFD offset or length in the header is invalid.
    #[error("Invalid DFD offset or length")]
    InvalidDfdBounds,
    /// The `dfdTotalSize` field in the DFD does not match the length in the header.
    #[error("DFD total size mismatch")]
    DfdSizeMismatch,
    /// An unsupported DFD block type was encountered.
    #[error("Unsupported DFD block type: {0}")]
    UnsupportedDfdBlockType(u32),
    /// The size of a DFD block is inconsistent with its content.
    #[error("DFD block size invalid")]
    InvalidDfdBlockSize,
    /// The KVD offset or length in the header is invalid.
    #[error("Invalid KVD offset or length")]
    InvalidKvdBounds,
    /// KVD data is truncated.
    #[error("KVD data too short")]
    KvdTooShort,
    /// A KVD key contains invalid UTF-8 characters.
    #[error("KVD key contains invalid UTF-8")]
    KvdInvalidKey,
    /// A KVD value expected to be a string contains invalid UTF-8.
    #[error("KVD value contains invalid UTF-8")]
    KvdInvalidValue,
    /// A KVD key is missing its null terminator.
    #[error("KVD key missing null terminator")]
    KvdMissingNull,
    /// The SGD offset or length in the header is invalid.
    #[error("Invalid SGD offset or length")]
    InvalidSgdBounds,
    /// An invalid mip level index was provided.
    #[error("Invalid level index: {0}")]
    InvalidLevelIndex(u32),
    /// The target buffer provided for copying data is too small.
    #[error("Target buffer too small. Needed {needed}, got {got}")]
    BufferTooSmall {
        /// The required buffer size.
        needed: usize,
        /// The actual buffer size provided.
        got: usize,
    },
    /// An I/O error occurred.
    #[error("I/O error: {0}")]
    IoError(#[from] std::io::Error),
    /// The requested functionality is not yet implemented.
    #[error("Function not implemented: {0}")]
    NotImplemented(String),
    /// A general error occurred during encoding.
    #[error("Encoding error: {0}")]
    EncodingError(String),
}
