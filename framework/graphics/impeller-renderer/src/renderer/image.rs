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

use std::ffi::c_void;

use gl::types::GLint;
use image::RgbaImage;
use impeller::DisplayListBuilder;
use impeller::ImpellerColor;
use impeller::ImpellerISize;
use impeller::ImpellerMapping;
use impeller::ImpellerPixelFormat;
use impeller::ImpellerRect;
use impeller::ImpellerTextureDescriptor;
use impeller::ImpellerTextureSampling;
use impeller::Paint;
use ktx_utils::{self, KtxVulkanFormat};

use crate::error::Error;
use crate::renderer::resources::Image;

use crate::renderer::webp;

/// Applies a runtime conversion to premultiplied alpha, since Impeller *only* supports images
/// with premultiplied alpha.
///
/// This is a fairly expensive operation and should be done offline ahead of time whenever
/// possible.
fn premultiply_alpha(image_rgba8: &mut RgbaImage) {
    for pixel in image_rgba8.pixels_mut() {
        let alpha = pixel.0[3] as f32 / 255.0;
        pixel.0[0] = (pixel.0[0] as f32 * alpha) as u8;
        pixel.0[1] = (pixel.0[1] as f32 * alpha) as u8;
        pixel.0[2] = (pixel.0[2] as f32 * alpha) as u8;
    }
}

/// Loads an image from the provided ByteBuf and prepares it for drawing.
pub fn load_image(buffer: &[u8]) -> Result<RgbaImage, Error> {
    if matches!(image::guess_format(buffer), Ok(image::ImageFormat::WebP)) {
        if !display_safety_flags::webp_sideload_enabled() {
            return Err(Error::Msg("WebP image sideloading is disabled.".to_string()));
        }
        let mut image_rgba8 = webp::decode(buffer)?;
        premultiply_alpha(&mut image_rgba8);
        return Ok(image_rgba8);
    }
    let img = image::load_from_memory(buffer).map_err(|err| {
        Error::Msg(format!("Failed to load image from serialized figma doc. {:?}", err))
    })?;
    let mut image_rgba8 = img.into_rgba8();
    premultiply_alpha(&mut image_rgba8);

    Ok(image_rgba8)
}

/// Converts an image format from the Vulkan formats defined in the ktx-utils crate to
/// an Impeller image format.
///
/// Both the Unorm and Srgb versions of the format are assumed to be using the sRGB
/// color space.
fn vk_format_to_impeller_format(vk_format: KtxVulkanFormat) -> Option<ImpellerPixelFormat> {
    match vk_format {
        KtxVulkanFormat::R8g8b8a8Unorm => Some(ImpellerPixelFormat::kImpellerPixelFormatRGBA8888),
        KtxVulkanFormat::R8g8b8a8Srgb => Some(ImpellerPixelFormat::kImpellerPixelFormatRGBA8888),
        _ => None,
    }
}

/// Creates an Impeller texture from a KTX2 image.
///
/// In the fast path, the image data is passed to Impeller with no copying or processing,
/// (though Impeller will likely make its own copy). However, if the image is not already
/// in premultiplied alpha format, this will incur a copy and premultiplication pass on
/// the CPU, which is slow.
pub fn create_texture_from_ktx(
    context: &impeller::Context,
    bytes: &[u8],
) -> Option<(impeller::Texture, u32, u32)> {
    match ktx_utils::decode(bytes) {
        Ok(decoded) => {
            // We currently only support RGBA8 format, so bail if it's not that.
            if vk_format_to_impeller_format(decoded.header.vk_format).is_none() {
                log::error!("Unsupported KTX2 Vulkan format: {:?}", decoded.header.vk_format);
                return None;
            }

            let width = decoded.header.pixel_width;
            let height = decoded.header.pixel_height;

            // Only using the base MIP level, even if multiple MIP levels are provided.
            let mut image_data = match decoded.get_image_data(0, bytes) {
                Some(data) => data,
                None => {
                    log::error!("Failed to get image data from KTX2 level 0");
                    return None;
                }
            };

            // Premultiply the alpha into the color channels, if not already done.
            let mut rgba_image;
            if !decoded.is_premultiplied() {
                rgba_image = RgbaImage::from_raw(width, height, Vec::from(image_data)).unwrap();
                premultiply_alpha(&mut rgba_image);
                image_data = rgba_image.as_raw() as &[u8];
            }

            create_texture(context, width, height, image_data).map(|tex| (tex, width, height))
        }
        Err(e) => {
            log::error!("Failed to decode KTX2 data: {:?}", e);
            None
        }
    }
}

/// Creates an Impeller texture from raw image data.
pub fn create_texture(
    context: &impeller::Context,
    width: u32,
    height: u32,
    bytes: &[u8],
) -> Option<impeller::Texture> {
    log::debug!("create_texture: width={}, height={}, bytes_len={}", width, height, bytes.len());

    if width == 0 || height == 0 {
        log::warn!("Cannot create texture with 0 width or height");
        return None;
    }

    // Create the texture descriptor, indicating the size and format of the texture.
    let texture_desc = ImpellerTextureDescriptor {
        pixel_format: ImpellerPixelFormat::kImpellerPixelFormatRGBA8888,
        size: ImpellerISize { width: width as i64, height: height as i64 },
        mip_count: 1,
    };

    // Create the texture mapping, containing the texture data and length.
    let buf_size = bytes.len();
    let texture_mapping =
        ImpellerMapping { data: bytes.as_ptr(), length: buf_size as u64, on_release: None };

    // Create the Impeller texture with the description and mapping created above.
    // # Safety: The ImpellerMapping is properly created with valid image data and the
    // correct size. No release callback (or release callback user data) is provided, which
    // is permitted by Impeller.
    unsafe {
        impeller::Texture::create_with_contents(
            context,
            &texture_desc,
            &texture_mapping,
            std::ptr::null_mut(),
        )
    }
}

/// Updates an existing Impeller texture with new image data.
///
/// This function will attempt to update the texture in place if the dimensions match.
/// If the dimensions do not match, an error will be logged, and the texture will not be updated.
///
/// # Safety
///
/// The Renderer's GL context must be current when this function is called.
pub unsafe fn update_texture(image: &mut Image, width: u32, height: u32, bytes: &[u8]) {
    // # Safety: The `gl_handle` is checked for a null value after retrieval.
    let gl_handle = unsafe { image.texture.get_opengl_handle() };
    if gl_handle == 0 {
        log::error!("Failed to update image data, OpenGL handle is missing");
        return;
    }

    if width == image.width && height == image.height {
        // Subload the new pixel data into the existing allocated image
        // array and avoid reallocation of the image data or generation of
        // a new texture object.

        // # Safety:
        // The `bytes` pointer is valid for the duration of this function, and
        // the `gl_handle` is a valid OpenGL texture ID. The dimensions match
        // the existing texture, so no reallocation is needed.
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, gl_handle as u32);
            gl::TexSubImage2D(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                width as GLint,
                height as GLint,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                bytes.as_ptr() as *const c_void,
            );
            gl::BindTexture(gl::TEXTURE_2D, gl::NONE);
        }
    } else {
        log::error!(
            "Not updating image data, the given dimensions ({} x {}) don't match \
            the existing image ({} x {})",
            width,
            height,
            image.width,
            image.height
        );
    }
}

/// Draws the image with the specified properties to the provided canvas.
pub fn draw_image_texture(
    dlb: &mut DisplayListBuilder,
    width: &u32,
    height: &u32,
    bounds: &ImpellerRect,
    fill: &bool,
    opacity: &f32,
    img: &Image,
) {
    // Temporarily, we're using the default style for the preview.
    // TODO(345520171): Implement opacity for images.
    let mut paint = Paint::new();
    let color = ImpellerColor::from_rgba(0.0, 0.0, 0.0, *opacity);
    paint.set_color(&color);
    let dest_rect = if *fill {
        ImpellerRect { x: 0.0, y: 0.0, width: bounds.width, height: bounds.height }
    } else {
        ImpellerRect { x: 0.0, y: 0.0, width: *width as f32, height: *height as f32 }
    };

    let src_rec =
        ImpellerRect { x: 0.0, y: 0.0, width: img.width as f32, height: img.height as f32 };
    dlb.draw_texture_rect(
        &img.texture,
        &src_rec,
        &dest_rect,
        ImpellerTextureSampling::kImpellerTextureSamplingLinear,
        Some(&paint),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn test_premultiply_alpha() {
        let mut image = RgbaImage::new(1, 1);
        image.put_pixel(0, 0, image::Rgba([100, 100, 100, 128]));
        // 128/255 ~= 0.50196
        // 100 * 0.50196 ~= 50
        premultiply_alpha(&mut image);
        let pixel = image.get_pixel(0, 0);
        assert_eq!(pixel[3], 128);
        assert!(pixel[0] >= 49 && pixel[0] <= 51, "Expected ~50, got {}", pixel[0]);
    }

    #[test]
    fn test_vk_format_to_impeller_format_valid() {
        assert!(vk_format_to_impeller_format(KtxVulkanFormat::R8g8b8a8Unorm).is_some());
        assert!(vk_format_to_impeller_format(KtxVulkanFormat::R8g8b8a8Srgb).is_some());
    }

    #[test]
    fn test_vk_format_to_impeller_format_invalid() {
        assert!(vk_format_to_impeller_format(KtxVulkanFormat::Undefined).is_none());
    }

    #[test]
    fn test_load_image_webp() {
        let webp_bytes = include_bytes!("../../tests/resources/webp_test.webp");
        let result = load_image(webp_bytes);
        if display_safety_flags::webp_sideload_enabled() {
            assert!(result.is_ok());
        } else {
            assert!(result.is_err());
            let err = result.unwrap_err();
            assert!(matches!(err, crate::error::Error::Msg(ref msg) if msg.contains("disabled")));
        }
    }
}
