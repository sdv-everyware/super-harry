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

use har_rendering_parity::runner::{run_test, RenderingParityRunnerArgs};
use har_rendering_parity::tests::TESTS;
use once_cell::sync::Lazy;
use std::fs;
use std::path::PathBuf;

static TEST_SETUP: Lazy<RenderingParityRunnerArgs> = Lazy::new(|| {
    let output_root = std::env::temp_dir();
    let run_id = chrono::Local::now().to_rfc3339();
    let output_dir = output_root.join(format!("rendering-parity-run-{}", run_id));
    fs::create_dir_all(&output_dir).expect("Failed to create output dir");

    // The test binary runs from a different directory than the build script, so the
    // generated path to the design compose assets is incorrect. This is a known issue
    // with the build script, and for now we just patch the path to be correct.
    let design_compose_documents_dir = PathBuf::from(
        env!("CARGO_MANIFEST_DIR").to_string()
            + "/../../../../target/debug/build/har-rendering-parity-bf618f8e4afe98eb/out/design_compose_documents",
    );
    let design_compose_screenshots_dir = PathBuf::from(
        env!("CARGO_MANIFEST_DIR").to_string()
            + "/../../../../target/debug/build/har-rendering-parity-bf618f8e4afe98eb/out/design_compose_screenshots",
    );

    let args = RenderingParityRunnerArgs {
        design_compose_design_docs: design_compose_documents_dir,
        design_compose_screenshots: design_compose_screenshots_dir,
        design_docs_cache: output_dir.join("design_docs"),
        harry_screenshots_out: output_dir.join("harry_screenshots"),
        design_compose_screenshots_out: output_dir.join("design_compose_screenshots"),
        figma_screenshots_out: output_dir.join("figma_screenshots"),
        report_dir: output_dir,
    };
    fs::create_dir_all(&args.design_docs_cache).expect("Failed to create design_docs dir");
    fs::create_dir_all(&args.harry_screenshots_out)
        .expect("Failed to create harry_screenshots dir");
    fs::create_dir_all(&args.design_compose_screenshots_out)
        .expect("Failed to create design_compose_screenshots dir");
    fs::create_dir_all(&args.figma_screenshots_out)
        .expect("Failed to create figma_screenshots dir");
    args
});

macro_rules! generate_parity_test {
    ($test_name:ident, $test_idx:expr) => {
        #[test]
        fn $test_name() {
            // When running multiple parity tests in parallel, the GPU might be too busy to
            // create a headless context at times. Run each test in a simple retry loop to
            // mitigate this.
            let mut retries = 3;
            loop {
                let result = run_test(&TEST_SETUP, &TESTS[$test_idx]);
                if result.is_ok() {
                    return;
                } else {
                    if retries > 0 {
                        retries -= 1;
                    } else {
                        panic!("Test failed to run: {:?}", result);
                    }
                }
            }
        }
    };
}

generate_parity_test!(layout_test_stage, 0);
generate_parity_test!(layout_test_stuff, 1);
generate_parity_test!(layout_test_children, 2);
generate_parity_test!(layout_test_rotations, 3);
generate_parity_test!(layout_test_text, 4);
generate_parity_test!(layout_test_constraints, 5);
generate_parity_test!(layout_test_line, 6);
generate_parity_test!(absolute_layout_alignment_test, 7);
generate_parity_test!(absolute_layout_alignment_autolayout_test, 8);
generate_parity_test!(absolute_layout_alignment_vector_alignment_test, 9);
generate_parity_test!(absolute_layout_alignment_text_alignment_test, 10);
generate_parity_test!(blendmode_tests, 11);
generate_parity_test!(custom_brush_test, 12);
generate_parity_test!(compositing_test, 13);
generate_parity_test!(constraints_test_horizontal, 14);
generate_parity_test!(constraints_test_vertical, 15);
generate_parity_test!(cross_axis_fill, 16);
generate_parity_test!(dials_and_gauges_test, 17);
generate_parity_test!(fancy_fills_test, 18);
generate_parity_test!(fill_container_test, 19);
generate_parity_test!(grid_layout_test, 20);
generate_parity_test!(widget_grid_test, 21);
// TODO: Re-enable when this test no longer fails.
// generate_parity_test!(hello_world_test, 22);
generate_parity_test!(image_update_test_1, 23);
generate_parity_test!(image_update_test_2, 24);
generate_parity_test!(item_spacing_test, 25);
generate_parity_test!(mask_test, 26);
generate_parity_test!(shadows_test, 27);
generate_parity_test!(shadows_test_strokes, 28);
generate_parity_test!(shadows_test_with_opacity, 29);
generate_parity_test!(telltales_test, 30);
generate_parity_test!(text_elide_test, 31);
generate_parity_test!(text_resizing_test, 32);
generate_parity_test!(variable_border_test, 33);
generate_parity_test!(vector_rendering_test, 34);
generate_parity_test!(harry, 35);
generate_parity_test!(clip_content_test, 36);
generate_parity_test!(theming_default, 37);
generate_parity_test!(theming_material_theme_default, 38);
generate_parity_test!(theming_material_theme_dark, 39);
generate_parity_test!(theming_my_theme_light, 40);
generate_parity_test!(theming_my_theme, 41);
generate_parity_test!(har_text_test, 42);
