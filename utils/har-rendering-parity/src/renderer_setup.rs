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

use har_platform_api::graphics::{FontInfo, Renderer};
use har_platform_api::looper::RendererHelper;

use har_platform_api::looper::LayoutHelper;
use log::debug;
use std::time::Instant;

/// An implementation of RendererHelper.
#[derive(Default)]
pub struct RendererManager;

macro_rules! font_bytes {
    ($filename:expr) => {
        include_bytes!(concat!(
            "../../../service/harry-prebuilt/data/assets/common/localization/fonts/",
            $filename
        ))
    };
}

impl RendererManager {
    /// Loads resources from the disk into the
    fn load_resources<FontLoadingFn>(load_font: &mut FontLoadingFn) -> Result<(), Error>
    where
        FontLoadingFn: FnMut(Vec<FontInfo>, &'static [u8]) -> Result<(), Error>,
    {
        let startup = Instant::now();

        load_font(
            vec![FontInfo::new("Noto Sans TC", 100), FontInfo::new("Noto Sans", 100)],
            font_bytes!("NotoSans-Thin.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 200), FontInfo::new("Noto Sans", 200)],
            font_bytes!("NotoSans-ExtraLight.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 300), FontInfo::new("Noto Sans", 300)],
            font_bytes!("NotoSans-Light.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 400), FontInfo::new("Noto Sans", 400)],
            font_bytes!("NotoSans-Regular.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 500), FontInfo::new("Noto Sans", 500)],
            font_bytes!("NotoSans-Medium.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 600), FontInfo::new("Noto Sans", 600)],
            font_bytes!("NotoSans-SemiBold.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 700), FontInfo::new("Noto Sans", 700)],
            font_bytes!("NotoSans-Bold.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 800), FontInfo::new("Noto Sans", 800)],
            font_bytes!("NotoSans-ExtraBold.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("Noto Sans TC", 900), FontInfo::new("Noto Sans", 900)],
            font_bytes!("NotoSans-Black.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("PT Sans Narrow", 400)],
            font_bytes!("PTSansNarrow-Regular.ttf"),
        )?;

        load_font(
            vec![FontInfo::new("PT Sans Narrow", 700)],
            font_bytes!("PTSansNarrow-Bold.ttf"),
        )?;

        load_font(vec![FontInfo::new("Inter", 400)], font_bytes!("inter_regular.otf"))?;

        load_font(vec![FontInfo::new("Inter", 700)], font_bytes!("inter_bold.otf"))?;

        load_font(vec![FontInfo::new("Inter", 900)], font_bytes!("inter_black.otf"))?;

        load_font(
            vec![FontInfo::new("Read", 500)],
            font_bytes!("OpenSans-VariableFont_wdth_wght.ttf"),
        )?;

        // Roboto
        load_font(vec![FontInfo::new("Roboto", 100)], font_bytes!("Roboto-Thin.ttf"))?;

        load_font(vec![FontInfo::new("Roboto", 300)], font_bytes!("Roboto-Light.ttf"))?;

        load_font(vec![FontInfo::new("Roboto", 400)], font_bytes!("Roboto-Regular.ttf"))?;

        load_font(vec![FontInfo::new("Roboto", 500)], font_bytes!("Roboto-Medium.ttf"))?;

        load_font(vec![FontInfo::new("Roboto", 700)], font_bytes!("Roboto-Bold.ttf"))?;

        load_font(vec![FontInfo::new("Roboto", 900)], font_bytes!("Roboto-Black.ttf"))?;

        debug!("{:?} / fonts decoded", Instant::now().duration_since(startup));

        Ok(())
    }

    pub fn initialize_helper<LH: LayoutHelper>(helper: &mut LH) -> Result<(), Error> {
        // # Safety: Only loading TrueType fonts.
        unsafe {
            Self::load_resources(&mut |fonts, data| Ok(helper.load_font(fonts, data)?))?;
        }
        Ok(())
    }
}

impl RendererHelper for RendererManager {
    /// Called when the renderer is created first.
    fn initialize_renderer(&self, renderer: &mut dyn Renderer) -> Result<(), Error> {
        let startup = Instant::now();

        // # Safety: Only loading TrueType fonts.
        unsafe {
            Self::load_resources(&mut |fonts, data| Ok(renderer.load_font(fonts, data)?))?;
        }

        debug!("{:?} / Load document", Instant::now().duration_since(startup));
        Ok(())
    }
}
