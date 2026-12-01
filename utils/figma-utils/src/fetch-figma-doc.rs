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

//! This is a tool to fetch a Figma document and store it in a serialized file.

use clap::Parser;

use dc_bundle::definition_file::{load_design_def, save_design_def};
use dc_figma_import::tools::fetch::fetch;
use dc_figma_import::tools::fetch::Args;
use ktx_utils::is_ktx2;

#[derive(Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct FetchArgs {
    #[clap(flatten)]
    fetch_args: Args,

    /// Precondition images by premultiplying alpha and encoding to KTX2.
    #[clap(long)]
    precondition_images: bool,
}

/// Thin wrapper for the fetch tool defined by design compose.
/// Fetches a DC Design doc, and stores it in a file.
/// https://github.com/google/automotive-design-compose/blob/f2c05ab419161dc3a592c2cd18c9818e10cb0044/crates/dc_figma_import/src/tools/fetch.rs
fn main() {
    let args = FetchArgs::parse();
    let doc_path = args.fetch_args.output.clone();

    if let Err(e) = fetch(args.fetch_args) {
        eprintln!("Fetch failed: {:?}", e);
        std::process::exit(1);
    }

    // Load the serialized doc using dc_bundle.
    let (mut doc_header, mut doc) = match load_design_def(&doc_path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Failed to load document {}: {:?}", doc_path.display(), e);
            std::process::exit(1);
        }
    };

    // Set the header ID to the file name, so it matches logical names
    if let Some(file_name) = doc_path.file_name() {
        if let Some(file_name_str) = file_name.to_str() {
            doc_header.id = file_name_str.to_string();
        }
    }

    if args.precondition_images {
        // Iterate over all stored images.
        for (key, image_data) in doc.images.iter_mut() {
            println!("Processing image key: {}", key);

            // Skip if already KTX2
            if is_ktx2(image_data) {
                println!("Skipping already KTX2 image: {}", key);
                continue;
            }

            // Load the image and premultiply the alpha channel.
            let img = match image::load_from_memory(image_data) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("Failed to decode image {}: {:?}", key, e);
                    continue;
                }
            };
            let mut rgba = img.to_rgba8();

            // Premultiply the image's alpha channel into the color channels.
            for pixel in rgba.pixels_mut() {
                let alpha = pixel[3] as f32 / 255.0;
                pixel[0] = (pixel[0] as f32 * alpha) as u8;
                pixel[1] = (pixel[1] as f32 * alpha) as u8;
                pixel[2] = (pixel[2] as f32 * alpha) as u8;
            }
            let width = rgba.width();
            let height = rgba.height();
            let raw_rgba = rgba.into_raw();

            let encode_params = ktx_utils::EncodeParams::new_rgba8(
                width, height, true, // sRGB format
                true, // premultiplied alpha
            );

            // Create the array of mipmaps, containing only a single MIP level with
            // the image data.
            let levels: [&[u8]; 1] = [&raw_rgba];

            // Encode the KTX2 file.
            if let Ok(ktx2_data) = ktx_utils::encode(&encode_params, &levels) {
                *image_data = ktx2_data;
            } else {
                println!("Failed to encode image with key {}", key);
            }
        }
    } else {
        println!("Skipping image preconditioning.");
    }

    // Save the doc back to the serialized file using dc_bundle.
    match save_design_def(&doc_path, &doc_header, &doc) {
        Ok(_) => {
            println!("Successfully saved modified document to: {}", doc_path.display());
        }
        Err(e) => {
            eprintln!("Failed to save document {}: {:?}", doc_path.display(), e);
            std::process::exit(1);
        }
    }
}
