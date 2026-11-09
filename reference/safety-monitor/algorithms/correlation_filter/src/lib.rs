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

//! Correlation Filter algorithm for telltale monitoring.

use har_screencap::{DisplayBuffer, DrmFourcc};
use har_telltale_algorithm_interface::TelltaleAlgorithm;

/// Algorithm that uses Zero-mean Normalized Cross-Correlation (ZNCC) to detect a telltale.
pub struct CorrelationFilterMatch {
    name: String,
    template_pixels: Vec<f32>,
    template_width: usize,
    template_height: usize,
    template_mean: f32,
    template_stddev: f32,
    threshold: f32,
}

impl CorrelationFilterMatch {
    /// Creates a new CorrelationFilterMatch instance.
    pub fn new(
        name: String,
        artifact_pixels: Vec<u8>,
        width: usize,
        height: usize,
        threshold: f32,
    ) -> Self {
        let template_pixels: Vec<f32> = artifact_pixels
            .chunks_exact(4)
            .map(|chunk| {
                // Convert to grayscale: 0.299R + 0.587G + 0.114B
                // Artifact is assumed to be RGBA
                0.299 * chunk[0] as f32 + 0.587 * chunk[1] as f32 + 0.114 * chunk[2] as f32
            })
            .collect();

        let n = template_pixels.len() as f32;
        let sum: f32 = template_pixels.iter().sum();
        let mean = sum / n;

        let sq_sum: f32 = template_pixels.iter().map(|&p| (p - mean).powi(2)).sum();
        let stddev = (sq_sum / n).sqrt();

        Self {
            name,
            template_pixels,
            template_width: width,
            template_height: height,
            template_mean: mean,
            template_stddev: stddev,
            threshold,
        }
    }

    fn to_grayscale(&self, data: &[u8], format: DrmFourcc) -> Vec<f32> {
        data.chunks_exact(4)
            .map(|chunk| {
                let (r, g, b) = match format {
                    DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => {
                        // Hardware observed order (RGBA) despite DRM label
                        (chunk[0] as f32, chunk[1] as f32, chunk[2] as f32)
                    }
                    _ => (chunk[0] as f32, chunk[1] as f32, chunk[2] as f32),
                };
                0.299 * r + 0.587 * g + 0.114 * b
            })
            .collect()
    }

    /// Performs template matching and returns both the match result and the maximum score found.
    pub fn check_with_score(&mut self, buffer: &DisplayBuffer) -> (bool, f32) {
        let data = buffer.data();
        let w = buffer.width();
        let h = buffer.height();

        if w < self.template_width || h < self.template_height {
            return (false, 0.0);
        }

        let search_pixels = self.to_grayscale(data, buffer.pixel_format());

        // Create integral images for sum and sum of squares for O(1) stats
        let mut integral_sum = vec![0.0f32; (w + 1) * (h + 1)];
        let mut integral_sq_sum = vec![0.0f32; (w + 1) * (h + 1)];

        for y in 0..h {
            let mut row_sum = 0.0f32;
            let mut row_sq_sum = 0.0f32;
            let row_offset = y * w;
            let i_row_offset = y * (w + 1);
            let next_i_row_offset = (y + 1) * (w + 1);

            for x in 0..w {
                let val = search_pixels[row_offset + x];
                row_sum += val;
                row_sq_sum += val * val;

                if let Some(idx) = next_i_row_offset.checked_add(x + 1) {
                    integral_sum[idx] = integral_sum[i_row_offset + (x + 1)] + row_sum;
                    integral_sq_sum[idx] = integral_sq_sum[i_row_offset + (x + 1)] + row_sq_sum;
                }
            }
        }

        let n = (self.template_width * self.template_height) as f32;
        let mut max_corr = -1.0f32;

        let dy_range = h - self.template_height;
        let dx_range = w - self.template_width;

        for dy in 0..=dy_range {
            for dx in 0..=dx_range {
                // Get sum and sq_sum from integral images in O(1)
                let x1 = dx;
                let y1 = dy;
                let x2 = dx + self.template_width;
                let y2 = dy + self.template_height;

                let stride = w + 1;
                let sum = integral_sum[y2 * stride + x2]
                    - integral_sum[y1 * stride + x2]
                    - integral_sum[y2 * stride + x1]
                    + integral_sum[y1 * stride + x1];
                let sq_sum = integral_sq_sum[y2 * stride + x2]
                    - integral_sq_sum[y1 * stride + x2]
                    - integral_sq_sum[y2 * stride + x1]
                    + integral_sq_sum[y1 * stride + x1];

                let search_mean = sum / n;
                let search_var = (sq_sum / n) - (search_mean * search_mean);
                let search_stddev = search_var.max(0.0).sqrt();

                if search_stddev > 0.001 && self.template_stddev > 0.001 {
                    let mut sum_product = 0.0f32;
                    for ty in 0..self.template_height {
                        let search_offset = (dy + ty) * w + dx;
                        let template_offset = ty * self.template_width;
                        for tx in 0..self.template_width {
                            let s_val = search_pixels[search_offset + tx];
                            let t_val = self.template_pixels[template_offset + tx];
                            sum_product += s_val * t_val;
                        }
                    }

                    // ZNCC formula using precomputed mean/stddev
                    // numerator = sum((s_i - s_avg) * (t_i - t_avg)) = sum(s_i*t_i) - t_avg*sum(s_i)
                    let numerator = sum_product - self.template_mean * sum;
                    let denominator = n * search_stddev * self.template_stddev;
                    let corr = numerator / denominator;

                    if corr > max_corr {
                        max_corr = corr;
                    }
                }

                if max_corr >= self.threshold {
                    log::info!(
                        "CorrelationFilterMatch succeeded for {}: score={}",
                        self.name,
                        max_corr
                    );
                    return (true, max_corr);
                }
            }
        }

        (false, max_corr)
    }
}

impl TelltaleAlgorithm for CorrelationFilterMatch {
    fn check(&mut self, buffer: &DisplayBuffer) -> bool {
        self.check_with_score(buffer).0
    }
}
