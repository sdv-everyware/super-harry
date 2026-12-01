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

use crate::{gl_shadow::GlShadow, model};
use glow::HasContext;
use std::collections::HashMap;

/// Loads a list of textures into the given OpenGL context.
///
/// This function allocates standard OpenGL textures for uncompressed pixel data
/// and uploads KTX2 textures using appropriate compressed formats or fallback unpacking.
///
/// # Safety
///
/// The provided `gl` context must be valid and the calling thread must have an
/// active, bound OpenGL context that matches `gl`.
pub unsafe fn load_textures(
    textures: &[model::Texture],
    gl: &GlShadow,
) -> HashMap<usize, glow::Texture> {
    let mut loaded_textures: HashMap<usize, glow::Texture> = HashMap::new();

    for tex in textures {
        // SAFETY: Caller guarantees valid GL context
        let texture_id = unsafe { gl.create_texture() }.unwrap();
        // SAFETY: Caller guarantees valid GL context
        unsafe { gl.bind_texture(glow::TEXTURE_2D, Some(texture_id)) };

        if tex.format == model::TextureFormat::Ktx2 {
            let mut cursor = std::io::Cursor::new(&tex.data);
            if let Ok(ktx) = crate::ktx2::Ktx2Image::from_reader(&mut cursor) {
                for (level_idx, level) in ktx.levels.iter().enumerate() {
                    if !level.faces.is_empty() {
                        let face_data = &level.faces[0];
                        if ktx.is_compressed() {
                            // SAFETY: Caller guarantees valid GL context
                            unsafe {
                                gl.compressed_tex_image_2d(
                                    glow::TEXTURE_2D,
                                    level_idx as i32,
                                    ktx.gl_internal_format(),
                                    level.width as i32,
                                    level.height as i32,
                                    0,
                                    face_data.len() as i32,
                                    face_data,
                                )
                            };
                        } else {
                            // SAFETY: Caller guarantees valid GL context
                            unsafe {
                                gl.tex_image_2d(
                                    glow::TEXTURE_2D,
                                    level_idx as i32,
                                    ktx.gl_internal_format(),
                                    level.width as i32,
                                    level.height as i32,
                                    0,
                                    ktx.gl_format(),
                                    ktx.gl_type(),
                                    glow::PixelUnpackData::Slice(Some(face_data)),
                                )
                            };
                        }
                    }
                }
            } else {
                continue;
            }
        } else {
            let (internal_format, format) = match tex.format {
                model::TextureFormat::R => (glow::R8, glow::RED),
                model::TextureFormat::Rg => (glow::RG8, glow::RG),
                model::TextureFormat::Rgb => (glow::RGB8, glow::RGB),
                model::TextureFormat::Rgba => (glow::RGBA8, glow::RGBA),
                model::TextureFormat::Ktx2 => unreachable!(),
            };

            // SAFETY: Caller guarantees valid GL context
            unsafe {
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    internal_format as i32,
                    tex.width as i32,
                    tex.height as i32,
                    0,
                    format,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&tex.data)),
                )
            };

            if tex.gen_mipmaps {
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.generate_mipmap(glow::TEXTURE_2D) };
            }
        }

        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                tex.sampler.min_filter as _,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                tex.sampler.mag_filter as _,
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, tex.sampler.wrap_s as _);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, tex.sampler.wrap_t as _)
        };

        loaded_textures.insert(tex.id, texture_id);
    }
    loaded_textures
}
