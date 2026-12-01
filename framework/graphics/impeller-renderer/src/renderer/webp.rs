/*
 * Copyright (C) 2026 The Android Open Source Project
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
use image::{ImageFormat, RgbaImage};

/// Decodes WebP image data into a RgbaImage using the pure-Rust image crate.
pub fn decode(buffer: &[u8]) -> Result<RgbaImage, Error> {
    let img = image::load_from_memory_with_format(buffer, ImageFormat::WebP)
        .map_err(|e| Error::Msg(format!("Failed to decode WebP image: {}", e)))?;
    Ok(img.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_webp() {
        let webp_bytes = include_bytes!("../../tests/resources/webp_test.webp");
        let img = decode(webp_bytes).expect("Failed to decode WebP image");
        assert_eq!(img.width(), 640);
        assert_eq!(img.height(), 480);
    }

    #[test]
    fn test_decode_transparent_webp() {
        let webp_bytes = include_bytes!("../../tests/resources/transparent.webp");
        let img = decode(webp_bytes).expect("Failed to decode transparent WebP image");
        assert_eq!(img.width(), 10);
        assert_eq!(img.height(), 10);

        let pixel = img.get_pixel(5, 5);
        // ImageMagick generated rgba(255, 0, 0, 0.5) which corresponds to ~128 alpha.
        assert!(pixel[3] > 0 && pixel[3] < 255, "Alpha channel should be translucent");
    }

    #[test]
    fn test_decode_invalid_bytes() {
        let invalid_bytes = b"NOT_A_WEBP_IMAGE_DATA_HEADER";
        let result = decode(invalid_bytes);
        assert!(result.is_err(), "Should return error for invalid image data");
    }
}
