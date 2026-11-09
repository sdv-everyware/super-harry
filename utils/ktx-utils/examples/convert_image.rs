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

//! Example of converting an image to KTX2 format.

use image::DynamicImage;
use ktx_utils::{encode, EncodeParams};
use std::{env, fs};

fn premultiply_alpha(image: &mut DynamicImage) {
    if let Some(rgba_image) = image.as_mut_rgba8() {
        for pixel in rgba_image.pixels_mut() {
            let alpha = pixel[3] as f32 / 255.0;
            pixel[0] = (pixel[0] as f32 * alpha).round() as u8;
            pixel[1] = (pixel[1] as f32 * alpha).round() as u8;
            pixel[2] = (pixel[2] as f32 * alpha).round() as u8;
        }
    }
    // TODO: Handle other image types if necessary
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let mut premultiply = false;
    let mut input_path: Option<String> = None;
    let mut output_path: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--premultiply" => premultiply = true,
            "-o" => {
                i += 1;
                if i < args.len() {
                    output_path = Some(args[i].clone());
                } else {
                    eprintln!("Missing output path after -o");
                    return Ok(());
                }
            }
            _ => {
                if input_path.is_none() {
                    input_path = Some(args[i].clone());
                } else if output_path.is_none() {
                    output_path = Some(args[i].clone());
                } else {
                    eprintln!("Too many arguments");
                    return Ok(());
                }
            }
        }
        i += 1;
    }

    if input_path.is_none() || output_path.is_none() {
        eprintln!(
            "Usage: cargo run --example convert_image -- <input> <output> \
            [-o <output>] [--premultiply]"
        );
        return Ok(());
    }

    let input_path = input_path.unwrap();
    let output_path = output_path.unwrap();

    println!("Loading image from: {}", input_path);
    let mut img = image::open(&input_path)?;

    if premultiply {
        println!("Premultiplying alpha...");
        premultiply_alpha(&mut img);
    }

    let rgba_image = img.into_rgba8();
    let width = rgba_image.width();
    let height = rgba_image.height();
    let raw_data = rgba_image.into_raw();

    println!("Encoding to KTX2: {}", output_path);
    let params = EncodeParams::new_rgba8(width, height, true, premultiply); // Assuming sRGB for now

    match encode(&params, &[&raw_data]) {
        Ok(ktx_data) => {
            fs::write(&output_path, ktx_data)?;
            println!("Successfully wrote KTX2 file to {}", output_path);
        }
        Err(e) => {
            eprintln!("Error encoding KTX2 file: {}", e);
        }
    }

    Ok(())
}
