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

use crate::layout_helper::HarLayoutHelperManager;
use har_platform_api::error::Error;
use har_platform_api::graphics::FontInfo;
use har_platform_api::graphics::Renderer;
use har_platform_api::looper::RendererHelper;
use har_platform_api::resource_manager::ResourceManager;
use std::time::Instant;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// An implementation of RendererHelper.
pub struct RendererManager {
    resource_manager: ResourceManager,
    fonts_path: String,
    deferred_fonts_loaded: Arc<Mutex<HashSet<usize>>>,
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
        Self {
            resource_manager,
            fonts_path,
            deferred_fonts_loaded: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    fn load_splash_fonts<FontLoadingFn>(
        fonts_path: &str,
        load_font: &mut FontLoadingFn,
    ) -> Result<(), Error>
    where
        FontLoadingFn: FnMut(Vec<FontInfo>, &'static [u8]) -> Result<(), Error>,
    {
        let startup = Instant::now();
        log::info!("load_splash_fonts: fonts_path={}", fonts_path);
        let file_path = std::path::PathBuf::from(fonts_path).join("inter_bold.otf");
        let mut file = std::fs::File::open(&file_path).map_err(|e| {
            Error::Msg(format!("Failed to open splash font at {:?}: {}", file_path, e))
        })?;
        let mut buffer = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut buffer)
            .map_err(|e| Error::Msg(format!("Failed to read splash font: {}", e)))?;
        let inter_bold = vec_to_static_slice(buffer);

        let bold_fonts = vec![FontInfo::new("Inter", 700)];
        load_font(bold_fonts, inter_bold)?;
        log::debug!("{:?} / splash fonts decoded", Instant::now().duration_since(startup));
        Ok(())
    }

    fn load_deferred_fonts_internal<FontLoadingFn>(
        fonts_path: &str,
        load_font: &mut FontLoadingFn,
    ) -> Result<(), Error>
    where
        FontLoadingFn: FnMut(Vec<FontInfo>, &'static [u8]) -> Result<(), Error>,
    {
        let startup = Instant::now();
        let mut load_disk_font = |name: &str, weights: Vec<FontInfo>| -> Result<(), Error> {
            let file_path = std::path::PathBuf::from(&fonts_path).join(name);
            if let Ok(mut file) = std::fs::File::open(&file_path) {
                let mut buffer: Vec<u8> = Vec::new();
                if std::io::Read::read_to_end(&mut file, &mut buffer).is_ok() {
                    load_font(weights, vec_to_static_slice(buffer))?;
                } else {
                    log::warn!("Failed to read font file {:?}", file_path);
                }
            } else {
                log::warn!("Failed to open font file {:?}", file_path);
            }
            Ok(())
        };

        load_disk_font("Roboto-Thin.ttf", vec![FontInfo::new("Roboto", 100)])?;
        load_disk_font("Roboto-Light.ttf", vec![FontInfo::new("Roboto", 300)])?;
        load_disk_font("Roboto-Regular.ttf", vec![FontInfo::new("Roboto", 400)])?;
        load_disk_font("Roboto-Medium.ttf", vec![FontInfo::new("Roboto", 500)])?;
        load_disk_font("Roboto-Bold.ttf", vec![FontInfo::new("Roboto", 700)])?;
        load_disk_font("Roboto-Black.ttf", vec![FontInfo::new("Roboto", 900)])?;

        log::debug!("{:?} / deferred fonts decoded", Instant::now().duration_since(startup));
        Ok(())
    }

    /// Initializes the layout helper by loading splash and deferred fonts.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `fonts_path` points to a valid directory containing
    /// legitimate font files, as the underlying loading mechanisms rely on these being
    /// trusted assets.
    pub fn initialize_layout_helper(
        layout_helper: &mut HarLayoutHelperManager,
        fonts_path: String,
    ) -> Result<(), Error> {
        Self::load_splash_fonts(&fonts_path, &mut |fonts, data| {
            // SAFETY: Splash fonts are loaded from the specified fonts_path on disk.
            // The caller must ensure the path is valid and contains legitimate font files.
            // If the font files are corrupted, load_font might trigger undefined behavior
            // according to its safety contract.
            unsafe {
                layout_helper
                    .load_font(fonts, data)
                    .expect("Failed to load splash font in layout helper")
            };
            Ok(())
        })?;
        Self::load_deferred_fonts_internal(&fonts_path, &mut |fonts, data| {
            // SAFETY: Deferred fonts are loaded from the specified fonts_path on disk.
            // The caller must ensure the path is valid and contains legitimate font files.
            unsafe {
                layout_helper
                    .load_font(fonts, data)
                    .expect("Failed to load deferred font in layout helper")
            };
            Ok(())
        })?;
        Ok(())
    }
}

impl RendererHelper for RendererManager {
    /// Called when the renderer is created first.
    fn initialize_renderer(&self, renderer: &mut dyn Renderer) -> Result<(), Error> {
        let startup = std::time::Instant::now();
        renderer.replace_raw_image_storage(self.resource_manager.clone());

        Self::load_splash_fonts(&self.fonts_path, &mut |fonts, data| {
            // SAFETY: Splash fonts are loaded from self.fonts_path on disk.
            // The caller must ensure the path is valid and contains valid .ttf and/or .otf files.
            unsafe {
                renderer.load_font(fonts, data).expect("Failed to load splash font in renderer")
            };
            Ok(())
        })?;

        log::debug!(
            "{:?} / Loading splash resources",
            std::time::Instant::now().duration_since(startup)
        );
        Ok(())
    }

    fn load_deferred_fonts(&self, renderer: &mut dyn Renderer) -> Result<(), Error> {
        let ptr = renderer as *const _ as *const () as usize;
        if !self.deferred_fonts_loaded.lock().unwrap().insert(ptr) {
            return Ok(());
        }

        let startup = std::time::Instant::now();
        Self::load_deferred_fonts_internal(&self.fonts_path, &mut |fonts, data| {
            // SAFETY: Deferred fonts are loaded from disk. We expect the disk
            // paths to be valid and to contain valid .ttf and/or .otf files.
            unsafe {
                renderer.load_font(fonts, data).expect("Failed to load deferred font in renderer")
            };
            Ok(())
        })?;

        log::debug!(
            "{:?} / Loading deferred resources",
            std::time::Instant::now().duration_since(startup)
        );
        Ok(())
    }

    fn clear_fonts(&self, renderer: &mut dyn Renderer) -> Result<(), Error> {
        renderer.clear_fonts()?;
        let ptr = renderer as *const _ as *const () as usize;
        self.deferred_fonts_loaded.lock().unwrap().remove(&ptr);
        Ok(())
    }
}
