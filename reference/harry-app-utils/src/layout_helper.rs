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
use har_platform_api::looper::LayoutHelper;
use har_platform_api::looper::LayoutHelperManager;
use har_platform_api::looper::TextMeasurement;
use impeller_renderer::entry_measuring::EntryMeasuringContext;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::atomic::AtomicU64;
use std::sync::RwLock;

/// Helper to provide updated LayoutHelper instances, which load all fonts loaded in HAR.
pub struct HarLayoutHelperManager {
    all_fonts: RwLock<HashSet<FontInfo>>,
    font_data: RwLock<HashMap<FontInfo, &'static [u8]>>,
    generation: AtomicU64,
}

impl HarLayoutHelperManager {
    /// Creates a new helper.
    pub fn new() -> Result<Self, Error> {
        Ok(HarLayoutHelperManager {
            all_fonts: RwLock::new(HashSet::new()),
            font_data: RwLock::new(HashMap::new()),
            generation: AtomicU64::new(0),
        })
    }

    /// Loads a font into the manager.
    ///
    /// # Safety
    ///
    /// Provided `data` must be a valid TrueType font or OpenType font or font collection.
    pub unsafe fn load_font(
        &mut self,
        fonts: Vec<har_platform_api::graphics::FontInfo>,
        data: &'static [u8],
    ) -> Result<(), Error> {
        let mut all_fonts_lock = self.all_fonts.write()?;
        let mut font_data_lock = self.font_data.write()?;
        for font_info in fonts {
            all_fonts_lock.insert(font_info.clone());
            font_data_lock.insert(font_info, data);
        }
        Ok(())
    }
}

impl LayoutHelperManager for HarLayoutHelperManager {
    fn new_layout_helper(&self) -> Result<impl LayoutHelper + Send + 'static, Error> {
        Ok(HarLayoutHelper {
            context: EntryMeasuringContext::new().map_err(|e| Error::Msg(format!("{:?}", e)))?,
            loaded_generation: self.generation.load(std::sync::atomic::Ordering::SeqCst),
        })
    }

    fn update_helper_if_needed(
        &self,
        layout_helper_instance: &mut impl LayoutHelper,
    ) -> Result<(), Error> {
        let current_gen = self.generation.load(std::sync::atomic::Ordering::SeqCst);
        if layout_helper_instance.loaded_generation() < current_gen {
            layout_helper_instance.clear_fonts()?;
            layout_helper_instance.set_loaded_generation(current_gen);
        }
        let all_fonts_read_lock = self.all_fonts.read()?;
        let missing_fonts: Vec<FontInfo> = all_fonts_read_lock
            .difference(&layout_helper_instance.loaded_fonts()?)
            .cloned()
            .collect();
        for font_info in missing_fonts {
            let font_data_read_lock = self.font_data.read()?;
            let Some(font_data) = font_data_read_lock.get(&font_info) else {
                return Err(Error::Msg(format!(
                    "Error reading font data for font {:?}",
                    font_info
                )));
            };

            // # Safety: The font data is valid, provided valid data was provided to
            // this manager's `load_font` method.
            unsafe {
                layout_helper_instance.load_font(vec![font_info.clone()], font_data)?;
            }
        }
        Ok(())
    }

    fn clear_fonts(&self) -> Result<(), Error> {
        self.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

/// HAR Layout Helper using Impellers measuring context.
pub struct HarLayoutHelper {
    context: EntryMeasuringContext,
    loaded_generation: u64,
}

impl LayoutHelper for HarLayoutHelper {
    /// # Safety
    ///
    /// The provided font data must be a valid TrueType font or OpenType font or font collection.
    unsafe fn load_font(&mut self, fonts: Vec<FontInfo>, data: &'static [u8]) -> Result<(), Error> {
        // SAFETY: The safety of this call is guaranteed by the safety contract of this
        // function, which requires the caller to provide valid font data.
        unsafe { self.context.load_font(fonts, data).map_err(|e| Error::Msg(format!("{:?}", e)))? };
        Ok(())
    }

    fn clear_fonts(&mut self) -> Result<(), Error> {
        self.context = EntryMeasuringContext::new().map_err(|e| Error::Msg(format!("{:?}", e)))?;
        Ok(())
    }

    fn loaded_fonts(&self) -> Result<HashSet<FontInfo>, Error> {
        self.context.loaded_fonts().map_err(|e| Error::Msg(format!("{:?}", e)))
    }

    fn loaded_generation(&self) -> u64 {
        self.loaded_generation
    }

    fn set_loaded_generation(&mut self, generation: u64) {
        self.loaded_generation = generation;
    }

    fn measure_appearance(
        &self,
        appearance: &display_list::DisplayListAppearance,
    ) -> Result<Option<TextMeasurement>, Error> {
        self.context.measure_appearance(appearance).map_err(|e| Error::Msg(format!("{:?}", e)))
    }
}
