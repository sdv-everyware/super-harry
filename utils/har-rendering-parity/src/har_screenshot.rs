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

use crate::layout_helper::ParityLayoutHelper;
use crate::localization::NoLocalizationProvider;
use crate::renderer_setup::RendererManager;
use crate::tests::ParityTest;
use customizations::render_customizations::RenderCustomizations;
use har_platform_api::error::Error;
use har_platform_api::looper::DisplayId;
use har_platform_api::looper::ImageKeyMap;

use har_platform_api::looper::Looper;
use har_platform_api::looper::LooperMessage;
use har_platform_api::looper::ViewDescriptor;
use harry::design_tokens_and_variables::DesignTokensAndVariables;
use harry::pre_render_cache::PreRenderCache;
use squoosh::drawable::bounds::Size;
use squoosh::repository::SquooshVariantRepository;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;

#[cfg(feature = "headless")]
pub use har_looper_headless::looper::LooperImpl;
#[cfg(not(feature = "headless"))]
pub use har_platform_linux::looper::LooperImpl;

/// Generate a .png snapshot of a given figma document at a specified node.
/// TODO: additional component state.
pub fn render_to_screenshot(
    looper: &mut LooperImpl<RendererManager>,
    design_doc_path: &Path,
    output_image_path: &Path,
    test: &ParityTest,
) -> Result<(), Error> {
    // Load the necessary serialized design doc.
    let (_header, doc) = harry::document::load_serialized_design_doc(design_doc_path)?;

    let Some((_root_node_query, root_view)) =
        doc.views.iter().find(|(_, view)| view.name == test.node)
    else {
        return Err(Error::from("Failed to find root node in doc"));
    };

    let display_id = DisplayId::new(0);

    let bounding_box = root_view.style().layout_style().bounding_box()?;
    let width = bounding_box.width;
    let height = bounding_box.height;

    // TODO: build out customizations by running a closure for given tests.
    let customizations = RenderCustomizations::new();

    let mut pre_render_cache = PreRenderCache::default();

    // Initialize the SquooshVariantRepository
    let mut squoosh_repository =
        SquooshVariantRepository::from_root(&doc, &test.node, None, &customizations);

    let now = Instant::now();
    let mut layout_helper = ParityLayoutHelper::new();
    RendererManager::initialize_helper(&mut layout_helper)?;
    let localization_provider = NoLocalizationProvider {};

    let design_tokens_and_variables = test
        .rendering_options
        .as_ref()
        .map(|options| options.as_design_tokens_and_variables())
        .unwrap_or(DesignTokensAndVariables::default());

    let mut prerenderer = harry::pre_renderer::PreRenderer::new(
        now,
        &doc,
        &None,
        Some(&design_tokens_and_variables),
        customizations,
        None,
        Arc::new(Mutex::new(localization_provider)),
        Some(Arc::new(Mutex::new(layout_helper))),
        &mut squoosh_repository,
        Arc::new(Mutex::new(HashMap::new())),
    );

    let mmap = har_platform_api::looper::MmappedBump::new(32 * 1024 * 1024);
    let capacity = mmap.capacity();
    let token = har_platform_api::looper::RenderToken::new(mmap);

    let view_descriptors = token.with_view_descriptors(|bump| {
        let mut views = bump.alloc_vec(1).unwrap();
        let (display_list, _next_update) =
            prerenderer.render(&test.node, &mut pre_render_cache, vec![], bump, capacity).unwrap();

        views.push(ViewDescriptor { display_id, display_list, latency_token: None }).unwrap();
        views
    });

    log::debug!("Updating looper display size to: {}x{}", width, height);
    looper
        .tick(LooperMessage::UpdateDisplaySize(display_id, 160.0, Size::new(width, height)))
        .map_err(|e| Error::from(e.to_string()))?;

    looper.tick(LooperMessage::Clear(vec![display_id])).map_err(|e| Error::from(e.to_string()))?;

    let looper_message =
        LooperMessage::DocumentAndDisplayList(Arc::new(doc), view_descriptors, ImageKeyMap::new());
    let tick_output = looper.tick(looper_message).map_err(|e| Error::from(e.to_string()))?;

    // There should be screenshot(s) for the specified display.
    let Some(screenshots) = &tick_output.screenshots else {
        return Err(Error::from("No screenshot information provided by looper."));
    };
    if screenshots.is_empty() {
        return Err(Error::from("Empty screenshots vector provided by looper."));
    }
    for screenshot in screenshots.iter() {
        if screenshot.display_id == display_id {
            // Write the screenshot to a file at the correct path
            if let Err(e) = image::save_buffer(
                output_image_path,
                &screenshot.data,
                screenshot.width,
                screenshot.height,
                image::ColorType::Rgba8,
            ) {
                log::warn!("Failed to save screenshot to {:?}: {:?}", output_image_path, e);
            }
        }
    }

    Ok(())
}
