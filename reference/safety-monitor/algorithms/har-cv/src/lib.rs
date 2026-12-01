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
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Defines a specific CV detection task to be performed within an ROI.
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    /// Robustly matches a template's geometric structure using RANSAC.
    RansacMatch {
        /// ID of the template point set.
        template_id: String,
        /// The actual points for the template (if pre-calibrated).
        /// Flattened as [x1, y1, x2, y2, ...]
        #[serde(default)]
        template_points: Option<Vec<f32>>,
        /// Minimum number of inliers required for a success.
        min_inliers: u32,
        /// Maximum distance for a point to be considered an inlier.
        inlier_threshold: f32,
        /// Gradient threshold to identify observed feature points in the ROI.
        feature_threshold: u8,
        /// If true, uses an Affine model (rotation, scale) instead of just translation.
        #[serde(default)]
        use_affine: bool,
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
/// Holds pre-allocated scratch buffers for CV processing to eliminate heap allocations in the main loop.
#[derive(Default)]
struct CvScratch {
    cropped_buffer: Vec<u8>,
    full_grayscale: Vec<f32>,
    watcher_grayscale: Vec<f32>,
    full_grayscale_valid: bool,
    integral_rgba: [Vec<u64>; 4],
    integral_rgba_valid: bool,
    integral_edges: std::collections::HashMap<u8, Vec<u32>>,
    integral_edges_valid: std::collections::HashSet<u8>,
    feature_points: Vec<har_ransac::Point>,
    observed_points: Vec<har_ransac::Point>,
    ransac_pairs: Vec<har_ransac::MatchPair>,
    ixx: Vec<f32>,
    iyy: Vec<f32>,
    ixy: Vec<f32>,
    corner_r: Vec<f32>,
}

impl CvScratch {
    /// Clears frame-specific validation flags.
    pub fn clear(&mut self) {
        self.full_grayscale_valid = false;
        self.integral_rgba_valid = false;
        self.integral_edges_valid.clear();
    }
}

/// Orchestrates CV task execution across multiple Regions of Interest.
pub struct CvProcessor {
    watchers: Vec<Watcher>,
    filters: HashMap<String, CorrelationFilterMatch>,
    point_sets: HashMap<String, Vec<har_ransac::Point>>,
    scratch: CvScratch,
}

impl CvProcessor {
    /// Creates a new processor with the given set of watchers.
    pub fn new(watchers: Vec<Watcher>) -> Self {
        Self {
            watchers,
            filters: HashMap::new(),
            point_sets: HashMap::new(),
            scratch: CvScratch::default(),
        }
    }

    /// Associates a correlation filter with a specific watcher ID.
    pub fn add_filter(&mut self, watcher_id: String, filter: CorrelationFilterMatch) {
        self.filters.insert(watcher_id, filter);
    }

    /// Associates a point set (template) with a specific watcher ID for RANSAC.
    pub fn add_point_set(&mut self, template_id: String, points: Vec<har_ransac::Point>) {
        self.point_sets.insert(template_id, points);
    }

    /// Crops a sub-region from the provided raw data.
    fn crop_to_roi(data: &[u8], src_w: usize, roi: Rect, out: &mut Vec<u8>) {
        out.clear();
        out.reserve((roi.width * roi.height * 4) as usize);
        for y in 0..roi.height {
            let start = (((roi.y + y) as usize * src_w) + roi.x as usize) * 4;
            let end = start + (roi.width as usize * 4);
            if end <= data.len() {
                out.extend_from_slice(&data[start..end]);
            }
        }
    }

    fn compute_integral_rgba(
        data: &[u8],
        w: usize,
        h: usize,
        format: DrmFourcc,
        out: &mut [Vec<u64>; 4],
    ) {
        let size = (w + 1) * (h + 1);
        for vec in out.iter_mut() {
            vec.clear();
            vec.resize(size, 0);
        }
        let stride = w + 1;

        for y in 0..h {
            let mut row_r = 0u64;
            let mut row_g = 0u64;
            let mut row_b = 0u64;
            let mut row_a = 0u64;
            for x in 0..w {
                let chunk = &data[(y * w + x) * 4..(y * w + x) * 4 + 4];
                let (r, g, b, a) = match format {
                    DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => {
                        (chunk[2], chunk[1], chunk[0], chunk[3])
                    }
                    _ => (chunk[0], chunk[1], chunk[2], chunk[3]),
                };
                row_r += r as u64;
                row_g += g as u64;
                row_b += b as u64;
                row_a += a as u64;

                let idx = (y + 1) * stride + (x + 1);
                out[0][idx] = out[0][y * stride + (x + 1)] + row_r;
                out[1][idx] = out[1][y * stride + (x + 1)] + row_g;
                out[2][idx] = out[2][y * stride + (x + 1)] + row_b;
                out[3][idx] = out[3][y * stride + (x + 1)] + row_a;
            }
        }
    }

    fn compute_integral_edges(gray: &[f32], w: usize, h: usize, threshold: u8, out: &mut Vec<u32>) {
        let size = (w + 1) * (h + 1);
        out.clear();
        out.resize(size, 0);
        let stride = w + 1;

        for y in 1..h - 1 {
            let mut row_sum = 0u32;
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

                if (gx * gx + gy * gy).sqrt() > threshold as f32 {
                    row_sum += 1;
                }
                out[(y + 1) * stride + (x + 1)] = out[y * stride + (x + 1)] + row_sum;
            }
            for x in (w - 1)..=w {
                out[(y + 1) * stride + x] = out[y * stride + x] + row_sum;
            }
        }
        for y in (h - 1)..=h {
            for x in 0..=w {
                let last_valid_y = h - 2;
                out[y * stride + x] = out[last_valid_y * stride + x];
            }
        }
    }

    /// Evaluates a display buffer against all registered watchers.
    pub fn process(&mut self, buffer: &DisplayBuffer) -> Result<Vec<CvResult>> {
        self.scratch.clear();
        let watchers = &self.watchers;
        let filters = &mut self.filters;
        let point_sets = &self.point_sets;
        let scratch = &mut self.scratch;

        let mut results = Vec::new();
        log::info!("CV Trace: process() called with {} watchers", watchers.len());

        let data = buffer.data();
        let b_roi = buffer.roi();
        let pixel_format = buffer.pixel_format();
        let b_width = buffer.width();
        let b_height = buffer.height();

        for watcher in watchers {
            let mut should_search = false;
            let (working_data, w_width, w_height) = if let Some(br) = b_roi {
                if watcher.roi == br {
                    (data, b_width, b_height)
                } else if watcher.roi.width as usize <= b_width
                    && watcher.roi.height as usize <= b_height
                {
                    let supports_search = matches!(
                        watcher.task,
                        WatcherTask::TemplateMatch { .. }
                            | WatcherTask::ColorCheck { .. }
                            | WatcherTask::EdgeDetection { .. }
                    );

                    if supports_search {
                        should_search = true;
                        (data, b_width, b_height)
                    } else if watcher.roi.x >= br.x
                        && watcher.roi.y >= br.y
                        && (watcher.roi.x + watcher.roi.width) <= (br.x + b_width as u32)
                        && (watcher.roi.y + watcher.roi.height) <= (br.y + b_height as u32)
                    {
                        let rel_roi = har_screencap::Rect {
                            x: watcher.roi.x - br.x,
                            y: watcher.roi.y - br.y,
                            width: watcher.roi.width,
                            height: watcher.roi.height,
                        };
                        Self::crop_to_roi(data, b_width, rel_roi, &mut scratch.cropped_buffer);
                        (
                            scratch.cropped_buffer.as_slice(),
                            watcher.roi.width as usize,
                            watcher.roi.height as usize,
                        )
                    } else {
                        continue;
                    }
                } else {
                    continue;
                }
            } else {
                continue;
            };

            let id = watcher.id.clone();
            let res = match &watcher.task {
                WatcherTask::TemplateMatch { .. } => Self::perform_template_match(
                    &id,
                    working_data,
                    w_width,
                    w_height,
                    pixel_format,
                    filters,
                ),
                WatcherTask::ColorCheck { expected_rgba, tolerance } => {
                    let int_rgba = if should_search {
                        if !scratch.integral_rgba_valid {
                            Self::compute_integral_rgba(
                                data,
                                b_width,
                                b_height,
                                pixel_format,
                                &mut scratch.integral_rgba,
                            );
                            scratch.integral_rgba_valid = true;
                        }
                        Some(&scratch.integral_rgba)
                    } else {
                        None
                    };
                    Self::perform_color_check(
                        &id,
                        working_data,
                        w_width,
                        w_height,
                        *expected_rgba,
                        *tolerance,
                        pixel_format,
                        int_rgba,
                        watcher.roi,
                    )
                }
                WatcherTask::EdgeDetection { threshold, expected_density } => {
                    let gray = if should_search {
                        if !scratch.full_grayscale_valid {
                            Self::to_grayscale(
                                data,
                                b_width,
                                b_height,
                                pixel_format,
                                &mut scratch.full_grayscale,
                            );
                            scratch.full_grayscale_valid = true;
                        }
                        &scratch.full_grayscale
                    } else {
                        Self::to_grayscale(
                            working_data,
                            w_width,
                            w_height,
                            pixel_format,
                            &mut scratch.watcher_grayscale,
                        );
                        &scratch.watcher_grayscale
                    };
                    let int_edges = if should_search {
                        if !scratch.integral_edges_valid.contains(threshold) {
                            let int = scratch.integral_edges.entry(*threshold).or_default();
                            Self::compute_integral_edges(gray, b_width, b_height, *threshold, int);
                            scratch.integral_edges_valid.insert(*threshold);
                        }
                        scratch.integral_edges.get(threshold)
                    } else {
                        None
                    };
                    Self::perform_edge_detection(
                        &id,
                        gray,
                        w_width,
                        w_height,
                        *threshold,
                        *expected_density,
                        int_edges,
                        watcher.roi,
                    )
                }
                WatcherTask::CornerDetection { k_factor, threshold, min_corners } => {
                    let gray = if should_search {
                        if !scratch.full_grayscale_valid {
                            Self::to_grayscale(
                                data,
                                b_width,
                                b_height,
                                pixel_format,
                                &mut scratch.full_grayscale,
                            );
                            scratch.full_grayscale_valid = true;
                        }
                        &scratch.full_grayscale
                    } else {
                        Self::to_grayscale(
                            working_data,
                            w_width,
                            w_height,
                            pixel_format,
                            &mut scratch.watcher_grayscale,
                        );
                        &scratch.watcher_grayscale
                    };
                    Self::perform_corner_detection(
                        &id,
                        gray,
                        w_width,
                        w_height,
                        (*k_factor, *threshold, *min_corners),
                        &mut scratch.ixx,
                        &mut scratch.iyy,
                        &mut scratch.ixy,
                        &mut scratch.corner_r,
                    )
                }
                WatcherTask::RansacMatch {
                    template_id,
                    template_points,
                    min_inliers,
                    inlier_threshold,
                    feature_threshold,
                    use_affine,
                } => {
                    let gray = if should_search {
                        if !scratch.full_grayscale_valid {
                            Self::to_grayscale(
                                data,
                                b_width,
                                b_height,
                                pixel_format,
                                &mut scratch.full_grayscale,
                            );
                            scratch.full_grayscale_valid = true;
                        }
                        &scratch.full_grayscale
                    } else {
                        Self::to_grayscale(
                            working_data,
                            w_width,
                            w_height,
                            pixel_format,
                            &mut scratch.watcher_grayscale,
                        );
                        &scratch.watcher_grayscale
                    };
                    Self::perform_ransac_match(
                        &id,
                        gray,
                        w_width,
                        w_height,
                        template_id,
                        template_points.as_ref(),
                        *min_inliers,
                        *inlier_threshold,
                        *feature_threshold,
                        *use_affine,
                        point_sets,
                        &mut scratch.feature_points,
                        &mut scratch.observed_points,
                        &mut scratch.ransac_pairs,
                    )
                }
            };
            results.push(res);
        }
        Ok(results)
    }

    fn perform_template_match(
        watcher_id: &str,
        data: &[u8],
        w: usize,
        h: usize,
        format: DrmFourcc,
        filters: &mut HashMap<String, CorrelationFilterMatch>,
    ) -> CvResult {
        let (is_matched, score) = if let Some(filter) = filters.get_mut(watcher_id) {
            filter.check_with_score(data, w, h, format)
        } else {
            (false, 0.0)
        };
        let mut metadata = HashMap::new();
        metadata.insert("score".to_string(), score.to_string());
        log::info!(
            "Watcher {}: TemplateMatch is_matched={}, score={}",
            watcher_id,
            is_matched,
            score
        );
        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    /// Matches a template using RANSAC.
    pub fn perform_ransac_match(
        watcher_id: &str,
        gray: &[f32],
        w: usize,
        h: usize,
        template_id: &str,
        template_points: Option<&Vec<f32>>,
        min_inliers: u32,
        inlier_threshold: f32,
        feature_threshold: u8,
        use_affine: bool,
        point_sets: &HashMap<String, Vec<har_ransac::Point>>,
        feature_points: &mut Vec<har_ransac::Point>,
        observed_points: &mut Vec<har_ransac::Point>,
        ransac_pairs: &mut Vec<har_ransac::MatchPair>,
    ) -> CvResult {
        let mut is_matched = false;
        let mut metadata = HashMap::new();

        let tp_slice: &[har_ransac::Point] = if let Some(tp) = template_points {
            feature_points.clear();
            for chunk in tp.chunks_exact(2) {
                feature_points.push(har_ransac::Point { x: chunk[0], y: chunk[1] });
            }
            feature_points
        } else if let Some(pts) = point_sets.get(template_id) {
            pts.as_slice()
        } else {
            &[]
        };

        if !tp_slice.is_empty() {
            Self::extract_feature_points(gray, w, h, feature_threshold, observed_points);
            ransac_pairs.clear();
            for tp in tp_slice {
                let mut best_dist = f32::MAX;
                let mut best_p = None;
                for op in observed_points.iter() {
                    let dist_sq = (tp.x - op.x).powi(2) + (tp.y - op.y).powi(2);
                    if dist_sq < best_dist {
                        best_dist = dist_sq;
                        best_p = Some(*op);
                    }
                }
                if let Some(op) = best_p {
                    ransac_pairs.push(har_ransac::MatchPair { template: *tp, observed: op });
                }
            }
            let config = har_ransac::RansacConfig {
                max_iterations: 100,
                inlier_threshold,
                min_inliers: min_inliers as usize,
                early_exit_ratio: None,
            };
            if use_affine {
                if let Some(result) = har_ransac::estimate_affine(ransac_pairs, &config) {
                    is_matched = true;
                    metadata.insert("affine_a".to_string(), result.model.a.to_string());
                    metadata.insert("affine_d".to_string(), result.model.d.to_string());
                }
            } else if let Some(result) = har_ransac::estimate_translation(ransac_pairs, &config) {
                is_matched = true;
                metadata.insert("inlier_count".to_string(), result.inlier_count.to_string());
            }
        }
        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    /// Extracts high-gradient points.
    pub fn extract_feature_points(
        gray: &[f32],
        w: usize,
        h: usize,
        threshold: u8,
        out: &mut Vec<har_ransac::Point>,
    ) {
        out.clear();
        if w < 3 || h < 3 {
            return;
        }
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let gx = -gray[(y - 1) * w + (x - 1)] + gray[(y - 1) * w + (x + 1)]
                    - 2.0 * gray[y * w + (x - 1)]
                    + 2.0 * gray[y * w + (x + 1)]
                    - gray[(y + 1) * w + (x - 1)]
                    + gray[(y + 1) * w + (x + 1)];
                let gy = -gray[(y - 1) * w + (x - 1)]
                    - 2.0 * gray[(y - 1) * w + x]
                    - gray[(y - 1) * w + (x + 1)]
                    + gray[(y + 1) * w + (x - 1)]
                    + 2.0 * gray[(y + 1) * w + x]
                    + gray[(y + 1) * w + (x + 1)];
                if (gx * gx + gy * gy).sqrt() > threshold as f32 {
                    out.push(har_ransac::Point { x: x as f32, y: y as f32 });
                }
            }
        }
    }

    fn perform_color_check(
        watcher_id: &str,
        data: &[u8],
        w: usize,
        h: usize,
        expected: [u8; 4],
        tolerance: u8,
        format: DrmFourcc,
        integral_rgba: Option<&[Vec<u64>; 4]>,
        watcher_roi: Rect,
    ) -> CvResult {
        let mut is_matched = false;
        let mut final_rgba = [0u8; 4];
        let mut match_pos = (0, 0);
        if let Some([int_r, int_g, int_b, int_a]) = integral_rgba {
            let stride = w + 1;
            let ww = watcher_roi.width as usize;
            let wh = watcher_roi.height as usize;
            let count = (ww * wh) as u64;
            if w >= ww && h >= wh && count > 0 {
                let mut min_dist = i32::MAX;
                let mut closest_avg = [0u8; 4];
                let mut closest_pos = (0, 0);
                'search: for dy in 0..=h - wh {
                    for dx in 0..=w - ww {
                        let x1 = dx;
                        let y1 = dy;
                        let x2 = dx + ww;
                        let y2 = dy + wh;
                        let s_r = (int_r[y2 * stride + x2] + int_r[y1 * stride + x1])
                            .saturating_sub(int_r[y1 * stride + x2] + int_r[y2 * stride + x1]);
                        let s_g = (int_g[y2 * stride + x2] + int_g[y1 * stride + x1])
                            .saturating_sub(int_g[y1 * stride + x2] + int_g[y2 * stride + x1]);
                        let s_b = (int_b[y2 * stride + x2] + int_b[y1 * stride + x1])
                            .saturating_sub(int_b[y1 * stride + x2] + int_b[y2 * stride + x1]);
                        let s_a = (int_a[y2 * stride + x2] + int_a[y1 * stride + x1])
                            .saturating_sub(int_a[y1 * stride + x2] + int_a[y2 * stride + x1]);
                        let active_count = s_a / 255;
                        let avg = if active_count > 0 {
                            [
                                (s_r / active_count) as u8,
                                (s_g / active_count) as u8,
                                (s_b / active_count) as u8,
                                (s_a / active_count) as u8,
                            ]
                        } else {
                            [0, 0, 0, 0]
                        };
                        let dist = (avg[0] as i32 - expected[0] as i32).abs()
                            + (avg[1] as i32 - expected[1] as i32).abs()
                            + (avg[2] as i32 - expected[2] as i32).abs();
                        if dist < min_dist {
                            min_dist = dist;
                            closest_avg = avg;
                            closest_pos = (dx, dy);
                        }
                        if (avg[0] as i16 - expected[0] as i16).unsigned_abs() as u8 <= tolerance
                            && (avg[1] as i16 - expected[1] as i16).unsigned_abs() as u8
                                <= tolerance
                            && (avg[2] as i16 - expected[2] as i16).unsigned_abs() as u8
                                <= tolerance
                            && (avg[3] as i16 - expected[3] as i16).unsigned_abs() as u8
                                <= tolerance
                        {
                            is_matched = true;
                            final_rgba = avg;
                            match_pos = (dx, dy);
                            break 'search;
                        }
                    }
                }
                if !is_matched {
                    final_rgba = closest_avg;
                    match_pos = closest_pos;
                }
            }
        } else {
            let mut sums = [0u64; 4];
            let mut active_count = 0u64;
            for chunk in data.chunks_exact(4) {
                let (r, g, b, a) = match format {
                    DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => {
                        (chunk[2], chunk[1], chunk[0], chunk[3])
                    }
                    _ => (chunk[0], chunk[1], chunk[2], chunk[3]),
                };
                if a > 0 {
                    sums[0] += r as u64;
                    sums[1] += g as u64;
                    sums[2] += b as u64;
                    sums[3] += a as u64;
                    active_count += 1;
                }
            }
            if active_count > 0 {
                let avg = [
                    (sums[0] / active_count) as u8,
                    (sums[1] / active_count) as u8,
                    (sums[2] / active_count) as u8,
                    (sums[3] / active_count) as u8,
                ];
                final_rgba = avg;
                is_matched = (avg[0] as i16 - expected[0] as i16).unsigned_abs() as u8 <= tolerance
                    && (avg[1] as i16 - expected[1] as i16).unsigned_abs() as u8 <= tolerance
                    && (avg[2] as i16 - expected[2] as i16).unsigned_abs() as u8 <= tolerance
                    && (avg[3] as i16 - expected[3] as i16).unsigned_abs() as u8 <= tolerance;
            }
        }

        log::info!("Watcher {}: is_matched={}, match_pos={:?}, final avg rgba={:?}, expected={:?}, search_mode={}", watcher_id, is_matched, match_pos, final_rgba, expected, integral_rgba.is_some());
        let mut metadata = HashMap::new();
        metadata.insert("avg_rgba".to_string(), format!("{:?}", final_rgba));
        if integral_rgba.is_some() {
            metadata.insert("search_mode".to_string(), "true".to_string());
        }
        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    fn perform_edge_detection(
        watcher_id: &str,
        gray: &[f32],
        w: usize,
        h: usize,
        threshold: u8,
        expected_density: f32,
        integral_edges: Option<&Vec<u32>>,
        watcher_roi: Rect,
    ) -> CvResult {
        let mut is_matched = false;
        let mut final_density = 0.0f32;
        if let Some(integral_edges) = integral_edges {
            let stride = w + 1;
            let ww = watcher_roi.width as usize;
            let wh = watcher_roi.height as usize;
            let mut max_density = 0.0f32;
            if w >= ww && h >= wh {
                let sw = ww.saturating_sub(2);
                let sh = wh.saturating_sub(2);
                let total = sw * sh;
                if total > 0 {
                    for dy in 0..=h - wh {
                        for dx in 0..=w - ww {
                            let x1 = dx + 1;
                            let y1 = dy + 1;
                            let x2 = dx + ww - 1;
                            let y2 = dy + wh - 1;
                            let count = (integral_edges[y2 * stride + x2]
                                + integral_edges[y1 * stride + x1])
                                .saturating_sub(
                                    integral_edges[y1 * stride + x2]
                                        + integral_edges[y2 * stride + x1],
                                );
                            let density = count as f32 / total as f32;
                            if density > max_density {
                                max_density = density;
                            }
                        }
                    }
                }
            }
            final_density = max_density;
            is_matched = final_density >= expected_density;
        } else {
            let mut edge_count = 0;
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let gx = -gray[(y - 1) * w + (x - 1)] + gray[(y - 1) * w + (x + 1)]
                        - 2.0 * gray[y * w + (x - 1)]
                        + 2.0 * gray[y * w + (x + 1)]
                        - gray[(y + 1) * w + (x - 1)]
                        + gray[(y + 1) * w + (x + 1)];
                    let gy = -gray[(y - 1) * w + (x - 1)]
                        - 2.0 * gray[(y - 1) * w + x]
                        - gray[(y - 1) * w + (x + 1)]
                        + gray[(y + 1) * w + (x - 1)]
                        + 2.0 * gray[(y + 1) * w + x]
                        + gray[(y + 1) * w + (x + 1)];
                    if (gx * gx + gy * gy).sqrt() > threshold as f32 {
                        edge_count += 1;
                    }
                }
            }
            let sw = w.saturating_sub(2);
            let sh = h.saturating_sub(2);
            let total = sw * sh;
            if total > 0 {
                final_density = edge_count as f32 / total as f32;
                is_matched = final_density >= expected_density;
            }
        }
        let mut metadata = HashMap::new();
        metadata.insert("edge_density".to_string(), final_density.to_string());
        if integral_edges.is_some() {
            metadata.insert("search_mode".to_string(), "true".to_string());
        }
        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    fn perform_corner_detection(
        watcher_id: &str,
        gray: &[f32],
        w: usize,
        h: usize,
        params: (f32, f32, u32),
        ixx: &mut Vec<f32>,
        iyy: &mut Vec<f32>,
        ixy: &mut Vec<f32>,
        corner_r: &mut Vec<f32>,
    ) -> CvResult {
        let (k, threshold, min_corners) = params;
        if w < 5 || h < 5 {
            return CvResult {
                watcher_id: watcher_id.to_string(),
                is_matched: false,
                metadata: HashMap::new(),
            };
        }
        let size = w * h;
        ixx.clear();
        ixx.resize(size, 0.0);
        iyy.clear();
        iyy.resize(size, 0.0);
        ixy.clear();
        ixy.resize(size, 0.0);
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let gx = -gray[(y - 1) * w + (x - 1)] + gray[(y - 1) * w + (x + 1)]
                    - 2.0 * gray[y * w + (x - 1)]
                    + 2.0 * gray[y * w + (x + 1)]
                    - gray[(y + 1) * w + (x - 1)]
                    + gray[(y + 1) * w + (x + 1)];
                let gy = -gray[(y - 1) * w + (x - 1)]
                    - 2.0 * gray[(y - 1) * w + x]
                    - gray[(y - 1) * w + (x + 1)]
                    + gray[(y + 1) * w + (x - 1)]
                    + 2.0 * gray[(y + 1) * w + x]
                    + gray[(y + 1) * w + (x + 1)];
                ixx[y * w + x] = gx * gx;
                iyy[y * w + x] = gy * gy;
                ixy[y * w + x] = gx * gy;
            }
        }
        let mut corner_count = 0;
        corner_r.clear();
        corner_r.resize(size, 0.0);
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let mut sxx = 0.0;
                let mut syy = 0.0;
                let mut sxy = 0.0;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let idx = (y as i32 + dy) as usize * w + (x as i32 + dx) as usize;
                        sxx += ixx[idx];
                        syy += iyy[idx];
                        sxy += ixy[idx];
                    }
                }
                let det = sxx * syy - sxy * sxy;
                let trace = sxx + syy;
                corner_r[y * w + x] = det - k * (trace * trace);
            }
        }
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                let val = corner_r[y * w + x];
                if val > threshold {
                    let mut is_max = true;
                    'check: for dy in -1..=1 {
                        for dx in -1..=1 {
                            if dy == 0 && dx == 0 {
                                continue;
                            }
                            if corner_r[(y as i32 + dy) as usize * w + (x as i32 + dx) as usize]
                                > val
                            {
                                is_max = false;
                                break 'check;
                            }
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
        CvResult { watcher_id: watcher_id.to_string(), is_matched, metadata }
    }

    /// Converts image to grayscale.
    pub fn to_grayscale(data: &[u8], w: usize, h: usize, format: DrmFourcc, out: &mut Vec<f32>) {
        out.resize(w * h, 0.0);
        for y in 0..h {
            let src_y = y;
            let src_row_start = src_y * w * 4;
            let dest_row_start = y * w;
            for x in 0..w {
                let chunk_idx = src_row_start + x * 4;
                let chunk = &data[chunk_idx..chunk_idx + 4];
                let (r, g, b) = match format {
                    DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => {
                        (chunk[2] as f32, chunk[1] as f32, chunk[0] as f32)
                    }
                    _ => (chunk[0] as f32, chunk[1] as f32, chunk[2] as f32),
                };
                out[dest_row_start + x] = 0.299 * r + 0.587 * g + 0.114 * b;
            }
        }
    }
}

/// Checks if a rect is contained.
pub fn is_contained(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_grayscale_row_order_and_formats() {
        // Create a 3x3 image:
        // Row 0: Red
        // Row 1: Green
        // Row 2: Blue
        let w = 3;
        let h = 3;
        let mut argb_data = vec![0u8; w * h * 4];

        // ARGB format: [B, G, R, A] in memory
        // Row 0: Red -> B=0, G=0, R=255, A=255
        for x in 0..w {
            let idx = x * 4;
            argb_data[idx] = 0;
            argb_data[idx + 1] = 0;
            argb_data[idx + 2] = 255;
            argb_data[idx + 3] = 255;
        }
        // Row 1: Green -> B=0, G=255, R=0, A=255
        for x in 0..w {
            let idx = (w + x) * 4;
            argb_data[idx] = 0;
            argb_data[idx + 1] = 255;
            argb_data[idx + 2] = 0;
            argb_data[idx + 3] = 255;
        }
        // Row 2: Blue -> B=255, G=0, R=0, A=255
        for x in 0..w {
            let idx = (2 * w + x) * 4;
            argb_data[idx] = 255;
            argb_data[idx + 1] = 0;
            argb_data[idx + 2] = 0;
            argb_data[idx + 3] = 255;
        }

        let mut gray = Vec::new();
        CvProcessor::to_grayscale(&argb_data, w, h, DrmFourcc::Argb8888, &mut gray);
        assert_eq!(gray.len(), w * h);

        // Expected weights: 0.299 * R + 0.587 * G + 0.114 * B
        let red_gray = 0.299 * 255.0;
        let green_gray = 0.587 * 255.0;
        let blue_gray = 0.114 * 255.0;

        // Row 0 must contain red_gray (top row, y=0)
        for &val in &gray[0..w] {
            assert!((val - red_gray).abs() < 1e-3, "Expected red_gray at row 0, got {}", val);
        }
        // Row 1 must contain green_gray (middle row, y=1)
        for &val in &gray[w..2 * w] {
            assert!((val - green_gray).abs() < 1e-3, "Expected green_gray at row 1, got {}", val);
        }
        // Row 2 must contain blue_gray (bottom row, y=2)
        for &val in &gray[2 * w..3 * w] {
            assert!((val - blue_gray).abs() < 1e-3, "Expected blue_gray at row 2, got {}", val);
        }

        // Test with Xrgb8888
        let mut gray_xrgb = Vec::new();
        CvProcessor::to_grayscale(&argb_data, w, h, DrmFourcc::Xrgb8888, &mut gray_xrgb);
        assert_eq!(gray, gray_xrgb);
    }

    #[test]
    fn test_to_grayscale_dimensions_and_solid_colors() {
        // 1x1 image
        let white_pixel = [255u8, 255, 255, 255];
        let mut gray_white = Vec::new();
        CvProcessor::to_grayscale(&white_pixel, 1, 1, DrmFourcc::Argb8888, &mut gray_white);
        assert_eq!(gray_white.len(), 1);
        assert!((gray_white[0] - 255.0).abs() < 1e-3);

        let black_pixel = [0u8, 0, 0, 255];
        let mut gray_black = Vec::new();
        CvProcessor::to_grayscale(&black_pixel, 1, 1, DrmFourcc::Argb8888, &mut gray_black);
        assert_eq!(gray_black.len(), 1);
        assert!((gray_black[0] - 0.0).abs() < 1e-3);
    }

    #[test]
    fn test_process_bounds_checks_and_roi_matching() {
        let b_width = 30;
        let b_height = 30;
        let buffer_data = vec![0u8; b_width * b_height * 4];

        // 1. Buffer with no ROI -> returns empty results
        let buffer_no_roi = DisplayBuffer::new(
            buffer_data.clone(),
            b_width,
            b_height,
            DrmFourcc::Argb8888,
            None,
            0,
        );
        let mut processor = CvProcessor::new(vec![Watcher {
            id: "w1".to_string(),
            roi: Rect { x: 0, y: 0, width: 10, height: 10 },
            task: WatcherTask::ColorCheck { expected_rgba: [0, 0, 0, 0], tolerance: 5 },
        }]);
        let results = processor.process(&buffer_no_roi).unwrap();
        assert_eq!(results.len(), 0);

        // 2. Watcher ROI dimension exceeds buffer dimension -> watcher is skipped
        let buffer_valid = DisplayBuffer::new(
            buffer_data.clone(),
            b_width,
            b_height,
            DrmFourcc::Argb8888,
            Some(Rect { x: 0, y: 0, width: b_width as u32, height: b_height as u32 }),
            0,
        );
        let mut processor_oversized = CvProcessor::new(vec![Watcher {
            id: "oversized".to_string(),
            roi: Rect { x: 0, y: 0, width: (b_width + 10) as u32, height: 10 },
            task: WatcherTask::ColorCheck { expected_rgba: [0, 0, 0, 0], tolerance: 5 },
        }]);
        let results = processor_oversized.process(&buffer_valid).unwrap();
        assert_eq!(results.len(), 0);

        // 3. Searchable watcher within dimension bounds -> succeeds in search mode
        let mut processor_search = CvProcessor::new(vec![Watcher {
            id: "searchable".to_string(),
            roi: Rect { x: 50, y: 50, width: 10, height: 10 },
            task: WatcherTask::ColorCheck { expected_rgba: [0, 0, 0, 0], tolerance: 5 },
        }]);
        let results = processor_search.process(&buffer_valid).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].watcher_id, "searchable");
        assert_eq!(results[0].metadata.get("search_mode").map(|s| s.as_str()), Some("true"));

        // 4. Non-searchable watcher (CornerDetection) inside buffer ROI bounds -> cropped and executed
        let mut processor_corner = CvProcessor::new(vec![Watcher {
            id: "corner_contained".to_string(),
            roi: Rect { x: 5, y: 5, width: 10, height: 10 },
            task: WatcherTask::CornerDetection {
                k_factor: 0.04,
                threshold: 1000.0,
                min_corners: 1,
            },
        }]);
        let results = processor_corner.process(&buffer_valid).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].watcher_id, "corner_contained");

        // 5. Non-searchable watcher (CornerDetection) outside buffer ROI bounds -> skipped
        let mut processor_corner_oob = CvProcessor::new(vec![Watcher {
            id: "corner_oob".to_string(),
            roi: Rect { x: 25, y: 25, width: 10, height: 10 }, // 25 + 10 = 35 > 30
            task: WatcherTask::CornerDetection {
                k_factor: 0.04,
                threshold: 1000.0,
                min_corners: 1,
            },
        }]);
        let results = processor_corner_oob.process(&buffer_valid).unwrap();
        assert_eq!(results.len(), 0);
    }

    #[test]
    fn test_is_contained() {
        let outer = Rect { x: 10, y: 10, width: 100, height: 100 };

        // Exactly equal
        assert!(is_contained(outer, outer));

        // Strictly inside
        assert!(is_contained(Rect { x: 20, y: 20, width: 50, height: 50 }, outer));

        // Exceeds left
        assert!(!is_contained(Rect { x: 5, y: 20, width: 50, height: 50 }, outer));

        // Exceeds top
        assert!(!is_contained(Rect { x: 20, y: 5, width: 50, height: 50 }, outer));

        // Exceeds right
        assert!(!is_contained(Rect { x: 80, y: 20, width: 40, height: 50 }, outer));

        // Exceeds bottom
        assert!(!is_contained(Rect { x: 20, y: 80, width: 50, height: 40 }, outer));

        // Completely outside
        assert!(!is_contained(Rect { x: 200, y: 200, width: 50, height: 50 }, outer));
    }

    #[test]
    fn test_extract_feature_points() {
        let mut pts = Vec::new();

        // Small dimensions < 3 -> should return empty
        let gray_small = vec![0.0f32; 4];
        CvProcessor::extract_feature_points(&gray_small, 2, 2, 50, &mut pts);
        assert!(pts.is_empty());

        // Flat image -> no high gradients -> empty
        let gray_flat = vec![100.0f32; 10 * 10];
        CvProcessor::extract_feature_points(&gray_flat, 10, 10, 50, &mut pts);
        assert!(pts.is_empty());

        // Image with sharp gradient
        let mut gray_edge = vec![0.0f32; 10 * 10];
        for y in 0..10 {
            for x in 5..10 {
                gray_edge[y * 10 + x] = 255.0;
            }
        }
        CvProcessor::extract_feature_points(&gray_edge, 10, 10, 50, &mut pts);
        assert!(!pts.is_empty(), "Should extract feature points along the edge");
    }

    #[test]
    fn test_perform_ransac_match_empty_template() {
        let point_sets = HashMap::new();
        let mut feature_points = Vec::new();
        let mut observed_points = Vec::new();
        let mut ransac_pairs = Vec::new();
        let gray = vec![0.0f32; 100];

        let result = CvProcessor::perform_ransac_match(
            "test_ransac",
            &gray,
            10,
            10,
            "non_existent",
            None,
            3,
            2.0,
            50,
            false,
            &point_sets,
            &mut feature_points,
            &mut observed_points,
            &mut ransac_pairs,
        );
        assert!(!result.is_matched);
    }

    #[test]
    fn test_search_mode_agnostic_of_home_location() {
        let w = 20;
        let h = 20;
        let data = vec![0u8; w * h * 4];
        let mut processor = CvProcessor::new(vec![Watcher {
            id: "telltale".to_string(),
            roi: Rect { x: 1000, y: 1000, width: 10, height: 10 },
            task: WatcherTask::EdgeDetection { threshold: 100, expected_density: 0.05 },
        }]);
        let buffer = DisplayBuffer::new(
            data,
            w,
            h,
            DrmFourcc::Argb8888,
            Some(Rect { x: 0, y: 0, width: w as u32, height: h as u32 }),
            0,
        );
        let results = processor.process(&buffer).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].metadata["search_mode"], "true");
    }

    #[test]
    fn test_edge_detection_square() {
        let w = 10;
        let h = 10;
        let mut data = vec![0u8; w * h * 4];
        for y in 3..7 {
            for x in 3..7 {
                let idx = (y * w + x) * 4;
                data[idx] = 255;
                data[idx + 1] = 255;
                data[idx + 2] = 255;
                data[idx + 3] = 255;
            }
        }
        let watcher = Watcher {
            id: "test".to_string(),
            roi: Rect { x: 0, y: 0, width: w as u32, height: h as u32 },
            task: WatcherTask::EdgeDetection { threshold: 100, expected_density: 0.1 },
        };
        let mut gray = Vec::new();
        CvProcessor::to_grayscale(&data, w, h, DrmFourcc::Argb8888, &mut gray);
        let res = CvProcessor::perform_edge_detection(
            &watcher.id,
            &gray,
            w,
            h,
            100,
            0.1,
            None,
            watcher.roi,
        );
        assert!(res.is_matched);
        assert!(res.metadata.contains_key("edge_density"));
    }

    #[test]
    fn test_edge_detection_search() {
        let w = 20;
        let h = 20;
        let mut data = vec![0u8; w * h * 4];
        for y in 12..16 {
            for x in 12..16 {
                let idx = (y * w + x) * 4;
                data[idx] = 255;
                data[idx + 1] = 255;
                data[idx + 2] = 255;
                data[idx + 3] = 255;
            }
        }
        let mut processor = CvProcessor::new(vec![Watcher {
            id: "telltale".to_string(),
            roi: Rect { x: 5, y: 5, width: 6, height: 6 },
            task: WatcherTask::EdgeDetection { threshold: 100, expected_density: 0.05 },
        }]);
        let buffer = DisplayBuffer::new(
            data,
            w,
            h,
            DrmFourcc::Argb8888,
            Some(Rect { x: 0, y: 0, width: w as u32, height: h as u32 }),
            0,
        );
        let results = processor.process(&buffer).unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_matched);
        assert_eq!(results[0].metadata["search_mode"], "true");
    }

    #[test]
    fn test_color_check_search() {
        let w = 20;
        let h = 20;
        let mut data = vec![0u8; w * h * 4];
        for y in 15..17 {
            for x in 15..17 {
                let idx = (y * w + x) * 4;
                data[idx] = 0;
                data[idx + 1] = 255;
                data[idx + 2] = 0;
                data[idx + 3] = 255;
            }
        }
        let mut processor = CvProcessor::new(vec![Watcher {
            id: "green_dot".to_string(),
            roi: Rect { x: 10, y: 10, width: 2, height: 2 },
            task: WatcherTask::ColorCheck { expected_rgba: [0, 255, 0, 255], tolerance: 10 },
        }]);
        let buffer = DisplayBuffer::new(
            data,
            w,
            h,
            DrmFourcc::Argb8888,
            Some(Rect { x: 0, y: 0, width: w as u32, height: h as u32 }),
            0,
        );
        let results = processor.process(&buffer).unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_matched);
        assert_eq!(results[0].metadata["search_mode"], "true");
    }

    #[test]
    fn test_corner_detection_square() {
        let w = 20;
        let h = 20;
        let mut data = vec![0u8; w * h * 4];
        for y in 5..15 {
            for x in 5..15 {
                let idx = (y * w + x) * 4;
                data[idx] = 255;
                data[idx + 1] = 255;
                data[idx + 2] = 255;
                data[idx + 3] = 255;
            }
        }
        let watcher = Watcher {
            id: "test".to_string(),
            roi: Rect { x: 0, y: 0, width: w as u32, height: h as u32 },
            task: WatcherTask::CornerDetection {
                k_factor: 0.04,
                threshold: 10000.0,
                min_corners: 4,
            },
        };
        let mut gray = Vec::new();
        CvProcessor::to_grayscale(&data, w, h, DrmFourcc::Argb8888, &mut gray);
        let mut ixx = Vec::new();
        let mut iyy = Vec::new();
        let mut ixy = Vec::new();
        let mut corner_r = Vec::new();
        let res = CvProcessor::perform_corner_detection(
            &watcher.id,
            &gray,
            w,
            h,
            (0.04, 10000.0, 4),
            &mut ixx,
            &mut iyy,
            &mut ixy,
            &mut corner_r,
        );
        assert!(res.is_matched);
        assert_eq!(res.metadata["corner_count"], "4");
    }
}
