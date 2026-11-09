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

/// Algorithm that performs a direct pixel-by-pixel comparison with a reference image.
pub struct StaticPixelCheck {
    artifact_pixels: Vec<u8>,
    tt_width: usize,
    tt_height: usize,
}

impl StaticPixelCheck {
    /// Creates a new StaticPixelCheck instance.
    pub fn new(artifact_pixels: Vec<u8>, tt_width: usize, tt_height: usize) -> Self {
        Self { artifact_pixels, tt_width, tt_height }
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
                    if artifact_pixel[0] != screen_pixel[0]
                        || artifact_pixel[1] != screen_pixel[1]
                        || artifact_pixel[2] != screen_pixel[2]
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
