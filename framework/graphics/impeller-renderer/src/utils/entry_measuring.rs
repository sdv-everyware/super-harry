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
use har_platform_api::looper::TextMeasurement;
use impeller::TypographyContext;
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

    /// Measures the expected rendered area and baseline depth for a given DisplayListAppearance.
    pub fn measure_appearance(
        &self,
        appearance: &DisplayListAppearance,
    ) -> Result<Option<TextMeasurement>, Error> {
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
                    text.as_ref(),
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
    use har_platform_api::graphics::FontInfo;

    const TEST_FONT_DATA: &[u8] = include_bytes!(
        "../../../../../\
        service/harry-prebuilt/data/assets/common/localization/fonts/inter_regular.otf"
    );

    #[test]
    fn test_entry_measuring_context_new() {
        // Tests whether it's possible to create a TypographyContext on this platform.
        let context = EntryMeasuringContext::new();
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

        // Rect appearance should return None as it doesn't need text measurement.
        assert!(context.measure_appearance(&appearance).unwrap().is_none());
    }

    #[test]
    fn test_measure_appearance_text() {
        use display_list::DisplayListAppearance;
        use squoosh::drawable::bounds::Rect;
        let mut context = EntryMeasuringContext::new().unwrap();

        let font_info = FontInfo { family: "Inter".to_string(), weight: 400, size_points: 24 };
        // SAFETY: TEST_FONT_DATA contains valid OpenType font data embedded at
        // compile time via include_bytes!.
        unsafe {
            context.load_font(vec![font_info], TEST_FONT_DATA).unwrap();
        }

        let style = squoosh::drawable::style::Style {
            opacity: 1.0,
            font_size: 24.0,
            font_family: Some("Inter".to_string()),
            ..Default::default()
        };

        let appearance = DisplayListAppearance::Text {
            text: "Hello, World!".into(),
            style: style.into(),
            area: Rect::new(0.0, 0.0, 500.0, 100.0),
        };

        let measurement = context.measure_appearance(&appearance).unwrap();
        assert!(measurement.is_some());
        let measurement = measurement.unwrap();

        assert!(measurement.size.width > 0.0);
        assert!(measurement.size.height > 0.0);
        assert!(measurement.baseline > 0.0);
    }

    #[test]
    fn test_measure_appearance_styled_text() {
        use display_list::DisplayListAppearance;
        use display_list::StyledTextRunRef;
        use squoosh::drawable::bounds::Rect;
        use squoosh::drawable::style::Background;
        use squoosh::drawable::text::{FontStyle, LineHeight, TextDecoration, TextStyle};
        let mut context = EntryMeasuringContext::new().unwrap();

        let font_info = FontInfo { family: "Inter".to_string(), weight: 400, size_points: 24 };
        // SAFETY: TEST_FONT_DATA contains valid OpenType font data embedded at
        // compile time via include_bytes!.
        unsafe {
            context.load_font(vec![font_info], TEST_FONT_DATA).unwrap();
        }

        let text_style = TextStyle {
            text_color: Background::None,
            font_size: 24.0,
            font_family: Some("Inter".to_string()),
            font_weight: 400.0,
            font_style: FontStyle::Normal,
            letter_spacing: 0.0,
            line_height: LineHeight::Percent(1.0),
            text_decoration: TextDecoration::None,
        };

        let style = squoosh::drawable::style::Style { opacity: 1.0, ..Default::default() };

        let appearance = DisplayListAppearance::StyledText {
            text: std::borrow::Cow::Owned(vec![
                StyledTextRunRef { text: "Hello ".into(), style: text_style.clone() },
                StyledTextRunRef { text: "World!".into(), style: text_style },
            ]),
            style: style.into(),
            area: Rect::new(0.0, 0.0, 500.0, 100.0),
        };

        let measurement = context.measure_appearance(&appearance).unwrap();
        assert!(measurement.is_some());
        let measurement = measurement.unwrap();

        assert!(measurement.size.width > 0.0);
        assert!(measurement.size.height > 0.0);
        assert!(measurement.baseline > 0.0);
    }
}
