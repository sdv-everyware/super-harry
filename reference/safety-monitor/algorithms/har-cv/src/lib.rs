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

//! Computer Vision library for Display Safety Monitor.
//!
//! Provides algorithms for real-time telltale detection via pixel analysis,
//! including color matching, edge detection, and corner detection.

#![allow(clippy::too_many_arguments)]

use anyhow::Result;
use har_correlation_filter_algorithm::CorrelationFilterMatch;
use har_screencap::{DisplayBuffer, DrmFourcc, Rect};
use serde::Deserialize;
use std::collections::HashMap;

/// Defines a specific CV detection task to be performed within an ROI.
#[derive(Debug, Clone, Deserialize)]
pub enum WatcherTask {
    /// Matches a template using a sliding window correlation filter.
    TemplateMatch {
        /// ID of the template to match.
        template_id: String,
        /// Minimum correlation score required for a success.
        threshold: f32,
    },
    /// Verifies that the average color of an ROI matches a reference.
    ColorCheck {
        /// Expected RGBA values.
        expected_rgba: [u8; 4],
        /// Per-channel variance allowed.
        tolerance: u8,
    },
    /// Detects structural features by analyzing pixel gradients.
    EdgeDetection {
        /// Magnitude threshold for a pixel to be considered an edge.
        threshold: u8,
        /// Minimum percentage of pixels that must be edges.
        expected_density: f32,
    },
    /// Detects interest points using the Harris Response function.
    CornerDetection {
        /// Harris detector free parameter.
        k_factor: f32,
        /// Threshold for the response function.
        threshold: f32,
        /// Minimum number of corners required for a match.
        min_corners: u32,
    },
}

/// A monitoring unit that associates an ROI with a specific CV task.
#[derive(Debug, Clone)]
pub struct Watcher {
    /// Unique identifier for this watcher.
    pub id: String,
    /// Screen area to monitor.
    pub roi: Rect,
    /// The algorithm and configuration to execute.
    pub task: WatcherTask,
}

/// The outcome of a single CV task execution.
#[derive(Debug, Clone)]
pub struct CvResult {
    /// ID of the originating watcher.
    pub watcher_id: String,
    /// True if the algorithm's criteria were satisfied.
    pub is_matched: bool,
    /// Diagnostic metrics (e.g. actual edge density).
    pub metadata: HashMap<String, String>,
}

/// Orchestrates CV task execution across multiple Regions of Interest.
pub struct CvProcessor {
    watchers: Vec<Watcher>,
    filters: HashMap<String, CorrelationFilterMatch>,
}

impl CvProcessor {
    /// Creates a new processor with the given set of watchers.
    pub fn new(watchers: Vec<Watcher>) -> Self {
        Self { watchers, filters: HashMap::new() }
    }

    /// Associates a correlation filter with a specific watcher ID.
    pub fn add_filter(&mut self, watcher_id: String, filter: CorrelationFilterMatch) {
        self.filters.insert(watcher_id, filter);
    }

    /// Evaluates a display buffer against all registered watchers.
    ///
    /// This method performs ROI intersection, data cropping (using Cow to minimize copies),
    /// and dispatches to the relevant CV implementations.
    pub fn process(&mut self, buffer: &DisplayBuffer) -> Result<Vec<CvResult>> {
        let mut results = Vec::new();
        log::info!("CV Trace: process() called with {} watchers", self.watchers.len());

        let data = buffer.data();
        let b_roi = buffer.roi();
        let pixel_format = buffer.pixel_format();

        for i in 0..self.watchers.len() {
            let watcher = &self.watchers[i];
            log::info!(
                "CV Trace: Checking watcher {} (ROI {:?}) against buffer ROI {:?}",
                watcher.id,
                watcher.roi,
                b_roi
            );

            let (working_data, w_width, w_height) = if let Some(br) = b_roi {
                if watcher.roi == br {
                    (std::borrow::Cow::Borrowed(data), br.width as usize, br.height as usize)
                } else if is_contained(watcher.roi, br) {
                    // Extract the sub-ROI from the larger buffer
                    let rel_x = (watcher.roi.x - br.x) as usize;
                    let rel_y = (watcher.roi.y - br.y) as usize;
                    let mut cropped = Vec::with_capacity(
                        watcher.roi.width as usize * watcher.roi.height as usize * 4,
                    );
                    let stride = br.width as usize * 4;

                    for y in 0..watcher.roi.height as usize {
                        let start = (rel_y + y) * stride + rel_x * 4;
                        let end = start + watcher.roi.width as usize * 4;
                        cropped.extend_from_slice(&data[start..end]);
                    }

                    log::info!("CV Trace: Watcher {} cropped from buffer ROI", watcher.id);
                    (
                        std::borrow::Cow::Owned(cropped),
                        watcher.roi.width as usize,
                        watcher.roi.height as usize,
                    )
                } else {
                    continue;
                }
            } else {
                continue;
            };

            log::info!("CV Trace: Running task for {}", watcher.id);
            let task = watcher.task.clone();
            let id = watcher.id.clone();
            let res = match task {
                WatcherTask::TemplateMatch { .. } => {
                    // Create a temporary DisplayBuffer from the cropped data for the filter
                    let temp_buffer = DisplayBuffer::new(
                        working_data.to_vec(),
                        w_width,
                        w_height,
                        pixel_format,
                        Some(watcher.roi),
                        buffer.plane_id(),
                    );
                    self.perform_template_match(&id, &temp_buffer)
                }
                WatcherTask::ColorCheck { expected_rgba, tolerance } => self.perform_color_check(
                    &id,
                    &working_data,
                    w_width,
                    w_height,
                    expected_rgba,
                    tolerance,
                    pixel_format,
                ),
                WatcherTask::EdgeDetection { threshold, expected_density } => self
                    .perform_edge_detection(
                        &id,
                        &working_data,
                        w_width,
                        w_height,
                        threshold,
                        expected_density,
                        pixel_format,
                    ),
                WatcherTask::CornerDetection { k_factor, threshold, min_corners } => self
                    .perform_corner_detection(
                        &id,
                        &working_data,
                        w_width,
                        w_height,
                        (k_factor, threshold, min_corners),
                        pixel_format,
                    ),
            };
            results.push(res);
        }

        Ok(results)
    }

    /// Dispatches a template matching request to the pre-loaded Correlation Filter.
    fn perform_template_match(&mut self, watcher_id: &str, buffer: &DisplayBuffer) -> CvResult {
        let (is_matched, score) = if let Some(filter) = self.filters.get_mut(watcher_id) {
            filter.check_with_score(buffer)
        } else {
            log::warn!("No correlation filter found for watcher {}", watcher_id);
            (false, 0.0)
        };

        let mut metadata = HashMap::new();
        metadata.insert("score".to_string(), score.to_string());

        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    /// Calculates average ROI color and compares it to a reference within a given tolerance.
    fn perform_color_check(
        &self,
        watcher_id: &str,
        data: &[u8],
        _w: usize,
        _h: usize,
        expected: [u8; 4],
        tolerance: u8,
        format: DrmFourcc,
    ) -> CvResult {
        let mut sum_r: u64 = 0;
        let mut sum_g: u64 = 0;
        let mut sum_b: u64 = 0;
        let mut sum_a: u64 = 0;

        for chunk in data.chunks_exact(4) {
            match format {
                DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => {
                    // Hardware observed order (RGBA) despite DRM label
                    sum_r += chunk[0] as u64;
                    sum_g += chunk[1] as u64;
                    sum_b += chunk[2] as u64;
                    sum_a += chunk[3] as u64;
                }
                _ => {
                    // Assume RGBA
                    sum_r += chunk[0] as u64;
                    sum_g += chunk[1] as u64;
                    sum_b += chunk[2] as u64;
                    sum_a += chunk[3] as u64;
                }
            }
        }

        let count = (data.len() / 4) as u64;
        let avg_r = (sum_r / count) as u8;
        let avg_g = (sum_g / count) as u8;
        let avg_b = (sum_b / count) as u8;
        let avg_a = (sum_a / count) as u8;

        let brightness = (avg_r as u32 + avg_g as u32 + avg_b as u32) / 3;

        let diff_r = (avg_r as i16 - expected[0] as i16).unsigned_abs() as u8;
        let diff_g = (avg_g as i16 - expected[1] as i16).unsigned_abs() as u8;
        let diff_b = (avg_b as i16 - expected[2] as i16).unsigned_abs() as u8;
        let diff_a = (avg_a as i16 - expected[3] as i16).unsigned_abs() as u8;

        let is_matched = diff_r <= tolerance
            && diff_g <= tolerance
            && diff_b <= tolerance
            && diff_a <= tolerance;

        if !is_matched {
            log::info!(
                "CV Color mismatch for {}: Expected {:?}, Got {:?} (brightness {}, format {:?}, diff {:?}, tol {})",
                watcher_id,
                expected,
                [avg_r, avg_g, avg_b, avg_a],
                brightness,
                format,
                [diff_r, diff_g, diff_b, diff_a],
                tolerance
            );
        }

        let mut metadata = HashMap::new();
        metadata.insert("avg_rgba".to_string(), format!("{:?}", [avg_r, avg_g, avg_b, avg_a]));
        metadata.insert("expected_rgba".to_string(), format!("{:?}", expected));
        metadata.insert("diff_rgba".to_string(), format!("{:?}", [diff_r, diff_g, diff_b, diff_a]));
        metadata.insert("brightness".to_string(), brightness.to_string());
        metadata.insert("format".to_string(), format!("{:?}", format));

        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    /// Evaluates structural presence by computing Sobel gradients and measuring edge density.
    fn perform_edge_detection(
        &self,
        watcher_id: &str,
        data: &[u8],
        w: usize,
        h: usize,
        threshold: u8,
        expected_density: f32,
        format: DrmFourcc,
    ) -> CvResult {
        if w < 3 || h < 3 {
            return CvResult {
                watcher_id: watcher_id.to_string(),
                is_matched: false,
                metadata: HashMap::new(),
            };
        }

        let gray = self.to_grayscale(data, w, h, format);
        let mut edge_count = 0;
        let mut max_magnitude = 0.0f32;

        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let gx = -gray[(y - 1) * w + (x - 1)]
                    + gray[(y - 1) * w + (x + 1)]
                    + -2.0 * gray[y * w + (x - 1)]
                    + 2.0 * gray[y * w + (x + 1)]
                    - gray[(y + 1) * w + (x - 1)]
                    + gray[(y + 1) * w + (x + 1)];

                let gy = -gray[(y - 1) * w + (x - 1)] + -2.0 * gray[(y - 1) * w + x]
                    - gray[(y - 1) * w + (x + 1)]
                    + gray[(y + 1) * w + (x - 1)]
                    + 2.0 * gray[(y + 1) * w + x]
                    + gray[(y + 1) * w + (x + 1)];

                let mag = (gx * gx + gy * gy).sqrt();
                if mag > max_magnitude {
                    max_magnitude = mag;
                }

                if mag > threshold as f32 {
                    edge_count += 1;
                }
            }
        }

        let total_pixels = (w - 2) * (h - 2);
        let density = edge_count as f32 / total_pixels as f32;
        let is_matched = density >= expected_density;

        let mut metadata = HashMap::new();
        metadata.insert("edge_count".to_string(), edge_count.to_string());
        metadata.insert("density".to_string(), density.to_string());
        metadata.insert("expected_density".to_string(), expected_density.to_string());
        metadata.insert("max_magnitude".to_string(), max_magnitude.to_string());

        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    /// Identifies interest points using a 3x3 Harris corner response matrix.
    fn perform_corner_detection(
        &self,
        watcher_id: &str,
        data: &[u8],
        w: usize,
        h: usize,
        params: (f32, f32, u32),
        format: DrmFourcc,
    ) -> CvResult {
        let (k, threshold, min_corners) = params;
        if w < 5 || h < 5 {
            return CvResult {
                watcher_id: watcher_id.to_string(),
                is_matched: false,
                metadata: HashMap::new(),
            };
        }

        let gray = self.to_grayscale(data, w, h, format);
        let mut ix = vec![0.0f32; w * h];
        let mut iy = vec![0.0f32; w * h];

        // 1. Compute Gradients
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                ix[y * w + x] = -gray[(y - 1) * w + (x - 1)]
                    + gray[(y - 1) * w + (x + 1)]
                    + -2.0 * gray[y * w + (x - 1)]
                    + 2.0 * gray[y * w + (x + 1)]
                    - gray[(y + 1) * w + (x - 1)]
                    + gray[(y + 1) * w + (x + 1)];

                iy[y * w + x] = -gray[(y - 1) * w + (x - 1)] + -2.0 * gray[(y - 1) * w + x]
                    - gray[(y - 1) * w + (x + 1)]
                    + gray[(y + 1) * w + (x - 1)]
                    + 2.0 * gray[(y + 1) * w + x]
                    + gray[(y + 1) * w + (x + 1)];
            }
        }

        // 2. Compute Ix^2, Iy^2, Ixy
        let mut ixx = vec![0.0f32; w * h];
        let mut iyy = vec![0.0f32; w * h];
        let mut ixy = vec![0.0f32; w * h];
        for i in 0..w * h {
            ixx[i] = ix[i] * ix[i];
            iyy[i] = iy[i] * iy[i];
            ixy[i] = ix[i] * iy[i];
        }

        // 3. Compute sums (3x3 Box Blur)
        let mut sxx = vec![0.0f32; w * h];
        let mut syy = vec![0.0f32; w * h];
        let mut sxy = vec![0.0f32; w * h];
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let idx = (y as i32 + dy) as usize * w + (x as i32 + dx) as usize;
                        sxx[y * w + x] += ixx[idx];
                        syy[y * w + x] += iyy[idx];
                        sxy[y * w + x] += ixy[idx];
                    }
                }
            }
        }

        // 4. Compute Harris Response
        let mut r = vec![0.0f32; w * h];
        for i in 0..w * h {
            let det = sxx[i] * syy[i] - sxy[i] * sxy[i];
            let trace = sxx[i] + syy[i];
            r[i] = det - k * (trace * trace);
        }

        // 5. Threshold and Non-Maximum Suppression
        let mut corner_count = 0;
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                let val = r[y * w + x];
                if val > threshold {
                    let mut is_max = true;
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            if dy == 0 && dx == 0 {
                                continue;
                            }
                            if r[(y as i32 + dy) as usize * w + (x as i32 + dx) as usize] > val {
                                is_max = false;
                                break;
                            }
                        }
                        if !is_max {
                            break;
                        }
                    }
                    if is_max {
                        corner_count += 1;
                    }
                }
            }
        }

        let is_matched = corner_count >= min_corners;
        let mut metadata = HashMap::new();
        metadata.insert("corner_count".to_string(), corner_count.to_string());
        metadata.insert("min_corners".to_string(), min_corners.to_string());
        metadata.insert("threshold".to_string(), threshold.to_string());

        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    /// Converts an RGBA buffer to grayscale floats using the luminosity formula.
    fn to_grayscale(&self, data: &[u8], w: usize, h: usize, format: DrmFourcc) -> Vec<f32> {
        let mut gray = Vec::with_capacity(w * h);
        for chunk in data.chunks_exact(4) {
            let (r, g, b) = match format {
                DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => {
                    // Observed RGBA order in hardware
                    (chunk[0] as f32, chunk[1] as f32, chunk[2] as f32)
                }
                _ => (chunk[0] as f32, chunk[1] as f32, chunk[2] as f32),
            };
            // Standard luminance conversion: 0.299R + 0.587G + 0.114B
            gray.push(0.299 * r + 0.587 * g + 0.114 * b);
        }
        gray
    }
}

/// Helper function to check if one Rect is fully contained within another.
#[allow(dead_code)]
fn is_contained(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_edge_detection_square() {
        let w = 10;
        let h = 10;
        let mut data = vec![0u8; w * h * 4];

        // Draw a 4x4 white square in the middle
        for y in 3..7 {
            for x in 3..7 {
                let idx = (y * w + x) * 4;
                data[idx] = 255;
                data[idx + 1] = 255;
                data[idx + 2] = 255;
                data[idx + 3] = 255;
            }
        }

        let processor = CvProcessor::new(vec![]);
        let watcher = Watcher {
            id: "test".to_string(),
            roi: Rect { x: 0, y: 0, width: w as u32, height: h as u32 },
            task: WatcherTask::EdgeDetection { threshold: 100, expected_density: 0.1 },
        };

        let res = processor.perform_edge_detection(
            &watcher.id,
            &data,
            w,
            h,
            100,
            0.1,
            DrmFourcc::Argb8888,
        );

        assert!(res.is_matched);
        assert!(res.metadata.contains_key("density"));
    }

    #[test]
    fn test_corner_detection_square() {
        let w = 20;
        let h = 20;
        let mut data = vec![0u8; w * h * 4];

        // Draw a 10x10 white square in the middle (should have 4 corners)
        for y in 5..15 {
            for x in 5..15 {
                let idx = (y * w + x) * 4;
                data[idx] = 255;
                data[idx + 1] = 255;
                data[idx + 2] = 255;
                data[idx + 3] = 255;
            }
        }

        let processor = CvProcessor::new(vec![]);
        let watcher = Watcher {
            id: "test".to_string(),
            roi: Rect { x: 0, y: 0, width: w as u32, height: h as u32 },
            task: WatcherTask::CornerDetection {
                k_factor: 0.04,
                threshold: 10000.0,
                min_corners: 4,
            },
        };

        let res = processor.perform_corner_detection(
            &watcher.id,
            &data,
            w,
            h,
            (0.04, 10000.0, 4),
            DrmFourcc::Argb8888,
        );

        assert!(res.is_matched);
        assert_eq!(res.metadata["corner_count"], "4");
    }
}
