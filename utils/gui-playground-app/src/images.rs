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
use image::DynamicImage;

use std::collections::HashMap;
use std::fmt::Debug;
use std::fmt::Formatter;

/// A newtype wrapping the image we loaded from the disk.
#[derive(Clone)]
pub struct LoadedImage(pub DynamicImage);

impl Debug for LoadedImage {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoadedImage".to_string().as_str())
    }
}

#[tracing::instrument(skip_all)]
pub fn load_images(image_folder_path: &str) -> Result<HashMap<String, LoadedImage>, String> {
    let mut image_map = HashMap::new();
    let path = format!("{}/**/*.png", image_folder_path);
    for entry in glob(path.as_str()).expect("Failed to list files.") {
        match entry {
            Ok(path) => {
                let name = path
                    .file_name()
                    .ok_or("No file specified")?
                    .to_str()
                    .ok_or("Cannot get file name.")?
                    .to_string();
                println!("{:?}", path.display());
                let img =
                    image::open(path.clone()).map_err(|e| format!("Cannot load image: {:?}", e))?;
                image_map.insert(name, LoadedImage(img));
            }
            Err(e) => return Err(format!("{:?}", e)),
        }
    }
    Ok(image_map)
}
