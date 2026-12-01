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

//! Static pixel check algorithm for telltale monitoring.

use har_screencap::DisplayBuffer;
use har_telltale_algorithm_interface::TelltaleAlgorithm;

static PIXEL_TOLERANCE: u32 = 20;
static COLOR_TOLERANCE: u8 = 20;

/// Algorithm that performs a direct pixel-by-pixel comparison with a reference image.
pub struct StaticPixelCheck {
    artifact_pixels: Vec<u8>,
    tt_width: usize,
    tt_height: usize,
}

impl StaticPixelCheck {
    /// Creates a new StaticPixelCheck instance.
    pub fn new(artifact_pixels: Vec<u8>, tt_width: usize, tt_height: usize) -> Self {
        let mut modified_pixels = artifact_pixels.clone();
        for y in 0..tt_height {
            for x in 0..tt_width {
                let mut should_erode = false;

                let min_y = y.saturating_sub(1);
                let max_y = std::cmp::min(y + 1, tt_height.saturating_sub(1));
                let min_x = x.saturating_sub(1);
                let max_x = std::cmp::min(x + 1, tt_width.saturating_sub(1));

                for ny in min_y..=max_y {
                    for nx in min_x..=max_x {
                        let n_idx = (ny * tt_width + nx) * 4;
                        if n_idx + 3 < artifact_pixels.len() && artifact_pixels[n_idx + 3] < 255 {
                            should_erode = true;
                            break;
                        }
                    }
                    if should_erode {
                        break;
                    }
                }

                if should_erode {
                    let idx = (y * tt_width + x) * 4;
                    if idx + 3 < modified_pixels.len() {
                        modified_pixels[idx + 3] = 0;
                    }
                }
            }
        }
        Self { artifact_pixels: modified_pixels, tt_width, tt_height }
    }

    fn find_telltale_in_buffer(
        &self,
        screenshot_data: &[u8],
        screenshot_width: usize,
        screenshot_height: usize,
    ) -> bool {
        if self.tt_width > screenshot_width || self.tt_height > screenshot_height {
            return false;
        }

        let max_dy = screenshot_height.saturating_sub(self.tt_height);
        let max_dx = screenshot_width.saturating_sub(self.tt_width);

        // Sliding window search
        for dy in 0..=max_dy {
            for dx in 0..=max_dx {
                if self.check_telltale_at(screenshot_data, screenshot_width, dx, dy) {
                    return true;
                }
            }
        }
        false
    }

    fn check_telltale_at(
        &self,
        screenshot_data: &[u8],
        screenshot_width: usize,
        start_x: usize,
        start_y: usize,
    ) -> bool {
        let mut mismatched_pixels = 0;
        let mut on_screen_pixels = 0;
        let bytes_per_pixel = 4;
        let screenshot_stride = screenshot_width * bytes_per_pixel;

        for y in 0..self.tt_height {
            let screen_row_start = (start_y + y) * screenshot_stride + start_x * bytes_per_pixel;
            let artifact_row_start = y * self.tt_width * bytes_per_pixel;

            let screen_row = &screenshot_data
                [screen_row_start..screen_row_start + self.tt_width * bytes_per_pixel];
            let artifact_row = &self.artifact_pixels
                [artifact_row_start..artifact_row_start + self.tt_width * bytes_per_pixel];

            for (artifact_pixel, screen_pixel) in artifact_row.chunks(4).zip(screen_row.chunks(4)) {
                // Only check fully opaque pixels in the artifact
                if artifact_pixel[3] == 255 {
                    on_screen_pixels += 1;
                    let diff_r = (artifact_pixel[0] as i16 - screen_pixel[0] as i16).abs();
                    let diff_g = (artifact_pixel[1] as i16 - screen_pixel[1] as i16).abs();
                    let diff_b = (artifact_pixel[2] as i16 - screen_pixel[2] as i16).abs();
                    if diff_r > COLOR_TOLERANCE as i16
                        || diff_g > COLOR_TOLERANCE as i16
                        || diff_b > COLOR_TOLERANCE as i16
                    {
                        mismatched_pixels += 1;
                    }
                }

                if mismatched_pixels > PIXEL_TOLERANCE {
                    return false;
                }
            }
        }
        on_screen_pixels > 0 && mismatched_pixels <= PIXEL_TOLERANCE
    }
}

impl TelltaleAlgorithm for StaticPixelCheck {
    fn check(&mut self, buffer: &DisplayBuffer) -> bool {
        self.find_telltale_in_buffer(buffer.data(), buffer.width(), buffer.height())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_erosion_no_alpha_less_than_255() {
        let pixels = vec![255; 3 * 3 * 4];
        let checker = StaticPixelCheck::new(pixels.clone(), 3, 3);
        assert_eq!(checker.artifact_pixels, pixels);
    }

    #[test]
    fn test_erosion_one_pixel_with_alpha_less_than_255_in_3x3() {
        let mut pixels = vec![255; 3 * 3 * 4];
        // Set alpha of pixel at (1, 1) to 200
        pixels[19] = 200;

        let checker = StaticPixelCheck::new(pixels, 3, 3);
        for y in 0..3 {
            for x in 0..3 {
                let idx = (y * 3 + x) * 4;
                assert_eq!(checker.artifact_pixels[idx + 3], 0);
            }
        }
    }

    #[test]
    fn test_erosion_one_pixel_with_alpha_less_than_255_in_5x5() {
        let mut pixels = vec![255; 5 * 5 * 4];
        pixels[(2 * 5 + 2) * 4 + 3] = 200;

        let checker = StaticPixelCheck::new(pixels, 5, 5);
        for y in 0..5 {
            for x in 0..5 {
                let idx = (y * 5 + x) * 4;
                let is_neighbor = (y as i32 - 2).abs() <= 1 && (x as i32 - 2).abs() <= 1;
                if is_neighbor {
                    assert_eq!(
                        checker.artifact_pixels[idx + 3],
                        0,
                        "Pixel at ({}, {}) should be eroded",
                        x,
                        y
                    );
                } else {
                    assert_eq!(
                        checker.artifact_pixels[idx + 3],
                        255,
                        "Pixel at ({}, {}) should not be eroded",
                        x,
                        y
                    );
                }
            }
        }
    }
}
