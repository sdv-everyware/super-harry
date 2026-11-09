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

use crate::error::Error;
use crate::renderer::utils::squoosh_rect_2_impeller;
use display_list::DisplayListAppearance;
use har_platform_api::graphics::FontInfo;
use impeller::TypographyContext;
use squoosh::drawable::bounds::Size;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;

/// Utility used to measure the expected rendered size for different Display List Entries.
///
/// As per impeller documentation, Typography Contexts can not be shared or moved between
/// threads, hence HAR creates and maintain one TypographyContext instance for each thread
/// accessing it.
/// https://github.com/flutter/engine/blob/7207a8fbec93d7a4c28f61ad0307293aa459a0a3/impeller/toolkit/interop/impeller.h#L218
///
/// Per https://github.com/flutter/flutter/issues/157208 TypographyContext can also not be
/// dropped, so until this is resolved, each thread accessing the context will create a new
/// instance, which will persist throughout the application lifetime.
pub struct EntryMeasuringContext {
    typography_context: Arc<Mutex<TypographyContext>>,
    loaded_fonts: RwLock<HashSet<FontInfo>>,
}

impl EntryMeasuringContext {
    /// Creates a new context for measuring entries.
    pub fn new() -> Result<Self, Error> {
        Ok(EntryMeasuringContext {
            typography_context: Arc::new(Mutex::new(TypographyContext::new())),
            loaded_fonts: RwLock::new(HashSet::new()),
        })
    }

    /// Loads fonts into the context.
    ///
    /// # Safety
    ///
    /// The provided font data must be a valid TrueType font or OpenType font or font collection.
    pub unsafe fn load_font(
        &mut self,
        fonts: Vec<FontInfo>,
        data: &'static [u8],
    ) -> Result<(), Error> {
        let mut context =
            self.typography_context.lock().map_err(|e| Error::Msg(format!("{:?}", e)))?;

        // # Safety: The ImpellerMapping is properly created with valid font data and the
        // correct size. No release callback (or release callback user data) is provided, which
        // is permitted by Impeller.
        unsafe {
            let result = context.register_font(
                &impeller::ImpellerMapping {
                    data: data.as_ptr(),
                    length: data.len() as u64,
                    // No release needed for static data.
                    // TODO: b/374387252 - Handle dynamic font data properly to enable
                    // runtime asset loading.
                    on_release: None,
                },
                std::ptr::null_mut(),
                None, // Use font family from the font file itself/
            );
            if !result {
                return Err(Error::Msg("Failed to register font".to_string()));
            }
        }

        let mut fonts_writer =
            self.loaded_fonts.write().map_err(|e| Error::Msg(format!("{:?}", e)))?;
        fonts_writer.extend(fonts);
        Ok(())
    }

    /// Returns a set of `FontInfo` for all fonts currently loaded into this context.
    pub fn loaded_fonts(&self) -> Result<HashSet<FontInfo>, Error> {
        let fonts = self.loaded_fonts.read().map_err(|e| Error::Msg(format!("{:?}", e)))?;
        Ok(fonts.clone())
    }

    /// Measures the expected rendered area for a given DisplayListAppearance.
    pub fn measure_appearance(
        &self,
        appearance: &DisplayListAppearance,
    ) -> Result<Option<Size>, Error> {
        match appearance {
            DisplayListAppearance::Text { text, style, area } => {
                log::trace!("Measuring text '{}':", text);
                log::trace!("  area:      {:?}", area);
                log::trace!("  node_size: {:?}", style.node_size);
                log::trace!("  layout:    {:?}", style.layout);
                let context =
                    self.typography_context.lock().map_err(|e| Error::Msg(format!("{:?}", e)))?;
                Ok(crate::renderer::text::measure_text(
                    &context,
                    text,
                    style,
                    &squoosh_rect_2_impeller(area),
                ))
            }
            DisplayListAppearance::StyledText { area, text, style } => {
                let context =
                    self.typography_context.lock().map_err(|e| Error::Msg(format!("{:?}", e)))?;
                Ok(crate::renderer::text::measure_styled_text(
                    &context,
                    text,
                    style,
                    &squoosh_rect_2_impeller(area),
                ))
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entry_measuring_context_new() {
        // This test attempts to create a new context.
        // If TypographyContext::new() relies on libraries not present in the test environment,
        // this test might fail or crash.
        // However, we need to try it to know.
        let context = EntryMeasuringContext::new();
        // We expect it to succeed or fail with a Result, but here it returns Result<Self, Error>.
        // Wait, TypographyContext::new() in the code seems to return the instance directly,
        // wrapped in Mutex/Arc.
        // Let's assert it is Ok.
        assert!(context.is_ok());
    }

    #[test]
    fn test_loaded_fonts_empty() {
        let context = EntryMeasuringContext::new().unwrap();
        let fonts = context.loaded_fonts().unwrap();
        assert!(fonts.is_empty());
    }

    #[test]
    fn test_measure_appearance_rect() {
        use display_list::DisplayListAppearance;
        use squoosh::drawable::bounds::Rect;
        let context = EntryMeasuringContext::new().unwrap();
        let appearance = DisplayListAppearance::Rect {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            style: Default::default(),
        };
        // Rect appearance should return None as it doesn't need text measurement
        assert!(context.measure_appearance(&appearance).unwrap().is_none());
    }
}
