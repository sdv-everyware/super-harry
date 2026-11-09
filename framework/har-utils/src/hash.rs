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

//! Hashing utilities.

/// Implements the 64-bit FNV-1a hash.
///
/// This is a simple, fast, non-cryptographic hash that provides good distribution
/// and is stable across platforms and language versions. This stability is
/// critical for ensuring that hashes generated at build-time match hashes
/// generated at runtime.
///
/// # Arguments
///
/// * `bytes`: The byte slice to hash.
///
/// # Returns
///
/// A `u64` representing the FNV-1a hash of the input bytes.
fn fnv1a_hash(bytes: &[u8]) -> u64 {
    const FNV_PRIME: u64 = 1099511628211;
    const FNV_OFFSET_BASIS: u64 = 14695981039346656037;

    let mut hash = FNV_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Hashes a byte slice using the FNV-1a algorithm and formats the result as a
/// hexadecimal string.
///
/// This function is the primary entry point for creating stable, string-based
/// identifiers from content like shader source code.
///
/// # Arguments
///
/// * `bytes`: The byte slice to hash.
///
/// # Returns
///
/// A `String` containing the hexadecimal representation of the 64-bit hash.
pub fn fnv1a_hash_and_format(bytes: &[u8]) -> String {
    format!("{:x}", fnv1a_hash(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fnv1a_hash_and_format() {
        // A known value test case for FNV-1a.
        // The hash of "foobar" should be 0x85944171f73967e8.
        let input = "foobar";
        let expected_hash_str = "85944171f73967e8";
        let actual_hash_str = fnv1a_hash_and_format(input.as_bytes());
        assert_eq!(actual_hash_str, expected_hash_str);

        // Test an empty string.
        let empty_input = "";
        let expected_empty_hash_str = "cbf29ce484222325"; // FNV_OFFSET_BASIS
        let actual_empty_hash_str = fnv1a_hash_and_format(empty_input.as_bytes());
        assert_eq!(actual_empty_hash_str, expected_empty_hash_str);

        // Test that different strings produce different hashes.
        let input2 = "foobaz";
        let actual_hash2_str = fnv1a_hash_and_format(input2.as_bytes());
        assert_ne!(actual_hash_str, actual_hash2_str);
    }

    #[test]
    fn test_fnv1a_hash_unicode() {
        let input = "こんにちは"; // "Hello" in Japanese
        let hash = fnv1a_hash_and_format(input.as_bytes());
        // Verify it produces a valid hex string
        assert_eq!(hash.len(), 16);
        u64::from_str_radix(&hash, 16).expect("Should be valid hex");
    }

    #[test]
    fn test_fnv1a_hash_long_string() {
        let input = "a".repeat(1000);
        let hash = fnv1a_hash_and_format(input.as_bytes());
        assert_eq!(hash.len(), 16);
    }
}
