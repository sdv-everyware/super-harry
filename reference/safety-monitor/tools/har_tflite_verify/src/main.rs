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

//! Target-side verification tool for TFLite telltale detection.

use anyhow::{Context, Result};
use clap::Parser;
use drm::buffer::DrmFourcc;
use har_screencap::{Rect, Screencapper};
use image::{Rgba, RgbaImage};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use tflite_wrapper_rust::TfliteWrapper;
use zerocopy::IntoBytes;

/// Default path for telltale artifacts on the device.
pub const ARTIFACTS_PATH: &str =
    "/data/vendor/com.google.display_safety.har/assets/common/artifacts/display-1/";

#[derive(Deserialize, Debug)]
struct StaticUiElement {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    name: String,
}

#[derive(Deserialize, Debug)]
struct DataJson {
    static_ui_elements: Vec<StaticUiElement>,
}

struct InferenceInput {
    input_floats: Vec<f32>,
    rgba_image: Option<RgbaImage>,
    plane_id: u32,
    width: usize,
    height: usize,
}

#[derive(Parser, Debug)]
#[clap(name = "har_tflite_verify", about = "Verify TFLite detection on target")]
struct Args {
    /// Name of the telltale to verify (e.g., "telltale/abs")
    #[clap(short, long)]
    telltale: String,

    /// Path to data.json
    #[clap(long, default_value = format!("{}/data.json", ARTIFACTS_PATH))]
    data_json: PathBuf,

    /// Path to the .tflite models directory
    #[clap(long, default_value = ARTIFACTS_PATH)]
    models_dir: PathBuf,

    /// Where to save the captured ROI as a PNG
    #[clap(short, long)]
    output: Option<PathBuf>,

    /// Optional path to a static mock image (full screen) to use instead of DRM capture
    #[clap(long)]
    mock_image: Option<PathBuf>,

    /// DRM device path
    #[clap(short, long, default_value = "/dev/dri/card0")]
    device: PathBuf,

    /// Swap Red and Blue channels
    #[clap(long)]
    swap_rb: bool,
}

#[allow(unused_assignments)]
fn main() -> Result<()> {
    let args = Args::parse();

    eprintln!("DEBUG: TfliteWrapper created at start of main.");
    let wrapper = TfliteWrapper::new();

    // Default to false to avoid the swap the user is seeing.
    let is_bgra = args.swap_rb;

    let mut screencapper: Option<Screencapper> = None;
    let mut captures = Vec::new();

    eprintln!("Running as UID: {}, GID: {}", nix::unistd::getuid(), nix::unistd::getgid());

    // 1. Load data.json
    let data_json_content = fs::read_to_string(&args.data_json)
        .with_context(|| format!("Failed to read {:?}", args.data_json))?;
    let data_json: DataJson =
        serde_json::from_str(&data_json_content).with_context(|| "Failed to parse data.json")?;

    // 2. Find the element
    let element = data_json
        .static_ui_elements
        .iter()
        .find(|e| e.name == args.telltale)
        .context(format!("Telltale '{}' not found in data.json", args.telltale))?;

    eprintln!(
        "Telltale: {} at ({}, {}) size {}x{}",
        element.name, element.x, element.y, element.width, element.height
    );

    // TFLite expects a 10px margin
    let margin = 10;
    let roi = Rect {
        x: element.x.saturating_sub(margin),
        y: element.y.saturating_sub(margin),
        width: element.width + 2 * margin,
        height: element.height + 2 * margin,
    };

    eprintln!("Capturing ROI: {:?}", roi);

    let mut inputs_to_process: Vec<InferenceInput> = Vec::new();

    if let Some(mock_path) = args.mock_image.as_ref() {
        eprintln!("Using static mock image from {:?}", mock_path);
        let img = image::open(mock_path)
            .with_context(|| format!("Failed to open mock image: {:?}", mock_path))?
            .into_rgba8();

        let cropped =
            image::imageops::crop_imm(&img, roi.x, roi.y, roi.width, roi.height).to_image();

        let mut input_floats = Vec::with_capacity(roi.width as usize * roi.height as usize * 4);
        for pixel in cropped.pixels() {
            if is_bgra {
                input_floats.push(pixel[2] as f32 / 255.0); // R
                input_floats.push(pixel[1] as f32 / 255.0); // G
                input_floats.push(pixel[0] as f32 / 255.0); // B
                input_floats.push(pixel[3] as f32 / 255.0); // A
            } else {
                input_floats.push(pixel[0] as f32 / 255.0);
                input_floats.push(pixel[1] as f32 / 255.0);
                input_floats.push(pixel[2] as f32 / 255.0);
                input_floats.push(pixel[3] as f32 / 255.0);
            }
        }

        let mut sums = [0.0f32; 4];
        for chunk in input_floats.chunks(4) {
            sums[0] += chunk[0];
            sums[1] += chunk[1];
            sums[2] += chunk[2];
            sums[3] += chunk[3];
        }
        let pixel_count = (roi.width * roi.height) as f32;
        let means = [
            sums[0] / pixel_count,
            sums[1] / pixel_count,
            sums[2] / pixel_count,
            sums[3] / pixel_count,
        ];
        eprintln!(
            "  Mean R: {:.4}, G: {:.4}, B: {:.4}, A: {:.4}",
            means[0], means[1], means[2], means[3]
        );

        inputs_to_process.push(InferenceInput {
            input_floats,
            rgba_image: Some(cropped),
            plane_id: 0,
            width: roi.width as usize,
            height: roi.height as usize,
        });
    } else {
        // 3. Initialize Screencapper
        screencapper =
            Some(Screencapper::new(&args.device).context("Failed to initialize screencapper")?);

        // 4. Capture ROI
        captures = screencapper
            .as_ref()
            .unwrap()
            .capture_buffers_roi(&[roi])
            .context("Failed to capture screen ROI")?;

        if captures.is_empty() {
            anyhow::bail!("No buffers captured for the specified ROI.");
        }

        eprintln!("Found {} active buffers.", captures.len());

        for (idx, buffer) in captures.iter().enumerate() {
            let data = buffer.data();
            let width = buffer.width();
            let height = buffer.height();
            let pixel_format = buffer.pixel_format();
            let plane_id = buffer.plane_id();

            if plane_id != 31 {
                eprintln!("Warning: Observed Plane ID {}, which is not Plane 31!", plane_id);
            }

            eprintln!("--- Processing Plane {} (Buffer {}) ---", plane_id, idx);
            eprintln!("  ROI Size: {}x{}", width, height);
            eprintln!("  Format: {:?}", pixel_format);
            eprintln!("  Buffer start hex (16 bytes): {:02x?}", &data[0..16usize.min(data.len())]);

            let is_roi_zero = data.iter().all(|&b| b == 0);
            if is_roi_zero {
                eprintln!("  Warning: ROI for plane {} is all ZEROS!", plane_id);
                eprintln!("  First 16 bytes: {:02x?}", &data[0..16usize.min(data.len())]);
            }

            if width != roi.width as usize || height != roi.height as usize {
                eprintln!(
                    "  Warning: Captured dimensions differ from requested ROI ({}x{})",
                    roi.width, roi.height
                );
            }

            // Obtain input_floats directly from data, matching telltale_monitoring.rs
            let mut input_floats = Vec::with_capacity(width * height * 4);
            let is_xrgb = matches!(pixel_format, DrmFourcc::Xrgb8888);

            if is_bgra {
                for chunk in data.chunks(4) {
                    // TFLite model expects RGBA
                    input_floats.push(chunk[2] as f32 / 255.0); // R
                    input_floats.push(chunk[1] as f32 / 255.0); // G
                    input_floats.push(chunk[0] as f32 / 255.0); // B
                    if is_xrgb {
                        input_floats.push(1.0);
                    } else {
                        input_floats.push(chunk[3] as f32 / 255.0);
                    }
                }
            } else {
                for &pixel in data.iter() {
                    input_floats.push(pixel as f32 / 255.0);
                }
            }

            let mut sums = [0.0f32; 4];
            for chunk in input_floats.chunks(4) {
                sums[0] += chunk[0];
                sums[1] += chunk[1];
                sums[2] += chunk[2];
                sums[3] += chunk[3];
            }
            let pixel_count = (width * height) as f32;
            let means = [
                sums[0] / pixel_count,
                sums[1] / pixel_count,
                sums[2] / pixel_count,
                sums[3] / pixel_count,
            ];
            eprintln!(
                "  Mean R: {:.4}, G: {:.4}, B: {:.4}, A: {:.4}",
                means[0], means[1], means[2], means[3]
            );

            let rgba_image = if args.output.is_some() {
                let mut img = RgbaImage::new(width as u32, height as u32);
                for (i, chunk) in input_floats.chunks(4).enumerate() {
                    let x = (i % width) as u32;
                    let y = (i / width) as u32;
                    img.put_pixel(
                        x,
                        y,
                        Rgba([
                            (chunk[0] * 255.0) as u8,
                            (chunk[1] * 255.0) as u8,
                            (chunk[2] * 255.0) as u8,
                            (chunk[3] * 255.0) as u8,
                        ]),
                    );
                }
                Some(img)
            } else {
                None
            };

            inputs_to_process.push(InferenceInput {
                input_floats,
                rgba_image,
                plane_id,
                width,
                height,
            });
        }
    }

    eprintln!("DEBUG: Finished capture loop. captures.len() = {}", captures.len());

    for input in inputs_to_process {
        let width = input.width;
        let height = input.height;
        let plane_id = input.plane_id;

        if let Some(image) = input.rgba_image {
            if let Some(output_path) = args.output.as_ref() {
                let stem = output_path.file_stem().unwrap().to_string_lossy();
                let ext = output_path.extension().unwrap().to_string_lossy();
                let plane_output =
                    output_path.with_file_name(format!("{}_plane_{}.{}", stem, plane_id, ext));

                image
                    .save(&plane_output)
                    .with_context(|| format!("Failed to save image to {:?}", plane_output))?;
                eprintln!("  Saved captured ROI to {:?}", plane_output);
            }
        }

        // 6. Run TFLite Inference
        let model_path = args.models_dir.join(&element.name).with_extension("tflite");

        eprintln!("DEBUG: Starting TFLite inference loop for plane {}", plane_id);
        eprintln!("  Loading model from {:?}...", model_path);
        if !wrapper.load_model(&model_path, tflite_wrapper_rust::TfliteDelegate::Cpu) {
            eprintln!("  Error: Failed to load model from {:?}", model_path);
            continue;
        }
        eprintln!("  Model loaded successfully.");

        wrapper.resize_input(0, width as i32, height as i32, 4);

        let input_bytes = input.input_floats.as_bytes();

        if !wrapper.copy_input(0, input_bytes) {
            eprintln!("  Error: Failed to copy input data to TFLite interpreter");
            continue;
        }

        if !wrapper.invoke() {
            eprintln!("  Error: TFLite invocation failed");
            continue;
        }

        let score = wrapper.get_output_value(0);
        eprintln!("  Detection Result for {} on plane {}:", element.name, plane_id);
        eprintln!("  Score: {:.4}", score);
        eprintln!("  Match: {}", if score > 0.5 { "✅ YES" } else { "❌ NO" });
        eprintln!("-------------------------------------------");
    }

    Ok(())
}
