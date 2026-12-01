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

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use har_platform_api::error::Error;
use har_platform_api::graphics::{FontInfo, Renderer};
use har_platform_api::looper::RendererHelper;
use harry_app_utils::layout_helper::HarLayoutHelperManager;

fn vec_to_static_slice(v: Vec<u8>) -> &'static [u8] {
    // Box the Vec to move it to the heap and prevent it from being dropped.
    let boxed_slice: Box<[u8]> = v.into_boxed_slice();

    // Leak the Box to get a &'static [u8].
    let static_slice: &'static [u8] = Box::leak(boxed_slice);

    static_slice
}

/// An implementation of RendererHelper.
#[derive(Default)]
pub struct ResourceManager;

impl ResourceManager {
    fn load_fonts<FontLoadingFn>(
        fonts_path: &str,
        load_font: &mut FontLoadingFn,
    ) -> Result<(), Error>
    where
        FontLoadingFn: FnMut(Vec<FontInfo>, &'static [u8]) -> Result<(), Error>,
    {
        let fonts = vec![(vec![FontInfo::new("Inter", 400)], "inter_regular.otf")];

        fonts.into_iter().try_for_each(|(font_info, file_name)| {
            let file_path = PathBuf::from(fonts_path).join(file_name);
            log::info!("Loading font: {}", file_path.display());
            let mut file = File::open(file_path)?;
            let mut buffer: Vec<u8> = Vec::new();
            let _ = file.read_to_end(&mut buffer);

            load_font(font_info, vec_to_static_slice(buffer))
        })
    }

    pub fn initialize_layout_helper(
        layout_helper: &mut HarLayoutHelperManager,
    ) -> Result<(), Error> {
        // SAFETY: OpenType and TrueType fonts are supported.
        unsafe {
            Self::load_fonts("utils/gauge-test/data", &mut |fonts, data| {
                layout_helper.load_font(fonts, data)
            })
        }
    }
}

impl RendererHelper for ResourceManager {
    fn initialize_renderer(&self, renderer: &mut dyn Renderer) -> Result<(), Error> {
        // SAFETY: OpenType and TrueType fonts are supported.
        unsafe {
            Self::load_fonts("utils/gauge-test/data", &mut |fonts, data| {
                renderer.load_font(fonts, data)
            })
        }
    }
}
