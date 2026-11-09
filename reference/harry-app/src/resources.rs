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

use har_platform_api::error::Error;
use har_platform_api::graphics::FontInfo;
use har_platform_api::graphics::Renderer;
use har_platform_api::looper::RendererHelper;
use har_platform_api::resource_manager::ResourceManager;
use harry_app_utils::layout_helper::HarLayoutHelperManager;
use log::debug;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::time::Instant;

/// An implementation of RendererHelper.
pub struct RendererManager {
    resource_manager: ResourceManager,
    fonts_path: String,
}

fn vec_to_static_slice(v: Vec<u8>) -> &'static [u8] {
    // Box the Vec to move it to the heap and prevent it from being dropped.
    let boxed_slice: Box<[u8]> = v.into_boxed_slice();

    // Leak the Box to get a &'static [u8].
    let static_slice: &'static [u8] = Box::leak(boxed_slice);

    static_slice
}

impl RendererManager {
    /// Creates a new `RendererManager` with the provided `ResourceManager`.
    pub fn new(resource_manager: ResourceManager, fonts_path: String) -> Self {
        Self { resource_manager, fonts_path }
    }

    /// Loads resources from the disk into the renderer.
    fn load_resources<FontLoadingFn>(
        fonts_path: &str,
        load_font: &mut FontLoadingFn,
    ) -> Result<(), Error>
    where
        FontLoadingFn: FnMut(Vec<FontInfo>, &'static [u8]) -> Result<(), Error>,
    {
        let startup = Instant::now();

        let file_path = PathBuf::from(fonts_path).join("Roboto-Thin.ttf");
        let mut file = File::open(file_path)?;
        let mut buffer: Vec<u8> = Vec::new();
        let _ = file.read_to_end(&mut buffer);

        load_font(vec![FontInfo::new("Roboto", 100)], vec_to_static_slice(buffer))?;

        let file_path = PathBuf::from(&fonts_path).join("Roboto-Light.ttf");
        file = File::open(file_path)?;
        buffer = Vec::new();
        let _ = file.read_to_end(&mut buffer);

        load_font(vec![FontInfo::new("Roboto", 300)], vec_to_static_slice(buffer))?;

        let file_path = PathBuf::from(&fonts_path).join("Roboto-Regular.ttf");
        file = File::open(file_path)?;
        buffer = Vec::new();
        let _ = file.read_to_end(&mut buffer);

        load_font(vec![FontInfo::new("Roboto", 400)], vec_to_static_slice(buffer))?;

        let file_path = PathBuf::from(&fonts_path).join("Roboto-Medium.ttf");
        file = File::open(file_path)?;
        buffer = Vec::new();
        let _ = file.read_to_end(&mut buffer);

        load_font(vec![FontInfo::new("Roboto", 500)], vec_to_static_slice(buffer))?;

        let file_path = PathBuf::from(&fonts_path).join("Roboto-Bold.ttf");
        file = File::open(file_path)?;
        buffer = Vec::new();
        let _ = file.read_to_end(&mut buffer);

        load_font(vec![FontInfo::new("Roboto", 700)], vec_to_static_slice(buffer))?;

        let file_path = PathBuf::from(&fonts_path).join("Roboto-Black.ttf");
        file = File::open(file_path)?;
        buffer = Vec::new();
        let _ = file.read_to_end(&mut buffer);

        load_font(vec![FontInfo::new("Roboto", 900)], vec_to_static_slice(buffer))?;

        debug!("{:?} / fonts decoded", Instant::now().duration_since(startup));

        Ok(())
    }

    /// Initializes a layout helper, loading the same assets as it would for a renderer.
    pub fn initialize_layout_helper(
        layout_helper: &mut HarLayoutHelperManager,
        fonts_path: String,
    ) -> Result<(), Error> {
        // # Safety: All fonts referenced in the load_resources function are valid.
        unsafe {
            Self::load_resources(&fonts_path, &mut |fonts, data| {
                layout_helper.load_font(fonts, data)
            })?;
        }
        Ok(())
    }
}

impl RendererHelper for RendererManager {
    /// Called when the renderer is created first.
    fn initialize_renderer(&self, renderer: &mut dyn Renderer) -> Result<(), Error> {
        let startup = Instant::now();
        renderer.replace_raw_image_storage(self.resource_manager.clone());

        // # Safety: All fonts referenced in the load_resources function are valid.
        unsafe {
            Self::load_resources(&self.fonts_path, &mut |fonts, data| {
                renderer.load_font(fonts, data)
            })?;
        }

        debug!("{:?} / Loading resources", Instant::now().duration_since(startup));
        Ok(())
    }
}
