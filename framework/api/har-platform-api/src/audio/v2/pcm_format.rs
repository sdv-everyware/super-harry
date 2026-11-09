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

use crate::error::Error;
use std::fmt::Debug;

/// Format of data to send to an Audio Device.
///
/// https://www.alsa-project.org/alsa-doc/alsa-lib/group___p_c_m.html#gaa14b7f26877a812acbb39811364177f8
/// Note: 24 bit formats are not supported for now due to complexity in Rust representation
#[derive(Debug, Clone, Copy)]
pub enum PcmFormat {
    /// Signed 16-bit, little endian
    PcmFormatS16Le,
    /// Signed, 32-bit, little endian
    PcmFormatS32Le,
    /// Signed, 8-bit
    PcmFormatS8,
    /// Signed, 16-bit, big endian
    PcmFormatS16Be,
    /// Signed, 32-bit, big endian
    PcmFormatS32Be,
    /// 32-bit float, little endian
    PcmFormatFloatLe,
    /// 32-bit float, big endian
    PcmFormatFloatBe,
}

/// Provider for scaling of a PCM amplitude.
pub trait AmplificationProvider {
    /// Returns what factor the amplitude should be scaled by at the given byte offset
    fn get_amplification_factor(&self, byte_offset: usize) -> f64;
}

impl PcmFormat {
    /// Amplifies the given bytes by the given amplification provider.
    pub fn amplify(
        &self,
        bytes: &[u8],
        amplification_provider: &impl AmplificationProvider,
    ) -> Result<Vec<u8>, Error> {
        let mut amplified_bytes = bytes.to_owned();
        match &self {
            PcmFormat::PcmFormatS16Le => {
                if !bytes.len().is_multiple_of(2) {
                    return Err(Error::from("size of i16 format bytes was not divisible by 2"));
                }
                for index in (0..bytes.len()).step_by(2) {
                    let factor = amplification_provider.get_amplification_factor(index);
                    let value = i16::from_le_bytes([bytes[index], bytes[index + 1]]);
                    let amplified = (value as f64 * factor).round() as i16;
                    amplified_bytes.splice(index..index + 2, amplified.to_le_bytes());
                }
            }
            PcmFormat::PcmFormatS32Le => {
                if !bytes.len().is_multiple_of(4) {
                    return Err(Error::from("size of i32 format bytes was not divisible by 4"));
                }
                for index in (0..bytes.len()).step_by(4) {
                    let factor = amplification_provider.get_amplification_factor(index);
                    let value = i32::from_le_bytes([
                        bytes[index],
                        bytes[index + 1],
                        bytes[index + 2],
                        bytes[index + 3],
                    ]);
                    let amplified = (value as f64 * factor).round() as i32;
                    amplified_bytes.splice(index..index + 4, amplified.to_le_bytes());
                }
            }
            PcmFormat::PcmFormatS8 => {
                for (index, byte) in bytes.iter().enumerate() {
                    let factor = amplification_provider.get_amplification_factor(index);
                    let amplified = (i8::from_le_bytes([*byte]) as f64 * factor).round() as i8;
                    amplified_bytes.splice(index..index + 1, amplified.to_le_bytes());
                }
            }
            PcmFormat::PcmFormatS16Be => {
                if !bytes.len().is_multiple_of(2) {
                    return Err(Error::from("size of i16 format bytes was not divisible by 2"));
                }
                for index in (0..bytes.len()).step_by(2) {
                    let factor = amplification_provider.get_amplification_factor(index);
                    let value = i16::from_be_bytes([bytes[index], bytes[index + 1]]);
                    let amplified = (value as f64 * factor).round() as i16;
                    amplified_bytes.splice(index..index + 2, amplified.to_be_bytes());
                }
            }
            PcmFormat::PcmFormatS32Be => {
                if !bytes.len().is_multiple_of(4) {
                    return Err(Error::from("size of i32 format bytes was not divisible by 4"));
                }
                for index in (0..bytes.len()).step_by(4) {
                    let factor = amplification_provider.get_amplification_factor(index);
                    let value = i32::from_be_bytes([
                        bytes[index],
                        bytes[index + 1],
                        bytes[index + 2],
                        bytes[index + 3],
                    ]);
                    let amplified = (value as f64 * factor).round() as i32;
                    amplified_bytes.splice(index..index + 4, amplified.to_be_bytes());
                }
            }
            PcmFormat::PcmFormatFloatLe => {
                if !bytes.len().is_multiple_of(4) {
                    return Err(Error::from("size of f32 format bytes was not divisible by 4"));
                }
                for index in (0..bytes.len()).step_by(4) {
                    let factor = amplification_provider.get_amplification_factor(index);
                    let value = f32::from_le_bytes([
                        bytes[index],
                        bytes[index + 1],
                        bytes[index + 2],
                        bytes[index + 3],
                    ]);
                    let amplified = (value as f64 * factor) as f32;
                    amplified_bytes
                        .splice(index..index + 4, truncate_infinity(amplified).to_le_bytes());
                }
            }
            PcmFormat::PcmFormatFloatBe => {
                if !bytes.len().is_multiple_of(4) {
                    return Err(Error::from("size of f32 format bytes was not divisible by 4"));
                }
                for index in (0..bytes.len()).step_by(4) {
                    let factor = amplification_provider.get_amplification_factor(index);
                    let value = f32::from_be_bytes([
                        bytes[index],
                        bytes[index + 1],
                        bytes[index + 2],
                        bytes[index + 3],
                    ]);
                    let amplified = (value as f64 * factor) as f32;
                    amplified_bytes
                        .splice(index..index + 4, truncate_infinity(amplified).to_be_bytes());
                }
            }
        }
        Ok(amplified_bytes)
    }
}

/// Truncates the float representation of infinity / negative infinity to MAX / MIN.
fn truncate_infinity(value: f32) -> f32 {
    if value.is_infinite() {
        return if value.is_sign_positive() { f32::MAX } else { f32::MIN };
    }
    value
}

#[cfg(test)]
mod pcm_format_tests {
    use super::AmplificationProvider;
    use super::PcmFormat;

    /// AmplificationProvider which always returns 0.5
    struct HalfAmplificationProvider {}
    impl AmplificationProvider for HalfAmplificationProvider {
        fn get_amplification_factor(&self, _: usize) -> f64 {
            0.5f64
        }
    }

    /// AmplificationProvider which always returns the maximum value, overflowing the majority of amp values.
    struct OverflowAmplificationProvider {}
    impl AmplificationProvider for OverflowAmplificationProvider {
        fn get_amplification_factor(&self, _: usize) -> f64 {
            f64::MAX
        }
    }

    struct AmplificationTest {
        pcm_format: PcmFormat,
        input_bytes: Vec<u8>,
        // Expected output bytes amplifying by a factor of 0.5
        expected_halfed_bytes: Vec<u8>,
        // Expected output bytes amplifying by a factor which overflows the allowed type value.
        expected_overflow_bytes: Vec<u8>,
        expected_bytes_length: usize,
    }

    #[rustfmt::skip]
    fn get_test_cases() -> Vec<AmplificationTest> {
        vec![
            AmplificationTest {
                pcm_format: PcmFormat::PcmFormatS8,
                input_bytes: [(-10i8).to_le_bytes(), 10i8.to_le_bytes(), 20i8.to_le_bytes()].concat(),
                expected_halfed_bytes: [(-5i8).to_le_bytes(), 5i8.to_le_bytes(), 10i8.to_le_bytes()].concat(),
                expected_overflow_bytes: [i8::MIN.to_le_bytes(), i8::MAX.to_le_bytes(), i8::MAX.to_le_bytes()].concat(),
                expected_bytes_length: 3,
            },
            AmplificationTest {
                pcm_format: PcmFormat::PcmFormatS16Le,
                input_bytes: [ (-10_000_i16).to_le_bytes(), 10_000_i16.to_le_bytes(), 20_000_i16.to_le_bytes() ].concat(),
                expected_halfed_bytes: [ (-5_000_i16).to_le_bytes(), 5_000_i16.to_le_bytes(), 10_000_i16.to_le_bytes() ].concat(),
                expected_overflow_bytes: [i16::MIN.to_le_bytes(), i16::MAX.to_le_bytes(), i16::MAX.to_le_bytes()].concat(),
                expected_bytes_length: 6,
            },
            AmplificationTest {
                pcm_format: PcmFormat::PcmFormatS32Le,
                input_bytes: [ (-10_000_i32).to_le_bytes(), 10_000_i32.to_le_bytes(), 20_000_i32.to_le_bytes() ].concat(),
                expected_halfed_bytes: [ (-5_000_i32).to_le_bytes(), 5_000_i32.to_le_bytes(), 10_000_i32.to_le_bytes() ].concat(),
                expected_overflow_bytes: [i32::MIN.to_le_bytes(), i32::MAX.to_le_bytes(), i32::MAX.to_le_bytes()].concat(),
                expected_bytes_length: 12,
            },
            AmplificationTest {
                pcm_format: PcmFormat::PcmFormatS16Be,
                input_bytes: [ (-10_000_i16).to_be_bytes(), 10_000_i16.to_be_bytes(), 20_000_i16.to_be_bytes() ].concat(),
                expected_halfed_bytes: [ (-5_000_i16).to_be_bytes(), 5_000_i16.to_be_bytes(), 10_000_i16.to_be_bytes() ].concat(),
                expected_overflow_bytes: [i16::MIN.to_be_bytes(), i16::MAX.to_be_bytes(), i16::MAX.to_be_bytes()].concat(),
                expected_bytes_length: 6,
            },
            AmplificationTest {
                pcm_format: PcmFormat::PcmFormatS32Be,
                input_bytes: [ (-10_000_i32).to_be_bytes(), 10_000_i32.to_be_bytes(), 20_000_i32.to_be_bytes() ].concat(),
                expected_halfed_bytes: [ (-5_000_i32).to_be_bytes(), 5_000_i32.to_be_bytes(), 10_000_i32.to_be_bytes() ].concat(),
                expected_overflow_bytes: [i32::MIN.to_be_bytes(), i32::MAX.to_be_bytes(), i32::MAX.to_be_bytes()].concat(),
                expected_bytes_length: 12,
            },
            AmplificationTest {
                pcm_format: PcmFormat::PcmFormatFloatLe,
                input_bytes: [ (-10_000.2_f32).to_le_bytes(), 10_000.2_f32.to_le_bytes(), 20_000.4_f32.to_le_bytes() ].concat(),
                expected_halfed_bytes: [ (-5_000.1_f32).to_le_bytes(), 5_000.1_f32.to_le_bytes(), 10_000.2_f32.to_le_bytes() ].concat(),
                expected_overflow_bytes: [f32::MIN.to_le_bytes(), f32::MAX.to_le_bytes(), f32::MAX.to_le_bytes()].concat(),
                expected_bytes_length: 12,
            },
            AmplificationTest {
                pcm_format: PcmFormat::PcmFormatFloatBe,
                input_bytes: [ (-10_000.2_f32).to_be_bytes(), 10_000.2_f32.to_be_bytes(), 20_000.4_f32.to_be_bytes() ].concat(),
                expected_halfed_bytes: [ (-5_000.1_f32).to_be_bytes(), 5_000.1_f32.to_be_bytes(), 10_000.2_f32.to_be_bytes() ].concat(),
                expected_overflow_bytes: [f32::MIN.to_be_bytes(), f32::MAX.to_be_bytes(), f32::MAX.to_be_bytes()].concat(),
                expected_bytes_length: 12,
            },
        ]
    }

    #[test]
    fn amplify_with_half_bytes_amplifies_data() {
        for test_case in get_test_cases() {
            let amplified_bytes = test_case
                .pcm_format
                .amplify(&test_case.input_bytes, &HalfAmplificationProvider {})
                .unwrap();

            // Validity check to ensure formats were correct.
            assert_eq!(
                test_case.expected_bytes_length,
                amplified_bytes.len(),
                "Test output did not match expected length"
            );
            assert_eq!(
                test_case.expected_halfed_bytes, amplified_bytes,
                "amplifies values to half for format {:?}",
                test_case.pcm_format
            );
        }
    }

    #[test]
    fn amplify_with_overflow_truncates_bytes() {
        for test_case in get_test_cases() {
            let amplified_bytes = test_case
                .pcm_format
                .amplify(&test_case.input_bytes, &OverflowAmplificationProvider {})
                .unwrap();

            // Validity check to ensure formats were correct.
            assert_eq!(
                test_case.expected_bytes_length,
                amplified_bytes.len(),
                "Test output did not match expected length"
            );
            assert_eq!(
                test_case.expected_overflow_bytes, amplified_bytes,
                "amplifies values to half for format {:?}",
                test_case.pcm_format
            );
        }
    }

    #[test]
    fn amplify_with_invalid_byte_length_returns_error() {
        let formats_and_lengths = [
            (PcmFormat::PcmFormatS16Le, 3),
            (PcmFormat::PcmFormatS32Le, 5),
            (PcmFormat::PcmFormatS16Be, 1),
            (PcmFormat::PcmFormatS32Be, 7),
            (PcmFormat::PcmFormatFloatLe, 6),
            (PcmFormat::PcmFormatFloatBe, 2),
        ];

        for (format, length) in formats_and_lengths.iter() {
            let bytes = vec![0; *length];
            let result = format.amplify(&bytes, &HalfAmplificationProvider {});
            assert!(result.is_err());
        }
    }
}
