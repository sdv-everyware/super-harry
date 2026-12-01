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

//! RANSAC (Random Sample Consensus) implementation for robust feature matching.

use rand::prelude::*;
use rand::rng;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;

/// Represents a 2D point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// X coordinate.
    pub x: f32,
    /// Y coordinate.
    pub y: f32,
}

/// A transformation model that can be estimated by RANSAC.
/// In this context, we usually care about Translation (dx, dy).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TranslationModel {
    /// Delta X.
    pub dx: f32,
    /// Delta Y.
    pub dy: f32,
}

impl TranslationModel {
    /// Applies the translation model to a point.
    pub fn apply(&self, p: Point) -> Point {
        Point { x: p.x + self.dx, y: p.y + self.dy }
    }
}

/// An affine transformation model (rotation, scale, translation).
/// x' = a*x + b*y + tx
/// y' = c*x + d*y + ty
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AffineModel {
    /// x' = a*x + ...
    pub a: f32,
    /// x' = ... + b*y + ...
    pub b: f32,
    /// x' = ... + tx
    pub tx: f32,
    /// y' = c*x + ...
    pub c: f32,
    /// y' = ... + d*y + ...
    pub d: f32,
    /// y' = ... + ty
    pub ty: f32,
}

impl AffineModel {
    /// Applies the affine transformation to a point.
    pub fn apply(&self, p: Point) -> Point {
        Point { x: self.a * p.x + self.b * p.y + self.tx, y: self.c * p.x + self.d * p.y + self.ty }
    }

    /// Estimates an affine model from 3 pairs of points.
    /// Returns None if the points are collinear or otherwise unsuitable.
    pub fn from_samples(samples: &[MatchPair]) -> Option<Self> {
        if samples.len() < 3 {
            return None;
        }

        // Solve two 3x3 systems:
        // [ x1 y1 1 ] [ a ]   [ x1' ]
        // [ x2 y2 1 ] [ b ] = [ x2' ]
        // [ x3 y3 1 ] [ tx ]  [ x3' ]
        // And similarly for c, d, ty.

        let m = [
            [samples[0].template.x, samples[0].template.y, 1.0],
            [samples[1].template.x, samples[1].template.y, 1.0],
            [samples[2].template.x, samples[2].template.y, 1.0],
        ];

        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);

        if det.abs() < 1e-6 {
            return None;
        }

        let inv_det = 1.0 / det;

        let solve = |b_vec: [f32; 3]| -> [f32; 3] {
            let x = (b_vec[0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
                - m[0][1] * (b_vec[1] * m[2][2] - m[1][2] * b_vec[2])
                + m[0][2] * (b_vec[1] * m[2][1] - m[1][1] * b_vec[2]))
                * inv_det;
            let y = (m[0][0] * (b_vec[1] * m[2][2] - m[1][2] * b_vec[2])
                - b_vec[0] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                + m[0][2] * (m[1][0] * b_vec[2] - b_vec[1] * m[2][0]))
                * inv_det;
            let z = (m[0][0] * (m[1][1] * b_vec[2] - b_vec[1] * m[2][1])
                - m[0][1] * (m[1][0] * b_vec[2] - b_vec[1] * m[2][0])
                + b_vec[0] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]))
                * inv_det;
            [x, y, z]
        };

        let res_x = solve([samples[0].observed.x, samples[1].observed.x, samples[2].observed.x]);
        let res_y = solve([samples[0].observed.y, samples[1].observed.y, samples[2].observed.y]);

        Some(AffineModel {
            a: res_x[0],
            b: res_x[1],
            tx: res_x[2],
            c: res_y[0],
            d: res_y[1],
            ty: res_y[2],
        })
    }
}

/// A pair of matched points (template_point, observed_point).
#[derive(Debug, Clone, Copy)]
pub struct MatchPair {
    /// Reference point from the template.
    pub template: Point,
    /// Corresponding point observed in the ROI.
    pub observed: Point,
}

/// RANSAC configuration.
#[derive(Debug, Clone)]
pub struct RansacConfig {
    /// Maximum number of iterations to perform.
    pub max_iterations: usize,
    /// Distance threshold for a point to be considered an inlier.
    pub inlier_threshold: f32,
    /// Minimum number of inliers required to accept a model.
    pub min_inliers: usize,
    /// Ratio of inliers (0.0 to 1.0) to exit early.
    pub early_exit_ratio: Option<f32>,
}

/// Result of a RANSAC execution for translation.
#[derive(Debug, Clone)]
pub struct RansacResult {
    /// The estimated transformation model.
    pub model: TranslationModel,
    /// Number of inliers found for this model.
    pub inlier_count: usize,
    /// Total error score (sum of distances) for inliers.
    pub best_score: f32,
}

/// Result of a RANSAC execution for affine transformation.
#[derive(Debug, Clone)]
pub struct RansacAffineResult {
    /// The estimated affine model.
    pub model: AffineModel,
    /// Number of inliers found for this model.
    pub inlier_count: usize,
    /// Total error score (sum of distances) for inliers.
    pub best_score: f32,
}

/// Executes the RANSAC algorithm to find the best translation model.
pub fn estimate_translation(pairs: &[MatchPair], config: &RansacConfig) -> Option<RansacResult> {
    if pairs.is_empty() {
        return None;
    }

    let mut rng = rng();
    let mut best_model = TranslationModel { dx: 0.0, dy: 0.0 };
    let mut max_inliers = 0;
    let mut best_score = f32::MAX;

    for _ in 0..config.max_iterations {
        // 1. Randomly sample one pair to estimate translation
        let sample = pairs.choose(&mut rng)?;
        let model = TranslationModel {
            dx: sample.observed.x - sample.template.x,
            dy: sample.observed.y - sample.template.y,
        };

        // 2. Count inliers and calculate total error
        let mut inlier_count = 0;
        let mut total_error = 0.0;

        for p in pairs {
            let projected = model.apply(p.template);
            let dist_sq =
                (projected.x - p.observed.x).powi(2) + (projected.y - p.observed.y).powi(2);
            let dist = dist_sq.sqrt();

            if dist <= config.inlier_threshold {
                inlier_count += 1;
                total_error += dist;
            }
        }

        // 3. Update best model
        if inlier_count > max_inliers || (inlier_count == max_inliers && total_error < best_score) {
            max_inliers = inlier_count;
            best_model = model;
            best_score = total_error;
        }

        // Early exit if we found a very good model
        let reached_min = max_inliers >= config.min_inliers;
        let is_good_enough = if let Some(ratio) = config.early_exit_ratio {
            max_inliers as f32 / pairs.len() as f32 >= ratio
        } else {
            max_inliers == pairs.len()
        };

        if reached_min && is_good_enough {
            break;
        }
    }

    if max_inliers >= config.min_inliers {
        Some(RansacResult { model: best_model, inlier_count: max_inliers, best_score })
    } else {
        None
    }
}

/// Executes the RANSAC algorithm to find the best affine model.
pub fn estimate_affine(pairs: &[MatchPair], config: &RansacConfig) -> Option<RansacAffineResult> {
    if pairs.len() < 3 {
        return None;
    }

    let mut rng = rng();
    let mut best_model = AffineModel { a: 1.0, b: 0.0, tx: 0.0, c: 0.0, d: 1.0, ty: 0.0 };
    let mut max_inliers = 0;
    let mut best_score = f32::MAX;

    for _ in 0..config.max_iterations {
        // 1. Randomly sample 3 distinct pairs to estimate affine transformation
        let idx1 = rng.random_range(0..pairs.len());
        let mut idx2 = rng.random_range(0..pairs.len());
        while idx2 == idx1 {
            idx2 = rng.random_range(0..pairs.len());
        }
        let mut idx3 = rng.random_range(0..pairs.len());
        while idx3 == idx1 || idx3 == idx2 {
            idx3 = rng.random_range(0..pairs.len());
        }
        let samples = [pairs[idx1], pairs[idx2], pairs[idx3]];

        let model = if let Some(m) = AffineModel::from_samples(&samples) {
            m
        } else {
            continue;
        };

        // 2. Count inliers and calculate total error
        let mut inlier_count = 0;
        let mut total_error = 0.0;

        for p in pairs {
            let projected = model.apply(p.template);
            let dist_sq =
                (projected.x - p.observed.x).powi(2) + (projected.y - p.observed.y).powi(2);
            let dist = dist_sq.sqrt();

            if dist <= config.inlier_threshold {
                inlier_count += 1;
                total_error += dist;
            }
        }

        // 3. Update best model
        if inlier_count > max_inliers || (inlier_count == max_inliers && total_error < best_score) {
            max_inliers = inlier_count;
            best_model = model;
            best_score = total_error;
        }

        // Early exit if we found a very good model
        let reached_min = max_inliers >= config.min_inliers;
        let is_good_enough = if let Some(ratio) = config.early_exit_ratio {
            max_inliers as f32 / pairs.len() as f32 >= ratio
        } else {
            max_inliers == pairs.len()
        };

        if reached_min && is_good_enough {
            break;
        }
    }

    if max_inliers >= config.min_inliers {
        Some(RansacAffineResult { model: best_model, inlier_count: max_inliers, best_score })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ransac_perfect_match() {
        let pairs = vec![
            MatchPair { template: Point { x: 0.0, y: 0.0 }, observed: Point { x: 10.0, y: 5.0 } },
            MatchPair { template: Point { x: 1.0, y: 1.0 }, observed: Point { x: 11.0, y: 6.0 } },
            MatchPair { template: Point { x: 2.0, y: 0.0 }, observed: Point { x: 12.0, y: 5.0 } },
        ];

        let config = RansacConfig {
            max_iterations: 10,
            inlier_threshold: 0.1,
            min_inliers: 2,
            early_exit_ratio: None,
        };

        let result = estimate_translation(&pairs, &config).unwrap();
        assert_eq!(result.inlier_count, 3);
        assert_eq!(result.model.dx, 10.0);
        assert_eq!(result.model.dy, 5.0);
    }

    #[test]
    fn test_ransac_with_outliers() {
        let pairs = vec![
            MatchPair { template: Point { x: 0.0, y: 0.0 }, observed: Point { x: 10.0, y: 5.0 } },
            MatchPair { template: Point { x: 1.0, y: 1.0 }, observed: Point { x: 11.0, y: 6.0 } },
            MatchPair { template: Point { x: 2.0, y: 0.0 }, observed: Point { x: 12.0, y: 5.0 } },
            MatchPair { template: Point { x: 10.0, y: 10.0 }, observed: Point { x: 0.0, y: 0.0 } }, // Outlier
        ];

        let config = RansacConfig {
            max_iterations: 50,
            inlier_threshold: 0.1,
            min_inliers: 3,
            early_exit_ratio: None,
        };

        let result = estimate_translation(&pairs, &config).unwrap();
        assert_eq!(result.inlier_count, 3);
        assert_eq!(result.model.dx, 10.0);
        assert_eq!(result.model.dy, 5.0);
    }

    #[test]
    fn test_ransac_affine_perfect() {
        // Simple 2x scale and 10,20 translation
        // x' = 2*x + 10
        // y' = 2*y + 20
        let pairs = vec![
            MatchPair { template: Point { x: 0.0, y: 0.0 }, observed: Point { x: 10.0, y: 20.0 } },
            MatchPair { template: Point { x: 1.0, y: 0.0 }, observed: Point { x: 12.0, y: 20.0 } },
            MatchPair { template: Point { x: 0.0, y: 1.0 }, observed: Point { x: 10.0, y: 22.0 } },
            MatchPair { template: Point { x: 5.0, y: 5.0 }, observed: Point { x: 20.0, y: 30.0 } },
        ];

        let config = RansacConfig {
            max_iterations: 100,
            inlier_threshold: 0.1,
            min_inliers: 3,
            early_exit_ratio: None,
        };

        let result = estimate_affine(&pairs, &config).expect("Should find a model");
        assert_eq!(result.inlier_count, 4);
        assert!((result.model.a - 2.0).abs() < 1e-4);
        assert!((result.model.d - 2.0).abs() < 1e-4);
        assert!((result.model.tx - 10.0).abs() < 1e-4);
        assert!((result.model.ty - 20.0).abs() < 1e-4);
    }
}
