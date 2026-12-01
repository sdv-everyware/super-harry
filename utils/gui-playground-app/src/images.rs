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

use glob::glob;

use std::collections::HashMap;
use std::fmt::Debug;

/// A newtype wrapping the image we loaded from the disk.
#[derive(Clone, Debug)]
pub enum LoadedResource {
    Raster(image::DynamicImage),
    Vector(har_graphics_types::VectorImage),
}

#[tracing::instrument(skip_all)]
pub fn load_images(image_folder_path: &str) -> Result<HashMap<String, LoadedResource>, String> {
    let mut image_map = HashMap::new();
    let png_path = format!("{}/**/*.png", image_folder_path);
    for entry in glob(png_path.as_str()).expect("Failed to list PNG files.") {
        match entry {
            Ok(path) => {
                let name = path
                    .file_name()
                    .ok_or("No file specified")?
                    .to_str()
                    .ok_or("Cannot get file name.")?
                    .to_string();
                let img =
                    image::open(path.clone()).map_err(|e| format!("Cannot load image: {:?}", e))?;
                image_map.insert(name, LoadedResource::Raster(img));
            }
            Err(e) => return Err(format!("{:?}", e)),
        }
    }

    let svg_path = format!("{}/**/*.svg", image_folder_path);
    for entry in glob(svg_path.as_str()).expect("Failed to list SVG files.") {
        match entry {
            Ok(path) => {
                let name = path
                    .file_name()
                    .ok_or("No file specified")?
                    .to_str()
                    .ok_or("Cannot get file name.")?
                    .to_string();
                let bytes =
                    std::fs::read(&path).map_err(|e| format!("Cannot read SVG file: {:?}", e))?;
                let vector_image =
                    har_svg::parse_svg(&bytes).map_err(|e| format!("Cannot parse SVG: {:?}", e))?;
                image_map.insert(name, LoadedResource::Vector(vector_image));
            }
            Err(e) => return Err(format!("{:?}", e)),
        }
    }
    Ok(image_map)
}
