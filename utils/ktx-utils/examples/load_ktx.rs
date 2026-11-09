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

//! Example of loading and decoding a KTX2 file.

use ktx_utils::{copy_level_image_data, decode, get_level_image_data};
use std::env;
use std::fs;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: cargo run --example load_ktx -- <path/to/file.ktx2>");
        return;
    }
    let file_path = &args[1];

    match fs::read(file_path) {
        Ok(file_data) => match decode(&file_data) {
            Ok(ktx_info) => {
                println!("Successfully decoded KTX2 file: {}\n{:#?}", file_path, ktx_info);

                // Test get_level_image_data
                match get_level_image_data(&ktx_info, 0, &file_data) {
                    Ok(level0_data) => {
                        println!("Level 0 image data size: {} bytes", level0_data.len());
                        assert_eq!(
                            level0_data.len(),
                            ktx_info.header.levels[0].byte_length as usize
                        );

                        // Test copy_level_image_data
                        let mut target_buffer = vec![0u8; level0_data.len()];
                        match copy_level_image_data(&ktx_info, 0, &file_data, &mut target_buffer) {
                            Ok(copied_size) => {
                                println!("Copied Level 0 data size: {} bytes", copied_size);
                                assert_eq!(copied_size, level0_data.len());
                                assert_eq!(target_buffer, level0_data);
                            }
                            Err(e) => {
                                eprintln!("Error copying level 0 image data: {}", e);
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Error getting level 0 image data: {}", e);
                    }
                }
            }
            Err(e) => {
                eprintln!("Error decoding KTX2 file: {}\n{}", file_path, e);
            }
        },
        Err(e) => {
            eprintln!("Error reading file: {}\n{}", file_path, e);
        }
    }
}
