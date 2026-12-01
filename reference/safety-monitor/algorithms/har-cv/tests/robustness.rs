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

use har_correlation_filter_algorithm::CorrelationFilterMatch;
use har_cv::{CvProcessor, Watcher, WatcherTask};
use har_screencap::{DisplayBuffer, DrmFourcc, Rect};
use image::imageops;
use std::path::PathBuf;

fn get_test_data_dir() -> Option<PathBuf> {
    let dirs = [
        "test_data",
        "packages/services/display_safety/reference/safety-monitor/algorithms/har-cv/test_data",
    ];
    for d in dirs {
        let p = PathBuf::from(d);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

#[test]
fn test_robustness_3d_background_corners() {
    let actual_dir = match get_test_data_dir() {
        Some(d) => d,
        None => return,
    };

    let bg_path = actual_dir.join("bg_3d_cockpit.png");
    let mut composite = image::open(&bg_path).expect("Failed to load bg").to_rgba8();

    let template_path = actual_dir.join("abs.png");
    let template = image::open(&template_path).expect("Failed to load template").to_rgba8();

    // Layer telltale at 40% opacity
    let mut faded_template = template.clone();
    for pixel in faded_template.pixels_mut() {
        pixel[3] = (pixel[3] as f32 * 0.4) as u8;
    }

    let x = 100;
    let y = 100;
    imageops::overlay(&mut composite, &faded_template, x as i64, y as i64);

    let (width, height) = composite.dimensions();
    let buffer = DisplayBuffer::new(
        composite.into_raw(),
        width as usize,
        height as usize,
        DrmFourcc::Argb8888,
        Some(Rect { x: 0, y: 0, width, height }),
        0,
    );

    let watcher = Watcher {
        id: "telltale/abs_corners".to_string(),
        roi: Rect { x, y, width: template.width(), height: template.height() },
        task: WatcherTask::CornerDetection { k_factor: 0.04, threshold: 1000.0, min_corners: 4 },
    };

    let mut processor = CvProcessor::new(vec![watcher]);
    let results = processor.process(&buffer).expect("Process failed");

    assert!(!results.is_empty(), "Results vector is empty for Corners test");
    assert!(
        results[0].is_matched,
        "Failed to detect 40% faded ABS with Corners. Metadata: {:?}",
        results[0].metadata
    );
}

#[test]
fn test_robustness_3d_background_correlation() {
    let actual_dir = match get_test_data_dir() {
        Some(d) => d,
        None => return,
    };

    let bg_path = actual_dir.join("bg_3d_cockpit.png");
    let mut composite = image::open(&bg_path).expect("Failed to load bg").to_rgba8();

    let template_path = actual_dir.join("abs.png");
    let template = image::open(&template_path).expect("Failed to load template").to_rgba8();

    // Layer telltale at 40% opacity
    let mut faded_template = template.clone();
    for pixel in faded_template.pixels_mut() {
        pixel[3] = (pixel[3] as f32 * 0.4) as u8;
    }

    let x = 300;
    let y = 200;
    imageops::overlay(&mut composite, &faded_template, x as i64, y as i64);

    let (width, height) = composite.dimensions();
    let buffer = DisplayBuffer::new(
        composite.into_raw(),
        width as usize,
        height as usize,
        DrmFourcc::Argb8888,
        Some(Rect { x: 0, y: 0, width, height }),
        0,
    );

    let watcher = Watcher {
        id: "telltale/abs_corr".to_string(),
        roi: Rect { x, y, width: template.width(), height: template.height() },
        task: WatcherTask::TemplateMatch { template_id: "abs".to_string(), threshold: 0.05 },
    };

    let tw = template.width();
    let th = template.height();

    let filter = CorrelationFilterMatch::new(
        watcher.id.clone(),
        template.into_raw(),
        tw as usize,
        th as usize,
        0.05,
    );

    let mut processor = CvProcessor::new(vec![watcher]);
    processor.add_filter("telltale/abs_corr".to_string(), filter);

    let results = processor.process(&buffer).expect("Process failed");

    assert!(!results.is_empty(), "Results vector is empty for Correlation test");
    assert!(
        results[0].is_matched,
        "Failed to detect faded ABS with Correlation Filter. Metadata: {:?}",
        results[0].metadata
    );
}

#[test]
fn test_robustness_ransac_match() {
    let actual_dir = match get_test_data_dir() {
        Some(d) => d,
        None => return,
    };

    let bg_path = actual_dir.join("bg_3d_cockpit.png");
    let mut composite = image::open(&bg_path).expect("Failed to load bg").to_rgba8();

    let template_path = actual_dir.join("abs.png");
    let template = image::open(&template_path).expect("Failed to load template").to_rgba8();

    let x = 150;
    let y = 150;
    imageops::overlay(&mut composite, &template, x as i64, y as i64);

    let (width, height) = composite.dimensions();
    let buffer = DisplayBuffer::new(
        composite.into_raw(),
        width as usize,
        height as usize,
        DrmFourcc::Argb8888,
        Some(Rect { x: 0, y: 0, width, height }),
        0,
    );

    // Manually define some "feature points" for the template (ABS icon)
    // In a real scenario, these would be pre-calculated or loaded from a file.
    let template_points = vec![
        har_ransac::Point { x: 10.0, y: 10.0 },
        har_ransac::Point { x: 20.0, y: 10.0 },
        har_ransac::Point { x: 10.0, y: 20.0 },
        har_ransac::Point { x: 20.0, y: 20.0 },
        har_ransac::Point { x: 15.0, y: 15.0 },
    ];

    let watcher = Watcher {
        id: "telltale/abs_ransac".to_string(),
        roi: Rect { x, y, width: template.width(), height: template.height() },
        task: WatcherTask::RansacMatch {
            template_id: "abs_points".to_string(),
            template_points: None,
            min_inliers: 4,
            inlier_threshold: 2.0,
            feature_threshold: 50,
            use_affine: false,
        },
    };

    let mut processor = CvProcessor::new(vec![watcher]);
    processor.add_point_set("abs_points".to_string(), template_points);

    let results = processor.process(&buffer).expect("Process failed");

    assert!(!results.is_empty(), "Results vector is empty for RANSAC Translation test");
    assert!(
        results[0].is_matched,
        "Failed to detect ABS with RANSAC. Metadata: {:?}",
        results[0].metadata
    );
}

#[test]
fn test_robustness_ransac_affine_distorted() {
    let actual_dir = match get_test_data_dir() {
        Some(d) => d,
        None => return,
    };

    let bg_path = actual_dir.join("bg_3d_cockpit.png");
    let mut composite = image::open(&bg_path).expect("Failed to load bg").to_rgba8();

    let template_path = actual_dir.join("abs.png");
    let template = image::open(&template_path).expect("Failed to load template").to_rgba8();

    // Distort the telltale: 1.2x scale
    let scaled_w = (template.width() as f32 * 1.2) as u32;
    let scaled_h = (template.height() as f32 * 1.2) as u32;
    let distorted_template = image::imageops::resize(
        &template,
        scaled_w,
        scaled_h,
        image::imageops::FilterType::Lanczos3,
    );

    // Position it
    let x = 200;
    let y = 100;
    image::imageops::overlay(&mut composite, &distorted_template, x as i64, y as i64);

    let (width, height) = composite.dimensions();
    let buffer = DisplayBuffer::new(
        composite.into_raw(),
        width as usize,
        height as usize,
        DrmFourcc::Argb8888,
        Some(Rect { x: 0, y: 0, width, height }),
        0,
    );

    // Template points are defined for the ORIGINAL (unscaled) icon
    let template_points = vec![
        har_ransac::Point { x: 10.0, y: 10.0 },
        har_ransac::Point { x: 20.0, y: 10.0 },
        har_ransac::Point { x: 10.0, y: 20.0 },
        har_ransac::Point { x: 20.0, y: 20.0 },
        har_ransac::Point { x: 15.0, y: 15.0 },
    ];

    let watcher = Watcher {
        id: "telltale/abs_affine".to_string(),
        roi: Rect { x, y, width: scaled_w, height: scaled_h },
        task: WatcherTask::RansacMatch {
            template_id: "abs_points".to_string(),
            template_points: None,
            min_inliers: 4,
            inlier_threshold: 2.0, // Tighten tolerance to avoid bad scale match
            feature_threshold: 50, // Increase threshold to filter out blurred edge noise
            use_affine: true,
        },
    };

    let mut processor = CvProcessor::new(vec![watcher]);
    processor.add_point_set("abs_points".to_string(), template_points);

    let results = processor.process(&buffer).expect("Process failed");

    assert!(!results.is_empty(), "Results vector is empty for Affine test");
    assert!(
        results[0].is_matched,
        "Failed to detect scaled ABS with Affine RANSAC. Metadata: {:?}",
        results[0].metadata
    );

    // Verify scaling factor (a and d should be around 1.2)
    let a: f32 = results[0].metadata["affine_a"].parse().unwrap();
    let d: f32 = results[0].metadata["affine_d"].parse().unwrap();
    assert!((a - 1.2).abs() < 0.3, "Scaling factor A should be ~1.2, got {}", a);
    assert!((d - 1.2).abs() < 0.3, "Scaling factor D should be ~1.2, got {}", d);
}
