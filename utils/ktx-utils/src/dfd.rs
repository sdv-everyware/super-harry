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
use bitflags::bitflags;

// -- Enums for DFD --

/// Specifies the color model used in the image data.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorModel {
    /// The color model is not specified.
    #[default]
    Unspecified = 0,
    /// Red, Green, Blue, Stencil, Depth, Alpha.
    Rgbsda = 1,
}

/// Specifies the color primaries and white point used for the color channels.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorPrimaries {
    /// The color primaries are not specified.
    #[default]
    Unspecified = 0,
    /// ITU-R BT.709, sRGB.
    Bt709 = 1, // SRGB
    /// ITU-R BT.601 EBU.
    Bt601Ebu = 2,
    /// ITU-R BT.601 SMPTE.
    Bt601Smpte = 3,
    /// ITU-R BT.2020.
    Bt2020 = 4,
    /// CIE XYZ.
    CieXyz = 5,
    /// ACES.
    Aces = 6,
    /// ACEScc.
    AcesCc = 7,
    /// NTSC 1953.
    Ntsc1953 = 8,
    /// PAL 525.
    Pal525 = 9,
    /// Display P3.
    DisplayP3 = 10,
    /// Adobe RGB (1998).
    AdobeRgb = 11,
}

/// Specifies the transfer function used to encode the color channels.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransferFunction {
    /// The transfer function is not specified.
    #[default]
    Unspecified = 0,
    /// Linear transfer function.
    Linear = 1,
    /// sRGB transfer function.
    Srgb = 2,
    /// ITU-R BT.601, BT.709, BT.2020 OETF.
    Itu = 3,
    /// NTSC transfer function.
    Ntsc = 4,
    /// Sony S-Log.
    Slog = 5,
    /// Sony S-Log2.
    Slog2 = 6,
    /// ITU-R BT.1886 EOTF.
    Bt1886 = 7,
    /// Hybrid Log Gamma OETF.
    HlgOetf = 8,
    /// Hybrid Log Gamma EOTF.
    HlgEotf = 9,
    /// Perceptual Quantizer EOTF.
    PqEotf = 10,
    /// Perceptual Quantizer OETF.
    PqOetf = 11,
    /// DCI-P3 transfer function.
    Dcip3 = 12,
    /// PAL OETF.
    PalOetf = 13,
    /// PAL 625 EOTF.
    Pal625Eotf = 14,
    /// SMPTE ST 240M.
    St240 = 15,
    /// ACEScc.
    AcesCc = 16,
    /// ACEScct.
    AcesCct = 17,
    /// Adobe RGB (1998).
    AdobeRgb = 18,
    /// Hybrid Log Gamma Unnormalized OETF.
    HlgUnnormalizedOetf = 19,
}

/// Channel IDs for the RGBSDA color model.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RgbsdaChannelId {
    /// Red channel.
    Red = 0,
    /// Green channel.
    Green = 1,
    /// Blue channel.
    Blue = 2,
    /// Stencil channel.
    Stencil = 13,
    /// Depth channel.
    Depth = 14,
    /// Alpha channel.
    Alpha = 15,
}

bitflags! {
    /// Flags for the Data Format Descriptor.
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct DfdFlags: u8 {
        /// Alpha is straight (not premultiplied).
        const ALPHA_STRAIGHT = 0;
        /// Color components are premultiplied by alpha.
        const ALPHA_PREMULTIPLIED = 1;
    }
}

bitflags! {
    /// Qualifier flags for a DFD sample.
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct SampleQualifiers: u8 {
        /// Sample contains linearly encoded values.
        const LINEAR = 0b00010000;
        /// Sample contains an exponent.
        const EXPONENT = 0b00100000;
        /// Sample contains signed values.
        const SIGNED = 0b01000000;
        /// Sample contains floating-point values.
        const FLOAT = 0b10000000;
    }
}

// -- Structs for DFD --

/// Header for a Data Format Descriptor block.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DfdBlockHeader {
    /// Combined Vendor ID and Descriptor Type.
    pub vendor_id_descriptor_type: u32,
    /// Combined Version Number and Descriptor Block Size.
    pub version_number_descriptor_block_size: u32,
}

impl DfdBlockHeader {
    pub(crate) fn from_bytes(data: &[u8]) -> Self {
        Self {
            vendor_id_descriptor_type: read_u32_le(&data[0..4]),
            version_number_descriptor_block_size: read_u32_le(&data[4..8]),
        }
    }
    /// Khronos vendor ID (or other).
    pub fn vendor_id(&self) -> u32 {
        self.vendor_id_descriptor_type & 0x1FFFF
    }
    /// Type of this DFD block.
    pub fn descriptor_type(&self) -> u32 {
        self.vendor_id_descriptor_type >> 17
    }
    /// Version number of this DFD block type.
    pub fn version_number(&self) -> u16 {
        (self.version_number_descriptor_block_size & 0xFFFF) as u16
    }
    /// Total size of this DFD block in bytes, including this header.
    pub fn descriptor_block_size(&self) -> u16 {
        (self.version_number_descriptor_block_size >> 16) as u16
    }
}

/// The Khronos Basic Data Format Descriptor block.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DfdBasicBlock {
    /// The color model used.
    pub color_model: u8,
    /// The color primaries used.
    pub color_primaries: u8,
    /// The transfer function used.
    pub transfer_function: u8,
    /// Flags for the DFD.
    pub flags: DfdFlags,
    /// Texel block dimension - 1 for dimension 0.
    pub texel_block_dimension0: u8,
    /// Texel block dimension - 1 for dimension 1.
    pub texel_block_dimension1: u8,
    /// Texel block dimension - 1 for dimension 2.
    pub texel_block_dimension2: u8,
    /// Texel block dimension - 1 for dimension 3.
    pub texel_block_dimension3: u8,
    /// Bytes in plane 0.
    pub bytes_plane0: u8,
    /// Bytes in plane 1.
    pub bytes_plane1: u8,
    /// Bytes in plane 2.
    pub bytes_plane2: u8,
    /// Bytes in plane 3.
    pub bytes_plane3: u8,
    /// Bytes in plane 4.
    pub bytes_plane4: u8,
    /// Bytes in plane 5.
    pub bytes_plane5: u8,
    /// Bytes in plane 6.
    pub bytes_plane6: u8,
    /// Bytes in plane 7.
    pub bytes_plane7: u8,
}

impl DfdBasicBlock {
    pub(crate) fn from_bytes(data: &[u8]) -> Self {
        Self {
            color_model: data[0],
            color_primaries: data[1],
            transfer_function: data[2],
            flags: DfdFlags::from_bits_truncate(data[3]),
            texel_block_dimension0: data[4],
            texel_block_dimension1: data[5],
            texel_block_dimension2: data[6],
            texel_block_dimension3: data[7],
            bytes_plane0: data[8],
            bytes_plane1: data[9],
            bytes_plane2: data[10],
            bytes_plane3: data[11],
            bytes_plane4: data[12],
            bytes_plane5: data[13],
            bytes_plane6: data[14],
            bytes_plane7: data[15],
        }
    }
}

/// Information about a single sample within the DFD.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DfdSampleInfo {
    /// Lower 16 bits of the bit offset of the sample.
    pub bit_offset_low: u16,
    /// Number of bits in the sample - 1.
    pub bit_length_minus_1: u8,
    /// Channel ID (lower 4 bits) and qualifiers (upper 4 bits).
    pub channel_id_qualifiers: u8,
    /// Sample position within the texel block (dimension 0).
    pub sample_position0: u8,
    /// Sample position within the texel block (dimension 1).
    pub sample_position1: u8,
    /// Sample position within the texel block (dimension 2).
    pub sample_position2: u8,
    /// Sample position within the texel block (dimension 3).
    pub sample_position3: u8,
    /// Minimum possible value of the sample.
    pub sample_lower: u32,
    /// Maximum possible value of the sample.
    pub sample_upper: u32,
}

impl DfdSampleInfo {
    pub(crate) fn from_bytes(data: &[u8]) -> Self {
        Self {
            bit_offset_low: read_u16_le(&data[0..2]),
            bit_length_minus_1: data[2],
            channel_id_qualifiers: data[3],
            sample_position0: data[4],
            sample_position1: data[5],
            sample_position2: data[6],
            sample_position3: data[7],
            sample_lower: read_u32_le(&data[8..12]),
            sample_upper: read_u32_le(&data[12..16]),
        }
    }
    /// Extracts the channel ID from the sample info.
    pub fn channel_id(&self) -> u8 {
        self.channel_id_qualifiers & 0x0F
    }
    /// Extracts the qualifiers from the sample info.
    pub fn qualifiers(&self) -> SampleQualifiers {
        SampleQualifiers::from_bits_truncate(self.channel_id_qualifiers & 0xF0)
    }
    /// Returns the number of bits in the sample.
    pub fn bit_length(&self) -> u16 {
        self.bit_length_minus_1 as u16 + 1
    }
}

/// Container for the parsed DFD information.
#[derive(Debug, Clone, Default)]
pub struct DfdInfo {
    /// The Basic Data Format Descriptor block, if present.
    pub basic_block: Option<DfdBasicBlock>,
    /// List of samples described in the DFD.
    pub samples: Vec<DfdSampleInfo>,
}

impl DfdInfo {
    /// Checks if the alpha channel is premultiplied into the color channels.
    pub fn is_premultiplied(&self) -> bool {
        self.basic_block.map(|b| b.flags.contains(DfdFlags::ALPHA_PREMULTIPLIED)).unwrap_or(false)
    }

    /// Gets the transfer function from the basic DFD block.
    pub fn transfer_function(&self) -> Option<TransferFunction> {
        self.basic_block.map(|b| match b.transfer_function {
            1 => TransferFunction::Linear,
            2 => TransferFunction::Srgb,
            // ... Add other mappings as needed
            _ => TransferFunction::Unspecified,
        })
    }

    /// Gets the color model from the basic DFD block.
    pub fn color_model(&self) -> Option<ColorModel> {
        self.basic_block.map(|b| match b.color_model {
            1 => ColorModel::Rgbsda,
            _ => ColorModel::Unspecified,
        })
    }
}
