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

use crate::ktx2;
use glow::HasContext;
use std::io;

/// Uploads a KTX2 texture from the given reader to the GPU, returning the created OpenGL texture.
///
/// # Safety
///
/// The caller must ensure that the `gl` context is currently active.
pub unsafe fn upload_ktx(
    gl: &glow::Context,
    reader: impl io::Read + io::Seek,
    _is_hdr_asset: bool,
) -> io::Result<glow::Texture> {
    let mut reader = reader;
    // We need the raw bytes to pass to the transcoder
    let mut raw_bytes = Vec::new();
    reader.seek(io::SeekFrom::Start(0))?;
    reader.read_to_end(&mut raw_bytes)?;
    reader.seek(io::SeekFrom::Start(0))?;

    let ktx = ktx2::Ktx2Image::from_reader(&mut reader)?;
    // SAFETY: Caller guarantees valid GL context
    let texture_id = unsafe { gl.create_texture() }.unwrap(); // XXX: unwrap
    let upload_target =
        if ktx.face_count < 6 { glow::TEXTURE_2D } else { glow::TEXTURE_CUBE_MAP_POSITIVE_X };
    let bind_target = if ktx.face_count < 6 { glow::TEXTURE_2D } else { glow::TEXTURE_CUBE_MAP };
    // SAFETY: Caller guarantees valid GL context
    unsafe { gl.bind_texture(bind_target, Some(texture_id)) };

    let max_level = ktx.levels.len() as i32 - 1;
    if max_level >= 0 {
        // SAFETY: Caller guarantees valid GL context
        unsafe { gl.tex_parameter_i32(bind_target, glow::TEXTURE_MAX_LEVEL, max_level) };
    }

    for level in ktx.levels.iter() {
        for (i, face) in level.faces.iter().enumerate() {
            if ktx.is_compressed() {
                // SAFETY: Caller guarantees valid GL context
                unsafe {
                    gl.compressed_tex_image_2d(
                        upload_target + (i as u32),
                        (level.mip_level - 1) as _,
                        ktx.gl_internal_format(),
                        level.width as _,
                        level.height as _,
                        0,
                        face.len() as i32,
                        face,
                    )
                };
            } else {
                // SAFETY: Caller guarantees valid GL context
                unsafe {
                    gl.tex_image_2d(
                        upload_target + (i as u32),
                        (level.mip_level - 1) as _,
                        ktx.gl_internal_format(),
                        level.width as _,
                        level.height as _,
                        0,
                        ktx.gl_format(),
                        ktx.gl_type(),
                        glow::PixelUnpackData::Slice(Some(face)),
                    )
                };
            }
        }
    }

    Ok(texture_id)
}

/// Uploads raw RGB pixel data from a reader to the GPU as a 2D texture.
///
/// # Safety
///
/// The caller must ensure that the `gl` context is currently active.
pub unsafe fn upload_raw_rgb(
    gl: &glow::Context,
    mut reader: impl io::Read,
) -> io::Result<glow::Texture> {
    let mut width_bytes = [0u8; 4];
    reader.read_exact(&mut width_bytes)?;
    let width = u32::from_le_bytes(width_bytes);

    let mut height_bytes = [0u8; 4];
    reader.read_exact(&mut height_bytes)?;
    let height = u32::from_le_bytes(height_bytes);

    let mut rgb_data = Vec::new();
    reader.read_to_end(&mut rgb_data)?;

    // SAFETY: Caller guarantees valid GL context
    let texture_id = unsafe { gl.create_texture() }.map_err(io::Error::other)?;
    // SAFETY: Caller guarantees valid GL context
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture_id));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGB as i32,
            width as i32,
            height as i32,
            0,
            glow::RGB,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&rgb_data)),
        )
    };
    Ok(texture_id)
}
