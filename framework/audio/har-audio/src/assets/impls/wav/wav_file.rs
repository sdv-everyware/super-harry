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

use log::warn;

use har_platform_api::error::Error;

#[cfg(not(test))]
use crate::assets::impls::wav::file_operations::FileOperations;

#[cfg(test)]
use crate::assets::impls::wav::file_operations::MockFileOperations as FileOperations;

/// Representation of the header of a wav file.
#[derive(Debug, Eq, PartialEq)]
pub struct WavHeader {
    pub file_size: i32,
    pub format: i16,
    pub channels: i16,
    pub sample_rate: i32,
    pub byte_rate: i32,
    pub block_align: i16,
    pub bits_per_sample: i16,
    pub data_size: usize,
}

impl WavHeader {
    /// Parses a wav header. For details on format, see http://soundfile.sapp.org/doc/WaveFormat/
    fn parse_bytes(bytes: Vec<u8>) -> Result<Self, Error> {
        if bytes.len() != 44 {
            return Err(Error::from(format!(
                "Failed to parse wav header, expected 44 bytes, got {}",
                bytes.len()
            )));
        }
        let riff_header = String::from_utf8(bytes[0..4].to_vec())?;
        if riff_header.as_str() != "RIFF" {
            warn!("WAV file header was missing RIFF header. Expected \"RIFF\" on bits 0-3");
        }

        let file_size = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);

        let wave_header = String::from_utf8(bytes[8..12].to_vec())?;
        if wave_header.as_str() != "WAVE" {
            warn!("WAV file header was missing WAVE header. Expected \"WAVE\" on bits 8-11");
        }
        let format_header = String::from_utf8(bytes[12..16].to_vec())?;
        if format_header.as_str() != "fmt " {
            warn!("WAV file was missing fmt header. Expected \"fmt \" on bits 12-15");
        }
        let format_length = i32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        if format_length != 16 {
            // The wav file format supports extensions, in which case the format section is 18 bytes
            // and the header overall is structured differently to include the extension data.
            // If this is the case we return errors as wav extensions are not supported.
            return Err(Error::from(format!("WAV header had unexpected size, expected FMT section to be 16 bytes, but was {}\nHarry does not currently support wav extensions.", format_length)));
        }

        let format = i16::from_le_bytes([bytes[20], bytes[21]]);
        if format != 1 {
            warn!("WAV header format was not PCM (1), but was {}, asset might be using unsupported compression", format);
        }

        let channels = i16::from_le_bytes([bytes[22], bytes[23]]);
        let sample_rate = i32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        let byte_rate = i32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);
        let block_align = i16::from_le_bytes([bytes[32], bytes[33]]);
        let bits_per_sample = i16::from_le_bytes([bytes[34], bytes[35]]);

        let data_header = String::from_utf8(bytes[36..40].to_vec())?;
        if data_header.as_str() != "data" {
            warn!("WAV file was missing data header. Expected \"data\" on bits 36-39");
        }
        let data_size = i32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
        Ok(WavHeader {
            file_size,
            format,
            channels,
            sample_rate,
            byte_rate,
            block_align,
            bits_per_sample,
            data_size: data_size as usize,
        })
    }
}

/// Representation of a wav file.
#[derive(Debug)]
pub struct WavFile {
    pub header: WavHeader,
    pub data: Vec<u8>,
}

impl WavFile {
    pub fn load_from_path(file_operations: &FileOperations, path: &String) -> Result<Self, Error> {
        let file_bytes = file_operations.read_as_bytes(path)?;
        let header = WavHeader::parse_bytes(file_bytes[0..44].to_vec())?;
        Ok(WavFile { header, data: file_bytes[44..].to_vec() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_header() {
        let mut mock_file_operations = FileOperations::new();
        mock_file_operations
            .expect_read_as_bytes()
            .returning(|path| Ok(std::fs::read(path).unwrap())); // Mock actually reads file

        let file = WavFile::load_from_path(
            &mock_file_operations,
            &"examples/assets/engine_start_up.wav".to_string(),
        )
        .expect("Failed to load file");

        assert_eq!(
            file.header,
            WavHeader {
                file_size: 1039746,
                format: 1,
                channels: 1,
                sample_rate: 48000,
                byte_rate: 96000,
                block_align: 2,
                bits_per_sample: 16,
                data_size: 1039710,
            }
        );
    }

    #[test]
    fn loads_data() {
        let mut mock_file_operations = FileOperations::new();
        mock_file_operations
            .expect_read_as_bytes()
            .returning(|path| Ok(std::fs::read(path).unwrap())); // Mock actually reads file

        let file = WavFile::load_from_path(
            &mock_file_operations,
            &"examples/assets/engine_start_up.wav".to_string(),
        )
        .expect("Failed to load file");

        assert_eq!(file.data.len(), 1039710);
    }
}
