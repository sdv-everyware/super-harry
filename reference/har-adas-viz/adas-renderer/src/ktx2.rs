// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use byteorder::{self, ByteOrder, LittleEndian};
use std::io::{Error, Read, Seek, SeekFrom};

/// A mipmap level within a KTX2 texture image.
#[derive(Clone, Debug)]
pub struct Ktx2Level {
    /// Standard numbering of mipmap levels, 0 is the base level.
    pub mip_level: u32,
    /// Width of the image at this mip level.
    pub width: u32,
    /// Height of the image at this mip level.
    pub height: u32,
    /// The faces of the image at this mip level (e.g. 6 faces for a cubemap).
    pub faces: Vec<Vec<u8>>,
}

/// A parsed representation of a KTX2 image file.
#[derive(Clone, Debug)]
pub struct Ktx2Image {
    /// The standard Vulkan format of the image layout.
    pub vk_format: u32,
    /// Width of the base level image.
    pub width: u32,
    /// Height of the base level image.
    pub height: u32,
    /// Number of image layers (array length).
    pub layer_count: u32,
    /// Number of faces (e.g. 6 for cubemaps, else 1).
    pub face_count: u32,
    /// Overall number of mipmap levels.
    pub level_count: u32,
    /// Supercompression technique used, such as BasisLZ.
    pub supercompression_scheme: u32,
    /// All of the mipmap levels present in this image.
    pub levels: Vec<Ktx2Level>,
}
const VK_FORMAT_R16G16B16A16_SFLOAT: u32 = 97;
const VK_FORMAT_R32G32B32A32_SFLOAT: u32 = 109;
const VK_FORMAT_BC3_UNORM_BLOCK: u32 = 137;
const VK_FORMAT_BC7_UNORM_BLOCK: u32 = 145;
const VK_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK: u32 = 153;
const VK_FORMAT_ASTC_4X4_UNORM_BLOCK: u32 = 157;

const GL_RGBA16F: i32 = 34842;
const GL_RGBA: u32 = 6408;
const GL_HALF_FLOAT: u32 = 5131;
const GL_FLOAT: u32 = 5126;

const GL_COMPRESSED_RGBA_ASTC_4X4_KHR: u32 = 0x93B0;
const GL_COMPRESSED_RGBA_BPTC_UNORM: u32 = 0x8E8C;
const GL_COMPRESSED_RGBA8_ETC2_EAC: u32 = 0x9278;
const GL_COMPRESSED_RGBA_S3TC_DXT5_EXT: u32 = 0x83F3;

struct LevelRecord {
    byte_offset: u64,
    byte_length: u64,
    _uncompressed_byte_length: u64,
}

impl Ktx2Image {
    /// Decodes a KTX2 image from an I/O stream with seeking capabilities.
    pub fn from_reader(r: impl Read + Seek) -> std::io::Result<Ktx2Image> {
        let mut reader = r;
        let expected_version: [u8; 12] =
            [0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];
        let mut version: [u8; 12] = [0; 12];

        // First check the version
        reader.read_exact(&mut version)?;
        if version != expected_version {
            return Err(Error::other("not a KTX2 file"));
        }
        // Now read the header
        let next_u32 = |reader: &mut dyn std::io::Read| -> std::io::Result<u32> {
            let mut buf: [u8; 4] = [0; 4];
            reader.read_exact(&mut buf)?;
            Ok(LittleEndian::read_u32(&buf))
        };
        let next_u64 = |reader: &mut dyn std::io::Read| -> std::io::Result<u64> {
            let mut buf: [u8; 8] = [0; 8];
            reader.read_exact(&mut buf)?;
            Ok(LittleEndian::read_u64(&buf))
        };
        let vk_format = next_u32(&mut reader)?;
        let _type_size = next_u32(&mut reader)?;
        let width = next_u32(&mut reader)?;
        let height = next_u32(&mut reader)?;
        let _pixel_depth = next_u32(&mut reader)?;
        let layer_count = next_u32(&mut reader)?;
        let face_count = next_u32(&mut reader)?;
        let level_count = next_u32(&mut reader)?;
        let supercompression_scheme = next_u32(&mut reader)?;

        let mut image = Ktx2Image {
            vk_format,
            width,
            height,
            layer_count,
            face_count,
            level_count,
            supercompression_scheme,
            levels: Vec::new(),
        };
        if image.supercompression_scheme != 0 {
            return Err(Error::other(
                "supercompression_scheme != 0 (e.g. basislz) is not supported. \
                 Use pre-compressed or uncompressed ktx2 files only.",
            ));
        }

        if image.vk_format != VK_FORMAT_R16G16B16A16_SFLOAT
            && image.vk_format != VK_FORMAT_R32G32B32A32_SFLOAT
            && image.vk_format != 1000066000
            && image.vk_format != 122
            && image.vk_format != VK_FORMAT_ASTC_4X4_UNORM_BLOCK
            && image.vk_format != VK_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK
            && image.vk_format != VK_FORMAT_BC7_UNORM_BLOCK
            && image.vk_format != VK_FORMAT_BC3_UNORM_BLOCK
        {
            return Err(Error::other(format!(
                "unsupported KTX2 image format: {}. Only 16/32 bit RGBA SFLOAT, B10G11R11, and \
                standard block compressed formats (ASTC 4x4, ETC2, BC7, BC3) are supported.",
                image.vk_format
            )));
        }
        if image.layer_count > 0 {
            return Err(Error::other("layers are not supported"));
        }

        let _dfd_byte_offset = next_u32(&mut reader)?;
        let _dfd_byte_length = next_u32(&mut reader)?;
        let _kvd_byte_offset = next_u32(&mut reader)?;
        let _kvd_byte_length = next_u32(&mut reader)?;
        let _sgd_byte_offset = next_u64(&mut reader)?;
        let _sgd_byte_length = next_u64(&mut reader)?;

        // Read out the level index.
        let mut level_index = Vec::new();
        for _ in 0..image.level_count {
            level_index.push(LevelRecord {
                byte_offset: next_u64(&mut reader)?,
                byte_length: next_u64(&mut reader)?,
                _uncompressed_byte_length: next_u64(&mut reader)?,
            });
        }

        // Now we can read out the level
        for (mip_index, level) in level_index.into_iter().enumerate() {
            let mip_index = mip_index as u32;
            let divisor = 2_u32.pow(mip_index);
            // Note that the zeroth mip_level is reported as 1.
            let mip_level = mip_index + 1;

            let width = image.width / divisor;
            let height = image.height / divisor;
            let mut faces = Vec::new();

            // In case of a cube map, read out each face.
            for i in 0..image.face_count {
                let face_length = level.byte_length / (image.face_count as u64);
                let face_offset = level.byte_offset + face_length * (i as u64);

                reader.seek(SeekFrom::Start(face_offset))?;
                let mut buf = vec![0; face_length as _];
                reader.read_exact(&mut buf)?;

                faces.push(buf);
            }
            image.levels.push(Ktx2Level { mip_level, width, height, faces });
        }

        Ok(image)
    }
    /// Returns whether the KTX2 image uses a pre-compressed texture format.
    pub fn is_compressed(&self) -> bool {
        matches!(
            self.vk_format,
            VK_FORMAT_ASTC_4X4_UNORM_BLOCK
                | VK_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK
                | VK_FORMAT_BC7_UNORM_BLOCK
                | VK_FORMAT_BC3_UNORM_BLOCK
        )
    }
    /// Retrieves the OpenGL internal format mapping for the image.
    pub fn gl_internal_format(&self) -> i32 {
        match self.vk_format {
            VK_FORMAT_R16G16B16A16_SFLOAT => GL_RGBA16F,
            122 => glow::R11F_G11F_B10F as i32,
            VK_FORMAT_ASTC_4X4_UNORM_BLOCK => GL_COMPRESSED_RGBA_ASTC_4X4_KHR as i32,
            VK_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK => GL_COMPRESSED_RGBA8_ETC2_EAC as i32,
            VK_FORMAT_BC7_UNORM_BLOCK => GL_COMPRESSED_RGBA_BPTC_UNORM as i32,
            VK_FORMAT_BC3_UNORM_BLOCK => GL_COMPRESSED_RGBA_S3TC_DXT5_EXT as i32,
            _ => glow::RGBA8 as i32,
        }
    }
    /// Retrieves the OpenGL sub-format mapping.
    pub fn gl_format(&self) -> u32 {
        match self.vk_format {
            122 => glow::RGB,
            _ => GL_RGBA,
        }
    }
    /// Retrieves the OpenGL pixel data type mapping.
    pub fn gl_type(&self) -> u32 {
        match self.vk_format {
            VK_FORMAT_R16G16B16A16_SFLOAT => GL_HALF_FLOAT,
            122 => glow::UNSIGNED_INT_10F_11F_11F_REV,
            _ => GL_FLOAT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_invalid_ktx2_header() {
        let data = vec![0; 12];
        let mut cursor = Cursor::new(data);
        assert!(Ktx2Image::from_reader(&mut cursor).is_err());
    }

    #[test]
    fn test_unsupported_supercompression_handled() {
        let mut data = vec![
            0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A,
            0x0A, // signature
            97, 0, 0, 0, // vk_format (SFLOAT)
            1, 0, 0, 0, // type_size
            4, 0, 0, 0, // width
            4, 0, 0, 0, // height
            0, 0, 0, 0, // pixel_depth
            0, 0, 0, 0, // layer_count
            1, 0, 0, 0, // face_count
            1, 0, 0, 0, // level_count
            1, 0, 0, 0, // supercompression (BasisLZ)
        ];
        data.extend_from_slice(&[0; 80]); // padding for the rest of header

        let mut cursor = Cursor::new(data);
        let result = Ktx2Image::from_reader(&mut cursor);
        match result {
            Err(e) => assert!(e.to_string().contains("supercompression_scheme != 0")),
            Ok(_) => panic!("should fail with supercompression error"),
        }
    }
}
