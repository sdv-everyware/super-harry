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

use std::collections::HashMap;
use std::env;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;

use ::impeller_renderer::ImpellerRenderer;
use clap::Parser;
use customizations::render_customizations::RenderCustomizations;
use dc_figma_import::DesignComposeDefinition;
use dc_figma_import::DesignComposeDefinitionHeader;
use dc_figma_import::HiddenNodePolicy;
use dc_figma_import::NodeQuery;
use har_platform_api::error::Error;
use har_platform_api::graphics::Renderer;
use har_platform_api::looper::load_resources_from_doc;
use har_platform_api::looper::LayoutHelper;
use har_rendering_parity::tests::ParityTest;
use har_rendering_parity::tests::TESTS;
use harry::design_tokens_and_variables::DesignTokensAndVariables;
use harry::pre_render_cache::PreRenderCache;
use log::info;
use log::warn;
use squoosh::repository::SquooshVariantRepository;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

mod impeller_renderer;
mod window_context;

use crate::impeller_renderer::setup_impeller_renderer;
use crate::window_context::create_window_with_gl;
use har_rendering_parity::localization::NoLocalizationProvider;

#[derive(Parser, Debug)]
/// Linux debugger for Figma rendering parity tests.
struct Args {
    /// Index of the test to debug. Taken from list in /crates/utils/har-rendering-parity/tests.rs
    #[clap(short, long)]
    test_index: usize,
}

/// Runs a linux debugger for parity test cases.
///
/// The debugger renders the given test index in a winit window, similar to what Harry-linux uses
/// for rendering.
///
/// Sample use:
/// $ cargo run --bin rendering-parity-debugger -- --test-index 2
fn main() -> Result<(), Error> {
    simple_logger::init_with_level(log::Level::Debug)
        .map_err(|err| Error::from(format!("Failed to initialize logger: {:?}", err)))?;
    let args = Args::parse();
    let test = TESTS.get(args.test_index).ok_or("There is no test matching --test_index")?;

    run_parity_debugger(test.clone())?;

    Ok(())
}

/// Application state for running the rendering parity debugger.
struct ParityApp<'a> {
    /// The test specification being executed.
    test: ParityTest,
    /// The loaded DesignCompose Figma document definition.
    doc: &'a DesignComposeDefinition,
    /// The Impeller renderer instance.
    impeller_renderer: ImpellerRenderer,
    /// Optional layout helper for resolving node positions.
    render_layout_helper: Option<Arc<Mutex<dyn LayoutHelper + Send + 'static>>>,
    /// Image repository for handling Squoosh variants.
    squoosh_repository: SquooshVariantRepository,
    /// Pre-render cache across updates.
    pre_render_cache: PreRenderCache,
    /// Active window target.
    _window: Window,
}

impl<'a> ApplicationHandler for ParityApp<'a> {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        // Window and GL setup is already complete.
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                info!("Terminating application");
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                let start = Instant::now();
                let customizations = RenderCustomizations::new();

                let design_tokens_and_variables = self
                    .test
                    .rendering_options
                    .as_ref()
                    .map(|options| options.as_design_tokens_and_variables())
                    .unwrap_or(DesignTokensAndVariables::default());

                let mut prerenderer = harry::pre_renderer::PreRenderer::new(
                    start,
                    self.doc,
                    &None,
                    Some(&design_tokens_and_variables),
                    customizations,
                    None,
                    Arc::new(Mutex::new(NoLocalizationProvider {})),
                    self.render_layout_helper.clone(),
                    &mut self.squoosh_repository,
                    Arc::new(Mutex::new(HashMap::new())),
                );

                let mut bump = har_platform_api::looper::MmappedBump::new(1024 * 1024);
                let capacity = bump.capacity();
                let mut arena = bump.as_bump();
                let (display_list, _next_update) = prerenderer
                    .render(
                        &self.test.node,
                        &mut self.pre_render_cache,
                        vec![],
                        &mut arena,
                        capacity,
                    )
                    .unwrap();

                // SAFETY: The `create_window_with_gl()` above makes the GL context that it
                // creates current, and this same context is used to create the Renderer. The
                // context remains current during the entire run of the program (note that
                // `EventLoop::run_app()` hijacks the calling thread, rather than spawning a new one).
                unsafe {
                    self.impeller_renderer
                        .load_additional_images(&display_list)
                        .expect("Failed to load additional images");
                    self.impeller_renderer.render(&display_list);
                }
                info!("Finished Rendering in {:?}", start.elapsed());
            }
            _ => (),
        }
    }
}

fn run_parity_debugger(test: ParityTest) -> Result<(), Error> {
    info!("Loading Figma document");
    let (header, doc) = load_figma_document(&test).expect("Failed to load figma document");

    let root_view = root_view_info(&test, &doc)?;

    info!("Creating window and context for rendering");
    let event_loop = EventLoop::new()
        .map_err(|err| Error::from(format!("Failed to create event loop: {:?}", err)))?;
    // Window has to be returned as it is destructed on `drop`.
    let (_window, gl_surface, gl_context) =
        create_window_with_gl(&event_loop, root_view.width as u32, root_view.height as u32)?;

    info!("Initializing Impeller");

    let (mut impeller_renderer, layout_helper) = setup_impeller_renderer(gl_surface, gl_context)?;
    load_resources_from_doc(&mut impeller_renderer, &doc)?;

    info!("Starting Parity Debugger for document {:?}", header.id);

    let pre_render_cache = PreRenderCache::default();

    // Initialize the SquooshVariantRepository
    let squoosh_repository = SquooshVariantRepository::from_root(
        &doc,
        &test.node,
        None,
        &RenderCustomizations::default(),
    );

    let render_layout_helper: Option<Arc<Mutex<dyn LayoutHelper + Send + 'static>>> =
        if let Some(layout_helper) = layout_helper {
            Some(Arc::new(Mutex::new(layout_helper)))
        } else {
            None
        };

    let mut app = ParityApp {
        test,
        doc: &doc,
        impeller_renderer,
        render_layout_helper,
        squoosh_repository,
        pre_render_cache,
        _window,
    };

    event_loop
        .run_app(&mut app)
        .map_err(|err| Error::from(format!("Event loop error: {:?}", err)))?;

    Ok(())
}

struct RootViewInfo {
    _name: String,
    #[allow(dead_code)]
    query: NodeQuery,
    width: f32,
    height: f32,
}

fn root_view_info(test: &ParityTest, doc: &DesignComposeDefinition) -> Result<RootViewInfo, Error> {
    let Some((root_node_query, root_view)) =
        doc.views.iter().find(|(_, view)| view.name == test.node)
    else {
        return Err(Error::from("Failed to find root node in doc"));
    };

    Ok(RootViewInfo {
        _name: root_view.name.clone(),
        query: NodeQuery::decode(root_node_query)?,
        width: root_view.style().layout_style().bounding_box()?.width,
        height: root_view.style().layout_style().bounding_box()?.height,
    })
}

fn load_figma_document(
    test: &ParityTest,
) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), Error> {
    let figma_api_key =
        env::var("FIGMA_ACCESS_TOKEN").expect("No FIGMA_ACCESS_TOKEN env variable.");

    let mut doc = dc_figma_import::Document::new(
        &figma_api_key,
        test.doc_id.to_string(),
        /* version_id= */ String::new(),
        &dc_figma_import::ProxyConfig::None,
        None,
    )
    .map_err(|err| {
        Error::Msg(format!("Error loading document: {:?}. Error: {:?}", test.doc_id, err))
    })?;

    // Save the doc to the cache dir
    let mut error_list = Vec::new();
    // Convert the requested nodes from the Figma doc.
    let views_import = doc
        .nodes(
            &[test.node].iter().map(NodeQuery::name).collect(),
            &Vec::new(),
            &mut error_list,
            HiddenNodePolicy::Skip,
        )
        .map_err(|err| {
            Error::Msg(format!("Error loading document: {:?}. Error: {:?}", test.doc_id, err))
        })?;

    for error in error_list {
        warn!("Figma conversion Warning: {error}");
    }
    // Build the serializable doc structure
    info!("Downloaded document");
    info!("  DC Version: {}", DesignComposeDefinitionHeader::current_version());
    info!("  Doc ID: {}", doc.get_document_id());
    info!("  Version: {}", doc.get_version());
    info!("  Name: {}", doc.get_name());
    info!("  Last Modified: {}", doc.last_modified().clone());

    // Transform the views map into the correct format.
    let mut views = HashMap::new();
    for view in views_import.into_iter() {
        views.insert(view.0.encode(), view.1);
    }

    let doc_header = DesignComposeDefinitionHeader {
        dc_version: DesignComposeDefinitionHeader::current_version(),
        id: doc.get_document_id(),
        response_version: doc.get_version(),
        name: doc.get_name(),
        last_modified: doc.last_modified().clone(),
        ..Default::default()
    };
    let doc_def = DesignComposeDefinition {
        views,
        component_sets: doc.component_sets().clone(),
        images: doc.encoded_image_map().into(),
        variable_map: Some(doc.build_variable_map()).into(),
        ..Default::default()
    };
    Ok((doc_header, doc_def))
}
