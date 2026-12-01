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
use har_platform_api::looper::TextMeasurement;
use impeller_renderer::entry_measuring::EntryMeasuringContext;
use std::collections::HashSet;

/// Helper to measure elements using Impeller.
pub struct ParityLayoutHelper {
    context: EntryMeasuringContext,
}

impl Default for ParityLayoutHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl ParityLayoutHelper {
    pub fn new() -> Self {
        ParityLayoutHelper {
            context: EntryMeasuringContext::new()
                .expect("Error creating Impeller Entry measuring context"),
        }
    }
}

impl LayoutHelper for ParityLayoutHelper {
    /// # Safety
    ///
    /// The provided font data must be a valid TrueType font or OpenType font or font collection.
    unsafe fn load_font(&mut self, fonts: Vec<FontInfo>, data: &'static [u8]) -> Result<(), Error> {
        self.context.load_font(fonts, data).map_err(|e| Error::Msg(format!("{:?}", e)))
    }

    fn loaded_fonts(&self) -> Result<HashSet<FontInfo>, Error> {
        self.context.loaded_fonts().map_err(|e| Error::Msg(format!("{:?}", e)))
    }

    fn measure_appearance(
        &self,
        appearance: &display_list::DisplayListAppearance,
    ) -> Result<Option<TextMeasurement>, Error> {
        self.context.measure_appearance(appearance).map_err(|e| Error::Msg(format!("{:?}", e)))
    }
}
