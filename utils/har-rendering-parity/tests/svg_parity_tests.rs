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

#![cfg(feature = "headless")]

use display_list::DisplayList;
use har_looper_headless::looper::LooperImpl;
use har_platform_api::looper::{DisplayId, Looper, LooperMessage, LooperOptions, ViewDescriptor};
use har_rendering_parity::renderer_setup::RendererManager;
use std::collections::HashMap;
use std::sync::Arc;

const PARITY_THRESHOLD: f64 = 0.98;

fn run_svg_parity_test(
    looper: &mut LooperImpl<RendererManager>,
    test_name: &str,
    svg_str: &str,
    threshold: f64,
) -> Result<(), String> {
    // 1. Render reference using resvg
    let ref_rgba = har_rendering_parity::svg::render_svg_reference_to_rgba(svg_str)?;

    // 2. Render using headless Impeller
    let test_rgba = har_rendering_parity::svg::render_svg_to_rgba(looper, svg_str)?;

    // 3. Compare images using image-compare
    let comparison = har_rendering_parity::svg::comparison_wrapper(&ref_rgba, &test_rgba)?;

    let score = comparison.score;
    println!("Parity score for [{}]: {:.5}", test_name, score);
    if score >= threshold {
        Ok(())
    } else {
        // Save the images to inspect if they fail
        let temp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let ref_path = temp_dir.path().join("ref.png");
        let test_path = temp_dir.path().join("test.png");
        ref_rgba.save(&ref_path).map_err(|e| e.to_string())?;
        test_rgba.save(&test_path).map_err(|e| e.to_string())?;

        let path_kept = temp_dir.keep();
        Err(format!(
            "Parity check failed. Score: {:.5} < {:.3}. \
             Images saved at Ref: {:?}/ref.png, Test: {:?}/test.png",
            score, threshold, path_kept, path_kept
        ))
    }
}

// Global lock used to serialize headless context initialization.
static TEST_MUTEX: once_cell::sync::Lazy<std::sync::Mutex<()>> =
    once_cell::sync::Lazy::new(|| std::sync::Mutex::new(()));

#[test]
fn test_hybrid_compare_identical() {
    let img1 = image::ImageBuffer::from_pixel(100, 100, image::Rgba([255, 0, 0, 255]));
    let img2 = image::ImageBuffer::from_pixel(100, 100, image::Rgba([255, 0, 0, 255]));
    let comparison = har_rendering_parity::svg::comparison_wrapper(&img1, &img2).unwrap();
    assert_eq!(comparison.score, 1.0);
}

#[test]
fn test_hybrid_compare_slightly_different() {
    let img1 = image::ImageBuffer::from_pixel(100, 100, image::Rgba([255, 0, 0, 255]));
    let mut img2 = image::ImageBuffer::from_pixel(100, 100, image::Rgba([255, 0, 0, 255]));
    img2.put_pixel(50, 50, image::Rgba([254, 0, 0, 255]));
    let comparison = har_rendering_parity::svg::comparison_wrapper(&img1, &img2).unwrap();
    println!("Slightly different (1 pixel changed by 1 component) score: {}", comparison.score);
    assert!(comparison.score < 1.0);

    let mut img3 = image::ImageBuffer::from_pixel(100, 100, image::Rgba([255, 0, 0, 255]));
    for y in 40..60 {
        for x in 40..60 {
            img3.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
        }
    }
    let comparison2 = har_rendering_parity::svg::comparison_wrapper(&img1, &img3).unwrap();
    println!("Significantly different score: {}", comparison2.score);
    assert!(comparison2.score < PARITY_THRESHOLD);
}

#[test]
fn test_hybrid_compare_shifted() {
    let mut img1 = image::ImageBuffer::from_pixel(100, 100, image::Rgba([255, 255, 255, 255]));
    for y in 25..75 {
        for x in 25..75 {
            img1.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
        }
    }
    let mut img2 = image::ImageBuffer::from_pixel(100, 100, image::Rgba([255, 255, 255, 255]));
    for y in 25..75 {
        for x in 26..76 {
            img2.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
        }
    }
    let comparison = har_rendering_parity::svg::comparison_wrapper(&img1, &img2).unwrap();
    println!("Shifted by 1 pixel score: {}", comparison.score);
    assert!(comparison.score < 1.0);
}

#[test]
fn test_all_svg_parity_goldens() {
    let _lock = TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

    // Initialize looper once with a large FBO (4096x4096).
    let display_id = DisplayId::new(0);
    let looper_options = LooperOptions {
        display_id: Some(display_id),
        display_params: HashMap::new(),
        width: 4096,
        height: 4096,
        dpi: 160.0f32,
        root_node_id: "root".to_string(),
        take_screenshots: true,
        driverui_health_node_id: String::new(),
    };
    let mut looper =
        LooperImpl::new(looper_options, RendererManager, |_| {}).expect("Failed to create looper");

    let mut failures = Vec::new();

    // 1. Run static SVG parity test cases
    let static_cases = vec![
        (
            "simple_rect",
            std::fs::read_to_string("test_data/svg_tests/t1_shape_star.svg")
                .expect("Failed to read SVG star"),
            PARITY_THRESHOLD,
        ),
        (
            "rect_with_stroke",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <rect x="10" y="10" width="80" height="80" fill="#0000ff" stroke="#00ff00" stroke-width="4" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "evenodd_fill",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <path d="M 10 10 H 90 V 90 H 10 Z M 30 30 H 70 V 70 H 30 Z" fill="#ff0000" fill-rule="evenodd" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "nonzero_fill",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <path d="M 10 10 H 90 V 90 H 10 Z M 30 30 H 70 V 70 H 30 Z" fill="#0000ff" fill-rule="nonzero" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "transform",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <rect x="25" y="25" width="50" height="50" fill="#00ffff" transform="rotate(45 50 50) translate(10 10)" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "negative_coordinates",
            r##"<svg width="100" height="100" viewBox="-50 -50 100 100" xmlns="http://www.w3.org/2000/svg">
                <rect x="-40" y="-40" width="80" height="80" fill="#00ff00" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "zero_stroke_width",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <rect x="10" y="10" width="80" height="80" fill="#ff0000" stroke="#000000" stroke-width="0" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "extremely_small_stroke_width",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <rect x="10" y="10" width="80" height="80" fill="#ff0000" stroke="#000000" stroke-width="0.000001" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "adversarial_zero_dimension_gradient",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
              <defs>
                <linearGradient id="grad1" x1="0%" y1="0%" x2="100%" y2="0%">
                  <stop offset="0%" style="stop-color:rgb(255,255,0);stop-opacity:1" />
                  <stop offset="100%" style="stop-color:rgb(255,0,0);stop-opacity:1" />
                </linearGradient>
              </defs>
              <line x1="10" y1="50" x2="90" y2="50" stroke="url(#grad1)" stroke-width="10" />
            </svg>"##.to_string(),
            0.90, // lower threshold for gradients
        ),
        (
            "adversarial_userspace_zero_dimension_gradient",
            r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
              <defs>
                <linearGradient id="grad2" gradientUnits="userSpaceOnUse" x1="10" y1="50" x2="90" y2="50">
                  <stop offset="0%" style="stop-color:rgb(0,255,255);stop-opacity:1" />
                  <stop offset="100%" style="stop-color:rgb(0,0,255);stop-opacity:1" />
                </linearGradient>
              </defs>
              <line x1="10" y1="50" x2="90" y2="50" stroke="url(#grad2)" stroke-width="10" />
            </svg>"##.to_string(),
            0.90, // lower threshold for gradients
        ),
        (
            "viewbox_scale_up_meet",
            r##"<svg width="200" height="200" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <rect x="10" y="10" width="80" height="80" fill="#ff0000" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "viewbox_aspect_ratio_meet_rect",
            r##"<svg width="300" height="150" viewBox="0 0 100 100"
                 preserveAspectRatio="xMidYMid meet" xmlns="http://www.w3.org/2000/svg">
                <rect x="10" y="10" width="80" height="80" fill="#00ff00" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "viewbox_aspect_ratio_slice_rect",
            r##"<svg width="150" height="300" viewBox="0 0 100 100"
                 preserveAspectRatio="xMidYMid slice" xmlns="http://www.w3.org/2000/svg">
                <rect x="10" y="10" width="80" height="80" fill="#0000ff" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
        (
            "viewbox_aspect_ratio_none",
            r##"<svg width="200" height="100" viewBox="0 0 100 100"
                 preserveAspectRatio="none" xmlns="http://www.w3.org/2000/svg">
                <rect x="10" y="10" width="80" height="80" fill="#ffff00" />
            </svg>"##.to_string(),
            PARITY_THRESHOLD,
        ),
    ];

    for (name, svg, threshold) in static_cases {
        println!("Running SVG parity test: {} ...", name);
        let mut retries = 3;
        loop {
            match run_svg_parity_test(&mut looper, name, &svg, threshold) {
                Ok(()) => break,
                Err(e) => {
                    if retries > 0 {
                        retries -= 1;
                    } else {
                        failures.push((name.to_string(), e));
                        break;
                    }
                }
            }
        }
    }

    // 2. Run empty path test
    let svg_empty_path = r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
        <path d="" fill="#ff0000" />
    </svg>"##;
    if let Err(e) = har_rendering_parity::svg::render_svg_to_rgba(&mut looper, svg_empty_path) {
        failures
            .push(("empty_path".to_string(), format!("Expected OK but rendering failed: {:?}", e)));
    }

    // 3. Run empirical solid opacity test
    let get_alpha =
        |looper: &mut LooperImpl<RendererManager>, opacity: f32| -> Result<u8, String> {
            let svg_str = format!(
                r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
                <rect x="0" y="0" width="100" height="100" fill="#ff0000" fill-opacity="{}" />
            </svg>"##,
                opacity
            );
            let img = har_rendering_parity::svg::render_svg_to_rgba(looper, &svg_str)?;
            let pixel = img.get_pixel(50, 50);
            Ok(pixel.0[3])
        };

    match (get_alpha(&mut looper, 1.0), get_alpha(&mut looper, 0.5), get_alpha(&mut looper, 0.0)) {
        (Ok(a_100), Ok(a_50), Ok(a_0)) => {
            println!("Empirical Opacity Alphas: 1.0 -> {}, 0.5 -> {}, 0.0 -> {}", a_100, a_50, a_0);
            if a_100 <= 250 {
                failures.push((
                    "empirical_solid_opacity_1.0".to_string(),
                    format!("Alpha must be near 255, got {}", a_100),
                ));
            }
            if !(110..=145).contains(&a_50) {
                failures.push((
                    "empirical_solid_opacity_0.5".to_string(),
                    format!("Alpha must be near 128, got {}", a_50),
                ));
            }
            if a_0 != 0 {
                failures.push((
                    "empirical_solid_opacity_0.0".to_string(),
                    format!("Alpha must be 0, got {}", a_0),
                ));
            }
        }
        (e1, e2, e3) => {
            failures.push((
                "empirical_solid_opacity_run".to_string(),
                format!("Failed to run opacity tests: {:?}, {:?}, {:?}", e1, e2, e3),
            ));
        }
    }

    // 4. Run empirical EGL clearing test
    let svg_red = r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
        <rect x="0" y="0" width="100" height="100" fill="#ff0000" />
    </svg>"##;
    let svg_trans = r##"<svg width="100" height="100" viewBox="0 0 100 100"
                 xmlns="http://www.w3.org/2000/svg">
        <rect x="0" y="0" width="100" height="100" fill="#0000ff" fill-opacity="0.0" />
    </svg>"##;

    let mut run_egl_clearing = || -> Result<(), String> {
        let img_red = har_rendering_parity::svg::render_svg_to_rgba(&mut looper, svg_red)?;
        let pixel_red = img_red.get_pixel(50, 50);
        if pixel_red.0[0] != 255 || pixel_red.0[3] != 255 {
            return Err(format!("First render should be red, got: {:?}", pixel_red.0));
        }

        let img_trans = har_rendering_parity::svg::render_svg_to_rgba(&mut looper, svg_trans)?;
        let pixel_trans = img_trans.get_pixel(50, 50);
        println!(
            "Empirical EGL Clear Pixel: r={}, g={}, b={}, a={}",
            pixel_trans.0[0], pixel_trans.0[1], pixel_trans.0[2], pixel_trans.0[3]
        );

        if pixel_trans.0[0] != 0 || pixel_trans.0[3] != 0 {
            return Err(format!(
                "Alpha and Red channels must be 0 after clear, got: {:?}",
                pixel_trans.0
            ));
        }
        Ok(())
    };
    if let Err(e) = run_egl_clearing() {
        failures.push(("empirical_egl_clearing".to_string(), e));
    }

    // 5. Run sequential clearing test
    let mut run_sequential_clearing = || -> Result<(), String> {
        // Red solid rect tick
        let opt = resvg::usvg::Options::default();
        let rtree = Box::leak(Box::new(
            resvg::usvg::Tree::from_data(svg_red.as_bytes(), &opt).map_err(|e| e.to_string())?,
        ));

        let mmap1 = har_platform_api::looper::MmappedBump::new(1024 * 1024);
        let token1 = har_platform_api::looper::RenderToken::new(mmap1);
        let view_descriptors1 = token1.with_view_descriptors(|bump| {
            let mut entries1 = Vec::new();
            har_rendering_parity::svg::traverse_node(
                rtree.root(),
                &mut entries1,
                1.0,
                tiny_skia::Transform::default(),
            );
            let mut views = bump.alloc_vec(1).unwrap();
            let mut bump_entries = bump.alloc_vec(entries1.len()).unwrap();
            for entry in entries1 {
                let _ = bump_entries.push(entry);
            }
            let display_list1 = DisplayList::new(bump_entries);
            let _ = views.push(ViewDescriptor {
                display_id,
                display_list: display_list1,
                latency_token: None,
            });
            views
        });

        let dummy_doc =
            Arc::new(dc_bundle::design_compose_definition::DesignComposeDefinition::default());
        let msg1 = LooperMessage::DocumentAndDisplayList(
            dummy_doc.clone(),
            view_descriptors1,
            har_platform_api::looper::ImageKeyMap::new(),
        );

        let tick_output1 = looper.tick(msg1).map_err(|e| e.to_string())?;
        let screenshots1 = tick_output1.screenshots.ok_or("No screenshots from tick 1")?;
        let screenshot1 = screenshots1.first().ok_or("Empty screenshots from tick 1")?;
        if screenshot1.data[0] != 255 || screenshot1.data[3] != 255 {
            return Err(format!("Expected R=255 A=255, got {:?}", &screenshot1.data[0..4]));
        }

        // Clear display
        looper.tick(LooperMessage::Clear(vec![display_id])).map_err(|e| e.to_string())?;

        // Empty display list tick
        let mmap2 = har_platform_api::looper::MmappedBump::new(1024 * 1024);
        let token2 = har_platform_api::looper::RenderToken::new(mmap2);
        let view_descriptors2 = token2.with_view_descriptors(|bump| {
            let mut views = bump.alloc_vec(1).unwrap();
            let bump_entries = bump.alloc_vec(0).unwrap();
            let display_list2 = DisplayList::new(bump_entries);
            let _ = views.push(ViewDescriptor {
                display_id,
                display_list: display_list2,
                latency_token: None,
            });
            views
        });
        let msg2 = LooperMessage::DocumentAndDisplayList(
            dummy_doc,
            view_descriptors2,
            har_platform_api::looper::ImageKeyMap::new(),
        );

        let tick_output2 = looper.tick(msg2).map_err(|e| e.to_string())?;
        let screenshots2 = tick_output2.screenshots.ok_or("No screenshots from tick 2")?;
        let screenshot2 = screenshots2.first().ok_or("Empty screenshots from tick 2")?;

        let has_red = screenshot2.data.iter().step_by(4).any(|&r| r > 0);
        let has_alpha = screenshot2.data.iter().skip(3).step_by(4).any(|&a| a > 0);
        if has_red || has_alpha {
            return Err(format!("Clearing failed: has_red={}, has_alpha={}", has_red, has_alpha));
        }
        Ok(())
    };
    if let Err(e) = run_sequential_clearing() {
        failures.push(("sequential_clearing".to_string(), e));
    }

    // 6. Run invalid malformed SVGs
    let mut run_invalid_handling = || -> Result<(), String> {
        let svg_empty = "";
        if har_rendering_parity::svg::render_svg_to_rgba(&mut looper, svg_empty).is_ok() {
            return Err("Empty SVG should fail".to_string());
        }
        let svg_malformed = "this is not valid xml syntax <invalid>";
        if har_rendering_parity::svg::render_svg_to_rgba(&mut looper, svg_malformed).is_ok() {
            return Err("Malformed SVG should fail".to_string());
        }
        let svg_zero_size = r##"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0"><rect width="10" height="10" fill="red"/></svg>"##;
        if har_rendering_parity::svg::render_svg_to_rgba(&mut looper, svg_zero_size).is_ok() {
            return Err("Zero size SVG should fail".to_string());
        }
        let svg_no_elements =
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"></svg>"##;
        har_rendering_parity::svg::render_svg_to_rgba(&mut looper, svg_no_elements)?;
        Ok(())
    };
    if let Err(e) = run_invalid_handling() {
        failures.push(("invalid_handling".to_string(), e));
    }

    // 7. Run dynamic SVGs from folder
    let run_dynamic_svgs = |looper: &mut LooperImpl<RendererManager>| -> Result<(), String> {
        let test_dir = std::path::Path::new("test_data/svg_tests");
        if !test_dir.exists() {
            println!("svg_tests directory does not exist yet. Skipping dynamic tests.");
            return Ok(());
        }

        let entries = std::fs::read_dir(test_dir).map_err(|e| e.to_string())?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().map(|s| s == "svg").unwrap_or(false) {
                let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
                if file_name.starts_with("t5_") {
                    continue;
                }
                let is_invalid =
                    file_name.contains("t2_invalid_") || file_name.contains("t2_bounds_empty_");
                let svg_content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;

                if is_invalid {
                    let res = har_rendering_parity::svg::render_svg_to_rgba(looper, &svg_content);
                    if res.is_ok() {
                        return Err(format!("Expected invalid SVG to fail: {}", file_name));
                    }
                    continue;
                }

                let threshold = har_rendering_parity::svg::get_threshold_for_test(&file_name);
                let mut retries = 3;
                loop {
                    match run_svg_parity_test(looper, &file_name, &svg_content, threshold) {
                        Ok(()) => break,
                        Err(e) => {
                            if retries > 0 {
                                retries -= 1;
                            } else {
                                return Err(format!("Dynamic test {} failed: {}", file_name, e));
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    };
    if let Err(e) = run_dynamic_svgs(&mut looper) {
        failures.push(("dynamic_svgs".to_string(), e));
    }

    // SAFETY: To bypass Nvidia OpenGL driver crash on context destruction.
    std::mem::forget(looper);

    if !failures.is_empty() {
        let mut error_msg = format!("{} SVG parity tests failed:\n", failures.len());
        for (name, err) in failures {
            error_msg.push_str(&format!("  - {}: {}\n", name, err));
        }
        panic!("{}", error_msg);
    }
}
