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
use har_platform_api::resource_manager::ResourceManager as ImpellerResourceManager;

/// An implementation of RendererHelper.
pub struct ResourceManager {
    resource_manager: ImpellerResourceManager,
}

impl ResourceManager {
    pub fn new(resource_manager: ImpellerResourceManager) -> Self {
        Self { resource_manager }
    }
}

impl RendererHelper for ResourceManager {
    fn initialize_renderer(&self, renderer: &mut dyn Renderer) -> Result<(), Error> {
        renderer.replace_raw_image_storage(self.resource_manager.clone());
        // # Safety: OpenType fonts are supported.
        unsafe {
            renderer.load_font(
                vec![FontInfo::new("Inter", 400)],
                include_bytes!("../data/inter_regular.otf"),
            )?;

            renderer.load_font(
                vec![FontInfo::new("Inter", 700)],
                include_bytes!("../data/inter_bold.otf"),
            )?;

            renderer.load_font(
                vec![FontInfo::new("Inter", 900)],
                include_bytes!("../data/inter_black.otf"),
            )?;
        }

        Ok(())
    }
}
