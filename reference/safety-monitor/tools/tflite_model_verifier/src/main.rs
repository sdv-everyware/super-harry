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

//! Verify TFLite models against artifacts.

#![allow(missing_docs)]

use anyhow::{Context, Result};
use clap::Parser;
use image::io::Reader as ImageReader;
use image::{Rgba, RgbaImage};
use std::fs;
use std::path::PathBuf;
use tflite_wrapper_rust::TfliteWrapper;
use zerocopy::IntoBytes;

#[derive(Parser, Debug)]
#[clap(name = "tflite_model_verifier", about = "Verify TFLite models against artifacts")]
struct Args {
    /// Directory containing the .tflite models
    #[clap(short, long)]
    models_dir: PathBuf,

    /// Directory containing the source .png artifacts
    #[clap(short, long)]
    artifacts_dir: PathBuf,

    /// Margin used during training (default: 10)
    #[clap(short, long, default_value_t = 10)]
    margin: u32,
}

fn generate_synthetic_input(artifact: &RgbaImage, margin: u32) -> (Vec<f32>, u32, u32) {
    let art_w = artifact.width();
    let art_h = artifact.height();

    // Input shape is artifact size + 2 * margin
    let target_w = art_w + 2 * margin;
    let target_h = art_h + 2 * margin;

    // Create a random background
    let mut canvas = RgbaImage::new(target_w, target_h);

    // Fill with random noise
    for p in canvas.pixels_mut() {
        let r = rand::random::<u8>();
        let g = rand::random::<u8>();
        let b = rand::random::<u8>();
        *p = Rgba([r, g, b, 255]);
    }

    // Place artifact in the center
    let pad_x = (target_w - art_w) / 2;
    let pad_y = (target_h - art_h) / 2;

    // We overlay the artifact onto the noise using alpha blending
    image::imageops::overlay(&mut canvas, artifact, pad_x.into(), pad_y.into());

    // Normalize to 0.0 - 1.0 floats
    let mut input_floats = Vec::with_capacity((target_w * target_h * 4) as usize);
    for pixel in canvas.pixels() {
        input_floats.push(pixel[0] as f32 / 255.0);
        input_floats.push(pixel[1] as f32 / 255.0);
        input_floats.push(pixel[2] as f32 / 255.0);
        input_floats.push(pixel[3] as f32 / 255.0);
    }

    (input_floats, target_w, target_h)
}

fn main() -> Result<()> {
    let args = Args::parse();

    if !args.models_dir.exists() {
        anyhow::bail!("Models directory does not exist: {:?}", args.models_dir);
    }
    if !args.artifacts_dir.exists() {
        anyhow::bail!("Artifacts directory does not exist: {:?}", args.artifacts_dir);
    }

    let mut success_count = 0;
    let mut fail_count = 0;

    println!(
        "Verifying models in {:?} against artifacts in {:?}",
        args.models_dir, args.artifacts_dir
    );

    // Collect all artifact paths first
    let mut artifacts = std::collections::HashMap::new();
    for entry in fs::read_dir(&args.artifacts_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("png") {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                artifacts.insert(stem.to_string(), path);
            }
        }
    }

    if artifacts.is_empty() {
        anyhow::bail!("No artifacts found in {:?}", args.artifacts_dir);
    }

    // For random selection
    let artifact_keys: Vec<String> = artifacts.keys().cloned().collect();

    for entry in fs::read_dir(&args.models_dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.extension().and_then(|s| s.to_str()) == Some("tflite") {
            let stem =
                path.file_stem().context("No file stem")?.to_str().context("Invalid UTF-8")?;

            let artifact_path = match artifacts.get(stem) {
                Some(p) => p,
                None => {
                    println!("⚠️  Skipping {}: No corresponding artifact found", stem);
                    continue;
                }
            };

            println!("Testing model: {}", stem);

            // Load model wrapper once
            let wrapper = TfliteWrapper::new();

            if !wrapper.load_model(&path, tflite_wrapper_rust::TfliteDelegate::Cpu) {
                println!("❌ Failed to load model for {}", stem);
                fail_count += 1;
                continue;
            }

            // --- Positive Test ---
            let img = ImageReader::open(artifact_path)?.decode()?.to_rgba8();
            let (input_data, w, h) = generate_synthetic_input(&img, args.margin);

            wrapper.resize_input(0, w as i32, h as i32, 4);

            let input_slice = input_data.as_bytes();

            if !wrapper.copy_input(0, input_slice) {
                println!("❌ Failed to copy input for {} (Positive)", stem);
                fail_count += 1;
                continue;
            }

            if !wrapper.invoke() {
                println!("❌ Failed to invoke model for {} (Positive)", stem);
                fail_count += 1;
                continue;
            }

            let score = wrapper.get_output_value(0);

            if score > 0.5 {
                println!(
                    "   [Positive] Match: {} vs {} -> Score: {:.4} ✅ PASSED",
                    stem, stem, score
                );
                success_count += 1;
            } else {
                println!(
                    "   [Positive] Match: {} vs {} -> Score: {:.4} ❌ FAILED (Expected > 0.5)",
                    stem, stem, score
                );
                fail_count += 1;
            }

            // --- Negative Test ---
            if artifact_keys.len() > 1 {
                // Pick a random artifact that is NOT the current stem
                let mut attempts = 0;
                let mut other_stem = stem;
                while other_stem == stem && attempts < 100 {
                    let idx = rand::random::<u32>() as usize % artifact_keys.len();
                    other_stem = &artifact_keys[idx];
                    attempts += 1;
                }

                if other_stem != stem {
                    let other_path = &artifacts[other_stem];
                    let other_img = ImageReader::open(other_path)?.decode()?.to_rgba8();
                    let (neg_input_data, neg_w, neg_h) =
                        generate_synthetic_input(&other_img, args.margin);

                    // Resize if dimensions changed (they might if artifacts differ in size)
                    wrapper.resize_input(0, neg_w as i32, neg_h as i32, 4);

                    let neg_input_slice = neg_input_data.as_bytes();

                    if !wrapper.copy_input(0, neg_input_slice) {
                        println!("❌ Failed to copy input for {} (Negative)", stem);
                        fail_count += 1;
                        continue;
                    }

                    if !wrapper.invoke() {
                        println!("❌ Failed to invoke model for {} (Negative)", stem);
                        fail_count += 1;
                        continue;
                    }

                    let neg_score = wrapper.get_output_value(0);
                    if neg_score <= 0.5 {
                        println!(
                            "   [Negative] Mismatch: {} vs {} -> Score: {:.4} ✅ PASSED",
                            stem, other_stem, neg_score
                        );
                        success_count += 1;
                    } else {
                        println!(
                            "   [Negative] Mismatch: {} vs {} -> Score: {:.4} ❌ FAILED (Expected <= 0.5)",
                            stem, other_stem, neg_score
                        );
                        fail_count += 1;
                    }
                }
            }
        }
    }

    println!("---------------------------------------------------");
    println!("Verification Complete.");
    println!("Passed: {}", success_count);
    println!("Failed: {}", fail_count);

    if fail_count > 0 {
        std::process::exit(1);
    }

    Ok(())
}
