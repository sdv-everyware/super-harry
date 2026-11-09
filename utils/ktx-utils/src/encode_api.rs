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
use crate::dfd::*;

// --- Encoding Parameters ---

/// Parameters for encoding a KTX2 file.
#[derive(Debug, Clone)]
pub struct EncodeParams {
    /// The Vulkan format of the pixel data.
    pub vk_format: KtxVulkanFormat,
    /// Width of the base level image.
    pub width: u32,
    /// Height of the base level image.
    pub height: u32,
    /// Depth of the base level image (0 for 2D).
    pub depth: u32,
    /// Number of layers (0 for non-array).
    pub layers: u32,
    /// Number of faces (1 for 2D, 6 for cubemaps).
    pub faces: u32,

    // DFD hints - Used to generate the DFD if dfd_override is None.
    /// The color model of the data.
    pub color_model: ColorModel,
    /// The color primaries of the data.
    pub color_primaries: ColorPrimaries,
    /// The transfer function of the data.
    pub transfer_function: TransferFunction,
    /// Whether the color components are premultiplied by alpha.
    pub premultiplied: bool,

    /// Optional full DFD override. If None, a DFD will be generated based on other params.
    pub dfd_override: Option<DfdInfo>,

    /// Key/Value data to include in the file.
    pub kvd: Vec<(String, Vec<u8>)>,

    /// Supercompression scheme to apply.
    pub supercompression_scheme: u32, // 0 for none
}

impl EncodeParams {
    /// Creates EncodeParams for a standard uncompressed RGBA8 image.
    pub fn new_rgba8(width: u32, height: u32, is_srgb: bool, premultiplied: bool) -> Self {
        let vk_format =
            if is_srgb { KtxVulkanFormat::R8g8b8a8Srgb } else { KtxVulkanFormat::R8g8b8a8Unorm };
        let transfer_function =
            if is_srgb { TransferFunction::Srgb } else { TransferFunction::Linear };
        Self {
            vk_format,
            width,
            height,
            depth: 0,
            layers: 0,
            faces: 1,
            color_model: ColorModel::Rgbsda,
            color_primaries: ColorPrimaries::Bt709, // sRGB primaries
            transfer_function,
            premultiplied,
            dfd_override: None,
            kvd: Vec::new(),
            supercompression_scheme: 0,
        }
    }
}
