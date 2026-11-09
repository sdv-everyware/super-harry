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
use crate::runner::RenderingParityRunnerArgs;
use crate::tests::ParityTest;
use customizations::render_customizations::RenderCustomizations;
use har_platform_api::error::Error;
use har_platform_api::looper::DisplayId;
use har_platform_api::looper::ImageKeyMap;
use har_platform_api::looper::Looper;
use har_platform_api::looper::LooperMessage;
use har_platform_api::looper::LooperOptions;
use har_platform_api::looper::ViewDescriptor;
use harry::design_tokens_and_variables::DesignTokensAndVariables;
use harry::pre_render_cache::PreRenderCache;
use log::debug;
use squoosh::repository::SquooshVariantRepository;
use std::collections::HashMap;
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
    args: &RenderingParityRunnerArgs,
    test: &ParityTest,
) -> Result<(), Error> {
    let design_doc_path = args.design_docs_cache.join(test.design_filename());
    let output_image_path = args.harry_screenshots_out.join(test.image_filename());
    // Load the necessary serialized design doc.
    let (_header, doc) = harry::document::load_serialized_design_doc(design_doc_path)?;

    let Some((_root_node_query, root_view)) =
        doc.views.iter().find(|(_, view)| view.name == test.node)
    else {
        return Err(Error::from("Failed to find root node in doc"));
    };

    let display_id = DisplayId::new(0);

    let bounding_box = root_view.style().layout_style().bounding_box()?;
    let looper_options = LooperOptions {
        display_id: Some(display_id),
        display_params: HashMap::new(),
        width: bounding_box.width as u32,
        height: bounding_box.height as u32,
        dpi: 160.0f32,
        root_node_id: test.node.to_string(),
        take_screenshots: true,
        driverui_health_node_id: String::new(),
    };

    let mut looper = LooperImpl::new(looper_options, RendererManager)?;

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
    );

    let (display_list, _next_update) =
        prerenderer.render(&test.node, &mut pre_render_cache, vec![]);

    let view_descriptors = vec![ViewDescriptor { display_id, display_list, latency_token: None }];

    let looper_message =
        LooperMessage::DocumentAndDisplayList(Arc::new(doc), view_descriptors, ImageKeyMap::new());
    let tick_output = looper.tick(looper_message)?;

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
            debug!("***Writing screenshot file: {:?}***", &output_image_path);
            let _ = image::save_buffer(
                output_image_path.clone(),
                &screenshot.data,
                screenshot.width,
                screenshot.height,
                image::ColorType::Rgba8,
            );
        }
    }

    Ok(())
}
