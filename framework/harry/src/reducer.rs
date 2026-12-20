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

use crate::pre_renderer::PreRenderer;
use crate::presentation::{Presenter, UiUpdateRequestTimer};
use crate::side_effects::SideEffects;
use crate::state::{FigmaDocumentLoader, StateAction};
use customizations::render_customizations::RenderCustomizations;
use crate::pre_renderer::pass_timing;
use customizations::{AnimationSpec, CustomizationProvider, UpdatePolicy};
use har_platform_api::commlib::api::{DocumentSwitch, DocumentUpdate, GenericResponse};
use std::collections::HashMap;

use har_platform_api::error::Error;
use har_platform_api::looper::{
    DisplayId, ImageKeyMap, LayoutHelperManager, RenderBudget, RenderToken, ViewDescriptor,
    ViewDescriptors,
};
use har_platform_api::looper::{LayoutHelper, LooperMessage};
use har_platform_api::utils::channel_ext::IterAvailable;

use crate::document::{check_path_traversal, deserialize_header_and_document};
use crate::pre_render_cache::PreRenderCache;
use crate::ui_model::HarUiModel;
use dc_bundle::definition::NodeQuery;
use dc_bundle::design_compose_definition::{
    DesignComposeDefinition, DesignComposeDefinitionHeader,
};
use har_monitoring::fps_monitor::FpsMonitor;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_monitoring::har_performance_monitor::Renderer;
use har_platform_api::commlib::responder::{ChannelResponder, Responder};

use har_platform_api::user_input::UserInputEvent;

/// Configurations for the memory and queuing budget of the frame rendering pipeline.
#[derive(Clone, Copy, Debug)]
pub struct RenderBudgetConfig {
    /// Maximum number of frames that can be "in flight" (queued in the looper
    /// but not yet finished rendering).
    /// If 0, no budget/backpressure is applied.
    pub render_ahead_budget: usize,
    /// Maximum memory capacity allocated per token's bump allocator in kilobytes.
    pub render_budget_memory_kb: usize,
    /// Optional memory threshold in kilobytes above which physical memory pages are lazy-freed
    /// back to the OS via `madvise(MADV_FREE)` when render tokens are recycled.
    /// If `None`, defaults to 4 MiB (4096 KB).
    pub render_budget_madvise_threshold_kb: Option<usize>,
}

impl Default for RenderBudgetConfig {
    fn default() -> Self {
        Self {
            render_ahead_budget: 2,
            render_budget_memory_kb: 65536, // 64 MiB
            render_budget_madvise_threshold_kb: None,
        }
    }
}

use log::{debug, error, info, trace, warn};
use std::fmt::Debug;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::thread::JoinHandle;
use std::time::Instant;
use task_scheduler::TaskScheduler;

/// Executes the action on the state.
/// Returns a set of side-effects as they were requested by the reducers. The caller can optionally
/// handle the side-effects.
pub fn reducer<StateType, CustomType, ActionType: StateAction<StateType, CustomType>>(
    state: &mut StateType,
    action: ActionType,
) -> Vec<SideEffects<CustomType>> {
    let mut side_effects = Vec::new();
    action.apply(state, &mut side_effects);
    side_effects
}

/// Internal Actions type that supports customer defined actions
/// (CustomActions).
#[derive(Debug)]
pub enum Actions<CustomActionsType> {
    /// Saves and loads a document with the specified serialized doc update
    SaveAndLoadDocument(DocumentUpdate, ChannelResponder<GenericResponse>),
    /// Swaps the document with another.
    SwapDocument(DocumentSwitch, ChannelResponder<GenericResponse>),
    /// Triggers a state change event without changing the state.
    Refresh,
    /// Tells the reducer to stop receiving and complete its thread. When the
    /// reducer is dropped, all owned channels, including the Looper's
    /// sender will be dropped. This will make the Looper complete its main
    /// loop and shut down all renderers/windows.
    Exit,
    /// Requests the UI thread to dispatch a user input event.
    PerformUserInputEvent(UserInputEvent),
    /// Registers a sender for an external renderer to receive customizations
    /// directly.
    RegisterExternalCustomizationReceiver(String, Sender<Arc<dyn CustomizationProvider>>),
    /// Unregisters a sender for an external renderer.
    UnregisterExternalCustomizationReceiver(String),
    /// The custom actions can be sent to the reducer.
    CustomAction(CustomActionsType),
    /// Frame rendering completed.
    /// - The render token being returned to the budget.
    FrameComplete(RenderToken),
}

/// Generic converter from CustomActionsType to Actions<CustomActionsType>.
/// This allows passing the custom actions enum as a function pointer.
/// Example: `VehicleDataSource::new(reducer.action_tx(),
/// UpdateVehicleStateAction);`
impl<T> From<T> for Actions<T> {
    fn from(custom_action: T) -> Self {
        Actions::CustomAction(custom_action)
    }
}

impl<StateType, CustomSideEffectsType: Send, CustomActionsType>
    StateAction<StateType, CustomSideEffectsType> for Actions<CustomActionsType>
where
    CustomSideEffectsType: Send,
    CustomActionsType: StateAction<StateType, CustomSideEffectsType>,
{
    fn apply(
        &self,
        state: &mut StateType,
        side_effects: &mut Vec<SideEffects<CustomSideEffectsType>>,
    ) {
        match self {
            Actions::Refresh => {
                // Does not change the state
            }
            Actions::SaveAndLoadDocument(doc_update, responder) => {
                info!(
                    "Document save and loaded requested for document id: {}",
                    doc_update.document_id
                );
                side_effects
                    .push(SideEffects::SaveAndLoadDocument(doc_update.clone(), responder.clone()));
            }
            Actions::SwapDocument(document_switch, responder) => {
                info!(
                    "Document swap requested. New document id: {:?}",
                    document_switch.document_id
                );
                side_effects
                    .push(SideEffects::SwapDocument(document_switch.clone(), responder.clone()));
            }

            Actions::CustomAction(custom_action) => {
                // Process any customer specified actions.
                custom_action.apply(state, side_effects);
            }

            Actions::Exit => {
                // Ignore here
            }

            Actions::PerformUserInputEvent(_user_input_event) => {
                // Ignore here. This action does not change the application
                // state but has effect on the looper. The
                // looper should dispatch this event as if it was a user input
                // on the rendered frame/display.
            }
            Actions::RegisterExternalCustomizationReceiver(_, _) => {
                // Ignore here. This action is processed directly in
                // process_action_batch.
            }
            Actions::UnregisterExternalCustomizationReceiver(_) => {
                // Ignore here. This action is processed directly in
                // process_action_batch.
            }
            Actions::FrameComplete(_) => {
                // Ignore here
            }
        }
    }
}

/// A reducer implementation that uses separate application state and ui model
/// types.
/// * `StateType`: The type of the application state
/// * `CustomActionsType`: The type of the custom application-level actions
/// * `UiModelType`: The type representing the ui model.
/// * `CustomSideEffectsType`: The type of the application defined side-effects.
pub struct DefaultReducer<
    StateType,
    CustomActionsType: Send,
    UiModelType: HarUiModel,
    CustomSideEffectsType: Send,
    PerformanceMonitor: HarPerformanceMonitor,
    RenderingLayoutHelperManager: LayoutHelperManager + Send,
> {
    action_tx: Sender<Actions<CustomActionsType>>,
    action_rx: Option<Receiver<Actions<CustomActionsType>>>,
    side_effects_tx: Sender<CustomSideEffectsType>,
    state: StateType,
    model: UiModelType,

    default_animation_spec: Option<AnimationSpec>,

    /// The displays this reducer renders to.
    pub displays: Vec<DisplayId>,
    performance_monitor: Option<PerformanceMonitor>,
    layout_helper_manager: Option<RenderingLayoutHelperManager>,
    squoosh_variant_repository: Option<squoosh::repository::SquooshVariantRepository>,
    external_customizations_receivers: HashMap<String, Sender<Arc<dyn CustomizationProvider>>>,
    render_budget: RenderBudget,
    is_dirty: bool,
}

impl<
        StateType,
        CustomActionsType,
        UiModelType,
        CustomSideEffectsType,
        PerformanceMonitor,
        RenderingLayoutHelperManager,
    >
    DefaultReducer<
        StateType,
        CustomActionsType,
        UiModelType,
        CustomSideEffectsType,
        PerformanceMonitor,
        RenderingLayoutHelperManager,
    >
where
    StateType: 'static + Send,
    CustomActionsType: 'static + Send + Debug + StateAction<StateType, CustomSideEffectsType>,
    UiModelType: 'static + Send + HarUiModel,
    CustomSideEffectsType: 'static + Send,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    RenderingLayoutHelperManager: 'static + LayoutHelperManager + Send,
{
    /// Creates a reducer that uses the given application state and ui model for
    /// its lifetime. The processed actions can return side effects through
    /// a channel.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: StateType,
        model: UiModelType,
        side_effects_tx: Sender<CustomSideEffectsType>,
        display_ids: Vec<DisplayId>,
        tx: Sender<Actions<CustomActionsType>>,
        rx: Receiver<Actions<CustomActionsType>>,
        default_animation_spec: Option<AnimationSpec>,
        performance_monitor: Option<PerformanceMonitor>,
        layout_helper_manager: Option<RenderingLayoutHelperManager>,
        render_ahead_budget: usize,
    ) -> Self {
        Self::new_with_budget_limits(
            state,
            model,
            side_effects_tx,
            display_ids,
            tx,
            rx,
            default_animation_spec,
            performance_monitor,
            layout_helper_manager,
            RenderBudgetConfig { render_ahead_budget, ..Default::default() },
        )
    }

    /// Creates a reducer with specified memory budget limit configurations.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_budget_limits(
        state: StateType,
        model: UiModelType,
        side_effects_tx: Sender<CustomSideEffectsType>,
        display_ids: Vec<DisplayId>,
        tx: Sender<Actions<CustomActionsType>>,
        rx: Receiver<Actions<CustomActionsType>>,
        default_animation_spec: Option<AnimationSpec>,
        performance_monitor: Option<PerformanceMonitor>,
        layout_helper_manager: Option<RenderingLayoutHelperManager>,
        budget_config: RenderBudgetConfig,
    ) -> Self {
        DefaultReducer {
            action_tx: tx,
            action_rx: Some(rx),
            state,
            model,
            side_effects_tx,
            displays: display_ids,
            default_animation_spec,
            performance_monitor,
            layout_helper_manager,
            squoosh_variant_repository: None,
            external_customizations_receivers: HashMap::new(),
            render_budget: RenderBudget::new_with_madvise_threshold(
                budget_config.render_ahead_budget,
                budget_config.render_budget_memory_kb * 1024,
                budget_config.render_budget_madvise_threshold_kb.map(|kb| kb * 1024),
            ),
            is_dirty: false,
        }
    }

    /// Returns a Sender that can be used to send actions to this reducer
    pub fn action_tx(&self) -> Sender<Actions<CustomActionsType>> {
        self.action_tx.clone()
    }

    /// Executes the reducer thread and consumes self.
    /// * `looper_tx`: The channel to send display lists to render on the UI
    /// * `load_figma_document`: The function that can load figma documents by
    ///   id.
    pub fn execute<
        PresenterType: Presenter<StateType, UiModelType>,
        DocumentLoader: 'static + Send + FigmaDocumentLoader,
    >(
        self,
        looper_tx: Sender<LooperMessage>,
        document_loader: DocumentLoader,
    ) -> JoinHandle<()> {
        // This thread runs the reducer, applies customization then sends the display
        // list to the looper.
        thread::spawn(move || {
            self.run_loop::<PresenterType, DocumentLoader>(looper_tx, document_loader)
        })
    }

    /// The main execution loop of the reducer thread.
    ///
    /// Orchestrates action processing, model presentation, rendering, and frame
    /// broadcasting to the looper. It also manages performance monitoring
    /// and FPS tracking.
    fn run_loop<
        PresenterType: Presenter<StateType, UiModelType>,
        DocumentLoader: 'static + Send + FigmaDocumentLoader,
    >(
        mut self,
        looper_tx: Sender<LooperMessage>,
        document_loader: DocumentLoader,
    ) {
        let mut fps_monitor = FpsMonitor::new("reducer");
        let mut ui_update_timer =
            UiUpdateRequestTimer::new(TaskScheduler::default(), self.action_tx());

        let mut waits = pass_timing::WaitTimer::default();
        let mut new_doc_available = false;
        let mut current_doc: Option<Arc<DesignComposeDefinition>> = None;
        // Per-display caches for rendering state, including previously rendered trees
        // and structural cache for optimization. Each entry is a `PreRenderCache`.
        let mut pre_render_caches: HashMap<DisplayId, PreRenderCache> = HashMap::new();

        let mut layout_helper_instance = self
            .layout_helper_manager
            .as_ref()
            .and_then(|factory| factory.new_layout_helper().ok())
            .map(|layout_helper| Arc::new(Mutex::new(layout_helper)));
        let available_iterator =
            IterAvailable::from(self.action_rx.take().expect("Must have a receiver at start."));
        // Iterate the actions channel
        // Process all pending actions before creating a display list.
        'receiver: for action_lists in available_iterator {
            let mut state_changed = false;
            // Process the batch of actions.
            match self.process_action_batch(
                action_lists,
                &document_loader,
                &looper_tx,
                &mut state_changed,
            ) {
                Ok((should_exit, doc_opt)) => {
                    if should_exit {
                        info!("Requested to stop processing actions.");
                        break 'receiver;
                    }
                    if let Some(new_doc) = doc_opt {
                        debug!("A document switch available.");
                        new_doc_available = true;
                        // The previous document is a tree of every view of the design: freeing
                        // a large one takes longer than many frames. This thread has the first
                        // frame of the new document to produce, so another thread frees it.
                        if let Some(previous) = current_doc.replace(new_doc.clone()) {
                            drop_in_background(previous);
                        }
                        pre_render_caches.clear();
                        if let Some(helper_manager) = &self.layout_helper_manager {
                            if let Err(e) = helper_manager.clear_fonts() {
                                log::error!(
                                    "Failed to clear fonts in layout helper manager: {:?}",
                                    e
                                );
                            }
                        }
                        // Initialize the SquooshVariantRepository for all display roots.
                        let mut repository = squoosh::repository::SquooshVariantRepository::new(
                            self.default_animation_spec.clone(),
                        );
                        for display_id in &self.displays {
                            if let Some(root_node_name) =
                                self.model.get_root_node(display_id.get_raw_id())
                            {
                                repository.extend_from_root(
                                    &new_doc,
                                    &root_node_name,
                                    &RenderCustomizations::default(),
                                );
                            }
                        }
                        self.squoosh_variant_repository = Some(repository);
                    }
                }
                Err(err) => {
                    error!("Error processing actions: {:?}", err);
                    return;
                }
            }

            if state_changed {
                self.is_dirty = true;
            }
            if self.is_dirty {
                waits.dirty();
            }

            // We can only render if there is a document available. Skip otherwise, but keep
            // going.
            if let Some(doc) = &current_doc {
                // Only render if dirty AND we can acquire a token
                if self.is_dirty {
                    if let Some(render_token) = self.render_budget.try_acquire_render_token() {
                        self.is_dirty = false;
                        waits.frame_starts();
                        // Present the application state on the UI model
                        PresenterType::present(&mut self.model, &self.state);
                        pass_timing::part_done(pass_timing::Part::Present);

                        // Start a new frame token for performance monitoring and FPS tracking.
                        let mut fps_token = fps_monitor.frame_start();
                        fps_token.render_started();

                        // In the reduction process, after actions are applied and the UI model is
                        // updated, this block performs the actual rendering. It translates
                        // the UI model into display lists for each display, which are then
                        // broadcast to the looper.
                        // TODO(353766305): Pass the instant to the presenter too.
                        let now = Instant::now();
                        let mut current_update_policy = None;
                        let capacity = render_token.bump_capacity();
                        let mut view_descriptors = render_token
                            .try_with_view_descriptors(|bump| {
                                self.render_displays(
                                    doc,
                                    &mut pre_render_caches,
                                    &mut layout_helper_instance,
                                    now,
                                    bump,
                                    capacity,
                                    &mut current_update_policy,
                                )
                            })
                            // If bump allocation fails, the frame cannot be generated. In a
                            // safety-critical display system, continuing with a missing or
                            // corrupted frame is unacceptable. We notify the looper to perform an
                            // orderly exit, then panic to fail fast and trigger supervisor health
                            // monitoring recovery.
                            .unwrap_or_else(|(_, e)| {
                                let _ = looper_tx.send(LooperMessage::Exit);
                                panic!("Render budget bump allocation failed: {:?}", e);
                            });
                        let update_policy = current_update_policy;
                        // An animation runs: the frame after this one is made at once, and
                        // the looper leaves a redraw of this one to it.
                        view_descriptors.set_next_frame_follows(matches!(
                            update_policy,
                            Some(UpdatePolicy::NextFrame)
                        ));

                        // Notify the looper about a new frame available.
                        let result = self.broadcast_frame(
                            doc,
                            view_descriptors,
                            &looper_tx,
                            new_doc_available,
                        );

                        waits.frame_sent();
                        if result.is_ok() {
                            new_doc_available = false;
                            if let Some(update_policy) = update_policy {
                                // Send the refresh action if the update policy requires it.
                                ui_update_timer.request_update(update_policy, || Actions::Refresh);
                            }
                        } else {
                            error!("Cannot send message to the looper: {:?}", result.err());
                            return;
                        }

                        fps_token.render_finished();
                        fps_monitor.complete_frame(fps_token);
                    }
                }
            }
        }
        info!("Reducer thread completed.");
    }

    /// Processes a batch of actions received from the action channel.
    ///
    /// This includes filtering out redundant refresh actions, handling exit
    /// signals, dispatching user input events directly to the looper, and
    /// applying state-changing actions that may result in a new document
    /// being loaded.
    ///
    /// Returns a tuple containing:
    /// - `should_exit`: boolean indicating if the reducer should stop.
    /// - `new_doc`: Option containing a new document if one was loaded.
    fn process_action_batch(
        &mut self,
        mut action_lists: Vec<Actions<CustomActionsType>>,
        document_loader: &impl FigmaDocumentLoader,
        looper_tx: &Sender<LooperMessage>,
        state_changed: &mut bool,
    ) -> Result<(bool, Option<Arc<DesignComposeDefinition>>), Error> {
        let mut should_exit = false;
        let mut new_doc = None;

        // TODO: Add some kind of a limit to the max number of action we process before
        // rendering.
        if action_lists.len() > 1 {
            trace!("processing more than one actions: {:?}", action_lists.len());

            let mut has_refresh = false;

            // 1. Filter in-place.
            action_lists.retain(|action| {
                if !matches!(action, Actions::Refresh) {
                    return true; // Keep non-refresh actions
                }
                has_refresh = true;
                false
            });

            // 2. Handle the specific logic case.
            // If there was a Refresh action, add it to the output.
            // This strictly does NOT allocate because we just cleared space in the vector.
            if has_refresh {
                action_lists.push(Actions::Refresh);
            }
        }

        for action in action_lists {
            if let Actions::FrameComplete(render_token) = action {
                self.render_budget.return_render_token(render_token);
            } else {
                if let Some(monitor) = self.performance_monitor.as_ref() {
                    if let Err(err) = monitor.increment_action_processed() {
                        warn!("Error occurred incrementing action metrics. {:?}", err)
                    }
                }
                if let Actions::Exit = action {
                    should_exit = true;
                    if let Err(err) = looper_tx.send(LooperMessage::Exit) {
                        warn!("Cannot send exit message to looper: {err:?}");
                    }
                    break;
                }
                if let Actions::PerformUserInputEvent(input_event) = action {
                    if let Err(err) =
                        looper_tx.send(LooperMessage::DispatchUserInputEvent(input_event))
                    {
                        warn!("Cannot dispatch input event: {err:?}");
                    }
                    continue;
                }
                if let Actions::RegisterExternalCustomizationReceiver(context_id, sender) = action {
                    self.external_customizations_receivers.insert(context_id, sender);
                    continue;
                }
                if let Actions::UnregisterExternalCustomizationReceiver(context_id) = action {
                    self.external_customizations_receivers.remove(&context_id);
                    continue;
                }
                *state_changed = true;
                let result = self.process_action(action, document_loader)?;
                if let Some(doc) = result {
                    new_doc = Some(doc);
                }
            }
        }

        Ok((should_exit, new_doc))
    }

    /// Processes one single action. An optional document is returned to
    /// indicate a document swap. An error is returned when there is a
    /// problem sending or receiving messages. In this case the processing
    /// will be aborted and the reducer should shut down.
    fn process_action(
        &mut self,
        action: Actions<CustomActionsType>,
        document_loader: &impl FigmaDocumentLoader,
    ) -> Result<Option<Arc<DesignComposeDefinition>>, Error> {
        // We can process the action without the doc.
        let side_effects: Vec<SideEffects<CustomSideEffectsType>> =
            reducer(&mut self.state, action);

        let mut document = None;
        for side_effect in side_effects {
            match side_effect {
                // Update the document
                SideEffects::SwapDocument(document_switch, mut responder) => {
                    let document_id = document_switch.document_id.clone();
                    if let Err(err) = check_path_traversal(document_id.as_str()) {
                        error!("Error processing request: {:?}", err);
                        // Skip processing this message if there was an error.
                        continue;
                    }
                    info!("[SwapDocument] Switching document to {:?}", document_id);
                    // Try to load the document and send result back to the caller.
                    let swap_document_result = match document_loader.load_document(&document_id) {
                        Ok((_, new_serialized_doc)) => {
                            document = Some(Arc::new(new_serialized_doc));
                            self.update_performance_monitor_document(document_id.as_str());
                            GenericResponse::Ok
                        }
                        Err(err) => {
                            warn!("Error processing document switch request: {:?}", err);
                            GenericResponse::ErrorProcessingRequest
                        }
                    };

                    if let Err(err) = responder.send(swap_document_result.clone()) {
                        warn!("Cannot send response to document switch request: {:?}", err);
                    } else {
                        info!("Document switch processed with result: {:?}", swap_document_result);
                    }
                }
                SideEffects::Custom(custom) => {
                    if let Err(err) = self.side_effects_tx.send(custom) {
                        // Stops this thread if the side effects channel is closed.
                        error!("Cannot send side effect: {}", err);
                        return Err(Error::Msg(format!("Error delivering message: {:?}", err)));
                    }
                }
                SideEffects::SaveAndLoadDocument(doc_data, mut responder) => {
                    info!(
                        "Received new Document {}, size: {}",
                        doc_data.document_id,
                        doc_data.bytes.len()
                    );
                    let id = doc_data.document_id.as_str();
                    // Make sure we are not processing a malicious request.
                    if let Err(err) = check_path_traversal(id) {
                        error!("Error processing request: {:?}", err);
                        // Skip processing this message if there was an error.
                        continue;
                    }
                    let result = match deserialize_header_and_document(&doc_data.bytes) {
                        Ok((header, doc)) => {
                            if header.dc_version != DesignComposeDefinitionHeader::current_version()
                            {
                                error!(
                                    "Cannot save document: Wrong DC version. Received document \
                                     version: {} Local version:{}",
                                    header.dc_version,
                                    DesignComposeDefinitionHeader::current_version()
                                );
                                GenericResponse::ErrorProcessingRequest
                            } else if let Err(err) =
                                document_loader.save_document(id, &header, &doc)
                            {
                                error!("Error saving document: {:?}", err);
                                GenericResponse::ErrorProcessingRequest
                            } else {
                                debug!("Document {} saved successfully.", id);
                                document = Some(Arc::new(doc));
                                GenericResponse::Ok
                            }
                        }
                        Err(e) => {
                            error!("Cannot deserialize document: {:?}", e);
                            GenericResponse::ErrorProcessingRequest
                        }
                    };
                    if let Err(err) = responder.send(result.clone()) {
                        warn!(
                            "Cannot notify caller of a doc update result {:?}: {:?}",
                            result, err
                        );
                    }
                }
            }
        }

        Ok(document)
    }

    /// Generates display lists for all configured displays.
    ///
    /// This method iterates through each display, updates the layout helper,
    /// applies customizations from the UI model, and uses the `PreRenderer`
    /// to produce a `ViewDescriptor` containing the display list.
    ///
    /// Returns a vector of `ViewDescriptor`s and the combined `UpdatePolicy`
    /// (soonest refresh).
    // Allowed: Private helper method; wrapping parameters in a struct would require
    // complex generic and lifetime annotations for a single call site.
    #[allow(clippy::too_many_arguments)]
    fn render_displays<'bump>(
        &mut self,
        doc: &Arc<DesignComposeDefinition>,
        pre_render_caches: &mut HashMap<DisplayId, PreRenderCache>,
        layout_helper_instance: &mut Option<Arc<Mutex<impl LayoutHelper + Send + 'static>>>,
        now: Instant,
        bump: &mut rustutils::bump::Bump<'bump>,
        bump_capacity: usize,
        update_policy: &mut Option<UpdatePolicy>,
    ) -> Result<rustutils::bump::VecRef<'bump, ViewDescriptor<'bump>>, rustutils::bump::AllocError>
    {
        let mut view_descriptors = bump.alloc_vec(self.displays.len())?;

        // Iterate through all displays and produce the display lists we send to render.
        for display_id in &self.displays {
            let root_node_name = self.model.get_root_node(display_id.get_raw_id());
            if let Some(root_node_name) = root_node_name {
                let latency_token = self
                    .performance_monitor
                    .as_ref()
                    .map(|monitor| {
                        monitor.rendering_token(&Renderer::DisplayId(display_id.get_raw_id()))
                    })
                    // If there was an error getting token, this is ignored.
                    .and_then(|result| result.ok());
                let pre_render_cache = pre_render_caches.entry(*display_id).or_default();

                if let (Some(helper_manager), Some(helper_mutex)) =
                    (self.layout_helper_manager.as_ref(), layout_helper_instance.as_mut())
                {
                    let mut helper =
                        helper_mutex.lock().expect("Unable to access layout helper for updating.");
                    if let Err(err) = helper_manager.update_helper_if_needed(&mut *helper) {
                        log::error!("Error updating layout helper {:?}", err);
                    }
                }

                // Gather the set of customizations from the UiModel for this frame,
                // based on the current app state.
                let mut customizations = RenderCustomizations::new();
                let requested_updates = self.model.apply(&mut customizations);

                // Add debug outlines
                self.model.apply_debug_outlines(&mut customizations);
                pass_timing::part_done(pass_timing::Part::Apply);

                // The customizations are generated from the model state which is global,
                // so they are identical for all displays. We only send them once (on the
                // first display) to avoid sending duplicate updates to external renderers.
                // Without an external renderer nobody reads the copy, so none is made.
                if self.displays.first() == Some(display_id)
                    && !self.external_customizations_receivers.is_empty()
                {
                    let external_customizations: Arc<dyn CustomizationProvider> =
                        Arc::new(customizations.clone());
                    self.external_customizations_receivers.retain(|context_id, sender| {
                        if let Err(e) = sender.send(external_customizations.clone()) {
                            log::warn!(
                                "External renderer {} disconnected, removing receiver: {:?}",
                                context_id,
                                e
                            );
                            false
                        } else {
                            true
                        }
                    });
                }

                pass_timing::part_done(pass_timing::Part::External);
                // Get the set of design tokens and variables from the model.
                let design_tokens_and_variables = self.model.get_design_tokens_and_variables();
                let local_variable_collection = self.model.get_local_variable_collection();
                let localizer = self.model.get_localized_content_provider();

                // Generate the display list for the next frame.
                let render_layout_helper: Option<Arc<Mutex<dyn LayoutHelper + Send + 'static>>> =
                    if let Some(helper) = &layout_helper_instance {
                        Some(helper.clone())
                    } else {
                        None
                    };

                let mut pre_renderer = PreRenderer::new(
                    now,
                    doc,
                    &self.default_animation_spec,
                    design_tokens_and_variables,
                    customizations,
                    local_variable_collection,
                    localizer,
                    render_layout_helper,
                    self.squoosh_variant_repository
                        .as_mut()
                        .expect("SquooshVariantRepository should be initialized"),
                    pre_render_cache.baseline_cache.clone(),
                );

                pass_timing::part_done(pass_timing::Part::Setup);
                let (dl, new_policy) = pre_renderer.render(
                    &root_node_name,
                    pre_render_cache,
                    requested_updates,
                    bump,
                    bump_capacity,
                )?;
                pass_timing::part_done(pass_timing::Part::Render);
                drop(pre_renderer);
                pass_timing::part_done(pass_timing::Part::Drop);

                // Collect the per-display view descriptor, to be sent for rendering in
                // a batch.
                view_descriptors
                    .push(ViewDescriptor::new(*display_id, dl, latency_token))
                    .map_err(|_| rustutils::bump::AllocError)?;

                // Different displays may have requested different update policies.
                // Select the one that is the 'soonest' and schedule it.
                // This makes sure we will update the screen regardless of incoming
                // triggers.
                *update_policy = Some(if let Some(existing_policy) = *update_policy {
                    new_policy.min(existing_policy)
                } else {
                    new_policy
                });
            }
        }
        Ok(view_descriptors)
    }

    /// Sends the rendered frame data to the looper.
    ///
    /// If a new document was just loaded, it also collects and sends image keys
    /// required for resource loading.
    #[allow(clippy::result_large_err)]
    fn broadcast_frame(
        &self,
        doc: &Arc<DesignComposeDefinition>,
        view_descriptors: ViewDescriptors,
        looper_tx: &Sender<LooperMessage>,
        new_doc_available: bool,
    ) -> Result<(), std::sync::mpsc::SendError<LooperMessage>> {
        if new_doc_available {
            let mut image_keys_for_display = ImageKeyMap::new();
            for display_id in &self.displays {
                let root_node_name = self.model.get_root_node(display_id.get_raw_id());
                if let Some(root_node_name) = root_node_name {
                    let query = NodeQuery::name(&root_node_name);
                    if let Some(root_view) = doc.views.get(&query.encode()) {
                        let image_keys = crate::image_deps::collect_image_keys(root_view, doc);
                        image_keys_for_display.insert(*display_id, image_keys);
                    } else {
                        log::warn!(
                            "Root node '{}' not found in document for display {}",
                            root_node_name,
                            display_id,
                        );
                    }
                } else {
                    log::warn!("No root node configured for display {}", display_id);
                }
            }
            // Send a shared immutable reference to the new doc for loading resources.
            looper_tx.send(LooperMessage::DocumentAndDisplayList(
                doc.clone(),
                view_descriptors,
                image_keys_for_display,
            ))
        } else {
            // TODO: Here, we are triggering an image reload even if there was no
            // new camera image.
            looper_tx.send(LooperMessage::DisplayListAndCamera(view_descriptors))
        }
    }

    /// Signals the performance monitor that a new document has been loaded.
    fn update_performance_monitor_document(&mut self, document_id: &str) {
        if let Some(performance_monitor) = &mut self.performance_monitor {
            let result = performance_monitor.document_swapped(document_id);
            if let Err(e) = result {
                warn!("Failed to update current document on performance monitor: {:?}", e);
            }
        }
    }
}

/// Creates a callback function that notifies the reducer when a frame rendering is complete.
///
/// This helper is useful when initializing the `Looper`. The returned closure
/// matches the signature expected by `Looper::new`. It sends a
/// `Actions::FrameComplete` message to the reducer, allowing it to replenish
/// its render budget.
pub fn create_on_frame_complete_listener<CustomActionsType: Send + 'static>(
    reducer_actions_tx: Sender<Actions<CustomActionsType>>,
) -> Box<dyn Fn(RenderToken) + Send + Sync + 'static> {
    Box::new(move |token| {
        if let Err(e) = reducer_actions_tx.send(Actions::FrameComplete(token)) {
            warn!("Failed to send frame complete action to reducer: {:?}", e);
        }
    })
}

/// Converts User input events to actions.
#[derive(Clone)]
pub struct InputDispatcherCallback<CustomActionsType> {
    tx: Sender<Actions<CustomActionsType>>,
}
impl<CustomActionsType> InputDispatcherCallback<CustomActionsType> {
    /// Creates a new instance of the input handler.
    /// - `tx`: The sender for actions.
    pub fn new(tx: Sender<Actions<CustomActionsType>>) -> Self {
        Self { tx }
    }

    /// Processes an input by converting it to an action and send it to the
    /// reducer.
    /// - `event`: The event to process
    pub fn process_input(&self, event: UserInputEvent) {
        if let Err(err) = self.tx.send(Actions::PerformUserInputEvent(event)) {
            warn!("Error dispatching user input event to the looper: {err:?}");
        }
    }
}

/// Drops `value` on a thread of its own and returns at once: for a value whose drop takes
/// long, on a thread that has a frame to produce. Without a thread to give it to, the value
/// is dropped here.
fn drop_in_background<T: Send + 'static>(value: T) {
    // A closure that could not be spawned is dropped inside `spawn`, with the value, on this
    // thread.
    if let Err(err) = thread::Builder::new().name("harry-drop".into()).spawn(move || drop(value)) {
        warn!("Cannot spawn a thread to drop a value, it was dropped here: {err:?}");
    }
}

#[cfg(test)]
mod drop_in_background_tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread::ThreadId;
    use std::time::Duration;

    /// Says on which thread it is dropped.
    struct Told(Sender<ThreadId>);

    impl Drop for Told {
        fn drop(&mut self) {
            let _ = self.0.send(thread::current().id());
        }
    }

    #[test]
    fn a_value_is_dropped_on_another_thread() {
        let (tx, rx) = channel();
        drop_in_background(Told(tx));
        let dropped_on = rx.recv_timeout(Duration::from_secs(5)).expect("the value is dropped");
        assert_ne!(dropped_on, thread::current().id());
    }
}

#[cfg(test)]
mod reducer_tests {
    use crate::document::{load_serialized_design_doc, serialize_header_and_document};
    use crate::presentation::Presenter;
    use crate::side_effects::SideEffects;
    use crate::state::{FigmaDocumentLoader, StateAction};
    use customizations::{DesignDocument, DesignDocumentRoot, UpdatePolicy};

    use har_platform_api::error::Error;
    use har_platform_api::looper::{
        DisplayId, LayoutHelper, LayoutHelperManager, LooperMessage, ViewDescriptor,
    };

    use crate::reducer::reducer_tests::MySideEffects::FooBarSideEffect;
    use crate::reducer::{Actions, DefaultReducer};
    use customizations::render_customizations::RenderCustomizations;
    use har_ui_model_derive::HarUiModel;
    use har_ui_model_derive::NoDesignTokensOrVariables;

    use dc_bundle::design_compose_definition::{
        DesignComposeDefinition, DesignComposeDefinitionHeader,
    };
    use display_list::{DisplayListAppearance, DisplayListEntry};
    use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
    use har_platform_api::commlib::api::{DocumentSwitch, DocumentUpdate, GenericResponse};
    use har_platform_api::commlib::responder::ChannelResponder;
    use log::info;
    use std::sync::mpsc::channel;
    use std::time::Duration;
    // Re-exposes crate as "harry" for proc-macro compatibility.
    // TODO: see if there's some better way of including this.
    use crate as harry;

    #[derive(Debug)]
    pub enum MyActions {
        FooBarAction,
    }
    impl StateAction<MyState, MySideEffects> for MyActions {
        fn apply(&self, state: &mut MyState, side_effects: &mut Vec<SideEffects<MySideEffects>>) {
            match self {
                MyActions::FooBarAction => {
                    state.some_value = "FooBarAction".to_string();
                    side_effects.push(SideEffects::Custom(FooBarSideEffect));
                }
            }
        }
    }

    pub struct MyState {
        some_value: String,
    }
    impl MyState {
        pub fn new(some_value: String) -> Self {
            MyState { some_value }
        }
    }

    #[derive(Default, HarUiModel, NoDesignTokensOrVariables)]
    pub struct MyUiModel {
        some_text: String,
        /// The frames for which the model still asks for the next one at once, as a
        /// customizer does while its animation runs.
        animating_frames: u32,
    }
    impl DesignDocument for MyUiModel {
        fn apply(&mut self, customizations: &mut RenderCustomizations) -> Vec<UpdatePolicy> {
            // In release builds, node names are only available for interactive nodes.
            // Setting the root nodes interactive enforces we can find them by name in the
            // Vec<DisplayListEntry> list that is produced for rendering.
            customizations.set_interactive("root_node_1", true);
            customizations.set_interactive("root_node_2", true);
            customizations.set_interactive("#my_text", true);
            customizations.set_text_content("#my_text", self.some_text.clone());
            if self.animating_frames > 0 {
                self.animating_frames -= 1;
                return vec![UpdatePolicy::NextFrame];
            }
            // The middle value is the smallest. We expect to see that returned.
            vec![
                UpdatePolicy::UpdateInMillis(Duration::from_secs(10)),
                UpdatePolicy::UpdateInMillis(Duration::from_secs(1)),
                UpdatePolicy::UpdateInMillis(Duration::from_secs(10)),
            ]
        }
    }
    impl DesignDocumentRoot for MyUiModel {
        fn get_root_node(&self, display_id: u32) -> Option<String> {
            match display_id {
                0 => Some("root_node_1".to_string()),
                1 => Some("root_node_2".to_string()),
                _ => None,
            }
        }
    }

    #[derive(Eq, PartialEq, Hash, Debug)]
    enum MySideEffects {
        FooBarSideEffect,
    }

    struct MyPresenter {}

    impl Presenter<MyState, MyUiModel> for MyPresenter {
        fn present(model: &mut MyUiModel, state: &MyState) {
            model.some_text = state.some_value.clone();
        }
    }

    struct MyPerformanceMonitor {}

    impl HarPerformanceMonitor for MyPerformanceMonitor {
        fn renderer_performance(
            &self,
            _renderer: &har_monitoring::har_performance_monitor::Renderer,
        ) -> Result<
            har_monitoring::monitoring::RendererPerformanceReport,
            har_monitoring::monitoring_error::MonitoringError,
        > {
            unimplemented!("Test utility, should not be called")
        }
        fn rendering_token(
            &self,
            _renderer: &har_monitoring::har_performance_monitor::Renderer,
        ) -> Result<
            har_monitoring::latency_tokens::resolution_token::ResolveLatencyToken,
            har_monitoring::monitoring_error::MonitoringError,
        > {
            unimplemented!("Test utility, should not be called")
        }
        fn increment_action_processed(
            &self,
        ) -> Result<(), har_monitoring::monitoring_error::MonitoringError> {
            unimplemented!("Test utility, should not be called")
        }
        fn document_swapped(
            &mut self,
            _document_id: &str,
        ) -> Result<(), har_monitoring::monitoring_error::MonitoringError> {
            unimplemented!("Test utility, should not be called")
        }
        fn get_elapsed(&self) -> Duration {
            unimplemented!("Test utility, should not be called")
        }
        fn looper_performance(
            &self,
        ) -> Result<
            har_monitoring::monitoring::HarryLooperPerformanceReport,
            har_monitoring::monitoring_error::MonitoringError,
        > {
            unimplemented!("Test utility, should not be called")
        }
        fn wait_for_first_frame(
            &self,
            _document_id: &str,
        ) -> Result<(), har_monitoring::monitoring_error::MonitoringError> {
            unimplemented!("Test utility, should not be called")
        }
    }

    struct MyLayoutHelper {}

    impl LayoutHelper for MyLayoutHelper {
        /// # Safety
        ///
        /// Unimplemented stub for testing
        unsafe fn load_font(
            &mut self,
            _fonts: Vec<har_platform_api::graphics::FontInfo>,
            _data: &'static [u8],
        ) -> Result<(), Error> {
            unimplemented!("Test utility, should not be called")
        }
        fn loaded_fonts(
            &self,
        ) -> Result<std::collections::HashSet<har_platform_api::graphics::FontInfo>, Error>
        {
            unimplemented!("Test utility, should not be called")
        }
        fn measure_appearance(
            &self,
            _appearance: &DisplayListAppearance,
        ) -> Result<Option<har_platform_api::looper::TextMeasurement>, Error> {
            unimplemented!("Test utility, should not be called")
        }
    }
    struct MyLayoutHelperManager {}

    impl LayoutHelperManager for MyLayoutHelperManager {
        fn new_layout_helper(&self) -> Result<impl LayoutHelper + 'static, Error> {
            Ok(MyLayoutHelper {})
        }

        fn update_helper_if_needed(
            &self,
            _layout_helper: &mut impl LayoutHelper,
        ) -> Result<(), Error> {
            unimplemented!("Test utility, should not be called")
        }
    }

    struct StubDocumentLoader {
        savable_document_id: Option<String>,
    }

    impl StubDocumentLoader {
        fn new() -> Self {
            StubDocumentLoader { savable_document_id: None }
        }
    }
    impl FigmaDocumentLoader for StubDocumentLoader {
        fn load_document(
            &self,
            id: &str,
        ) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), Error> {
            #[cfg(not(soong))]
            let figma_document_path = format!("{}/test-data/{}", env!("CARGO_MANIFEST_DIR"), id);
            #[cfg(soong)]
            let figma_document_path = format!("test-data/{}", id);
            let (header, doc) = load_serialized_design_doc(figma_document_path)?;

            info!("Fetched document");
            info!("  DC Version: {}", header.dc_version);
            info!("  Doc ID: {}", header.id);
            info!("  Version: {}", header.response_version);
            info!("  Name: {}", header.name);
            info!("  Last Modified: {}", &header.last_modified);

            Ok((header, doc))
        }

        fn save_document(
            &self,
            id: &str,
            _header: &DesignComposeDefinitionHeader,
            _doc: &DesignComposeDefinition,
        ) -> Result<(), Error> {
            if self.savable_document_id == Some(id.to_string()) {
                return Ok(());
            }
            Err(Error::Msg("Saving document is not supported".to_string()))
        }
    }

    /// Tests the DefaultReducer implementation
    /// To update the serialized design document artifact for this test:
    /// cargo run --bin fetch-figma-doc -- --doc-id="wW7gSPEZyClN1mCv7dOsJR" \
    /// --api-key=${FIGMA_ACCESS_TOKEN} --nodes="root_node_1"
    /// --nodes="root_node_2" \ --output crates/framework/harry/test-data/
    /// test_document
    #[test]
    fn test_reducer_receives_action_renders_2_screens() {
        let max_recv_duration = Duration::from_secs(25);
        let (side_effects_tx, side_effects_rx) = channel();
        let (looper_tx, looper_rx) = channel();

        let display1 = DisplayId::new(0);
        let display2 = DisplayId::new(1);

        let state = MyState::new("state_value".into());
        let (actions_tx, actions_rx) = channel();
        let reducer: DefaultReducer<
            MyState,
            MyActions,
            MyUiModel,
            MySideEffects,
            MyPerformanceMonitor,
            MyLayoutHelperManager,
        > = DefaultReducer::new(
            state,
            MyUiModel::default(),
            side_effects_tx,
            vec![display1, display2],
            actions_tx,
            actions_rx,
            None,
            None::<MyPerformanceMonitor>,
            None::<MyLayoutHelperManager>,
            2, // render_ahead_budget
        );

        let actions_tx = reducer.action_tx();
        let document_loader = StubDocumentLoader::new();
        let handle = reducer.execute::<MyPresenter, StubDocumentLoader>(looper_tx, document_loader);

        // Sending action before any document was loaded
        actions_tx
            .send(Actions::CustomAction(MyActions::FooBarAction))
            .expect("Cannot send action");
        // The action sent above should not cause a redraw, because we don't have
        // anything to draw yet.
        let empty_message = looper_rx.recv_timeout(max_recv_duration);
        if empty_message.is_ok() {
            panic!(
                "Document isn't loaded yet, no looper messages should be sent. Unexpected \
                 message: {:?}",
                empty_message
            );
        }

        let response =
            side_effects_rx.recv_timeout(max_recv_duration).expect("Expected a response");
        assert_eq!(
            response, FooBarSideEffect,
            "Expected to receive a FooBarSideEffect for this action"
        );

        // Send an action to swap the document.
        let (responder, _response_rx) = ChannelResponder::create_with_receiver();
        actions_tx
            .send(Actions::SwapDocument(
                DocumentSwitch { document_id: "test_document".to_string() },
                responder,
            ))
            .expect("Cannot send action");
        let looper_message =
            looper_rx.recv_timeout(max_recv_duration).expect("Expected to receive message");
        if let LooperMessage::DocumentAndDisplayList(_document, displays, _) = looper_message {
            // TODO: ID field is now in the header (not the document itself).
            //assert_eq!(document.id, "wW7gSPEZyClN1mCv7dOsJR".to_string(), "Wrong document
            // id");
            for display in displays.views().iter() {
                match display.display_id {
                    display_id if display_id == display1 => {
                        // Display1 should have a text node, with the content "foo".
                        let root = find_node(display, "root_node_1").expect("Root node not found");
                        if let DisplayListAppearance::Rect { .. } = &root.appearance {
                            // no-op
                        } else {
                            panic!("Root node is expected to be a rect in this doc.");
                        }
                        let text_node =
                            find_node(display, "#my_text").expect("Text node not found");
                        if let DisplayListAppearance::Text { text, .. } = &text_node.appearance {
                            // This is set by a customization from the ui model.
                            assert_eq!(text, "FooBarAction");
                        } else {
                            panic!(
                                "Expected a text appearance but found: {:?}.",
                                text_node.appearance
                            );
                        }
                    }
                    display_id if display_id == display2 => {
                        // Display2 only has a root node.
                        find_node(display, "root_node_2").expect("Root node not found");
                    }
                    id => panic!("Unexpected display: {:?}", id),
                }
            }
        } else {
            panic!(
                "Wrong message received. Expected a message with the loaded doc and the display \
                 list"
            );
        }

        actions_tx.send(Actions::Exit).expect("Cannot send action");

        // Wait for the reducer to complete
        handle.join().unwrap();
    }

    /// The frames of a running animation tell the looper that the next one follows, and the
    /// frame that ends it does not: the looper leaves a redraw to an announced frame
    /// (`RedrawPacer`), and must not wait for one that does not come.
    #[test]
    fn test_a_frame_of_a_running_animation_says_that_the_next_one_follows() {
        let max_recv_duration = Duration::from_secs(25);
        let (side_effects_tx, _side_effects_rx) = channel();
        let (looper_tx, looper_rx) = channel();
        let (actions_tx, actions_rx) = channel();
        let reducer: TestReducer = DefaultReducer::new(
            MyState::new("state_value".into()),
            MyUiModel { animating_frames: 2, ..Default::default() },
            side_effects_tx,
            vec![DisplayId::new(0)],
            actions_tx,
            actions_rx,
            None,
            None::<MyPerformanceMonitor>,
            None::<MyLayoutHelperManager>,
            2, // render_ahead_budget
        );
        let actions_tx = reducer.action_tx();
        let handle =
            reducer.execute::<MyPresenter, StubDocumentLoader>(looper_tx, StubDocumentLoader::new());
        let (responder, _response_rx) = ChannelResponder::create_with_receiver();
        actions_tx
            .send(Actions::SwapDocument(
                DocumentSwitch { document_id: "test_document".to_string() },
                responder,
            ))
            .expect("Cannot send action");

        // The frames come by themselves while the animation runs. The looper gives each
        // frame's token back when it has drawn the next one.
        let mut follows = Vec::new();
        for _ in 0..3 {
            let frame = match looper_rx.recv_timeout(max_recv_duration).expect("a frame") {
                LooperMessage::DocumentAndDisplayList(_, frame, _) => frame,
                LooperMessage::DisplayListAndCamera(frame) => frame,
                other => panic!("Expected a frame, got {other:?}"),
            };
            follows.push(frame.next_frame_follows());
            actions_tx
                .send(Actions::FrameComplete(frame.into_render_token()))
                .expect("Cannot send action");
        }
        assert_eq!(follows, [true, true, false], "two frames of the animation and its last one");

        actions_tx.send(Actions::Exit).expect("Cannot send action");
        handle.join().unwrap();
    }

    /// After a swap nothing keeps the previous document: the reducer hands its reference to
    /// `drop_in_background` (tested on its own for the thread it drops on), and the looper had
    /// the only other one.
    #[test]
    fn test_reducer_lets_the_previous_document_go_after_a_swap() {
        let max_recv_duration = Duration::from_secs(25);
        let (side_effects_tx, _side_effects_rx) = channel();
        let (looper_tx, looper_rx) = channel();
        let (actions_tx, actions_rx) = channel();
        let reducer: DefaultReducer<
            MyState,
            MyActions,
            MyUiModel,
            MySideEffects,
            MyPerformanceMonitor,
            MyLayoutHelperManager,
        > = DefaultReducer::new(
            MyState::new("state_value".into()),
            MyUiModel::default(),
            side_effects_tx,
            vec![DisplayId::new(0), DisplayId::new(1)],
            actions_tx,
            actions_rx,
            /*animation_spec:*/ None,
            None::<MyPerformanceMonitor>,
            None::<MyLayoutHelperManager>,
            2, // render_ahead_budget
        );
        let actions_tx = reducer.action_tx();
        let handle =
            reducer.execute::<MyPresenter, StubDocumentLoader>(looper_tx, StubDocumentLoader::new());

        let mut responses = Vec::new();
        // Swaps the document and gives the one the looper is sent with its first frame.
        let mut swap = || {
            let (responder, response_rx) = ChannelResponder::create_with_receiver();
            responses.push(response_rx);
            actions_tx
                .send(Actions::SwapDocument(
                    DocumentSwitch { document_id: "test_document".to_string() },
                    responder,
                ))
                .expect("Cannot send action");
            loop {
                let message =
                    looper_rx.recv_timeout(max_recv_duration).expect("Expected to receive message");
                let (document, frame) = match message {
                    LooperMessage::DocumentAndDisplayList(document, frame, _) => {
                        (Some(document), frame)
                    }
                    LooperMessage::DisplayList(frame)
                    | LooperMessage::DisplayListAndCamera(frame) => (None, frame),
                    _ => continue,
                };
                // As the looper does when it has drawn a frame: without its token the reducer
                // renders no further frame once its budget is used up.
                actions_tx
                    .send(Actions::FrameComplete(frame.into_render_token()))
                    .expect("Cannot send action");
                if let Some(document) = document {
                    break document;
                }
            }
        };

        let first = std::sync::Arc::downgrade(&swap());
        assert!(first.upgrade().is_some(), "the reducer draws from the first document");
        let _second = swap();
        let deadline = std::time::Instant::now() + max_recv_duration;
        while first.upgrade().is_some() {
            assert!(std::time::Instant::now() < deadline, "the first document is still alive");
            std::thread::sleep(Duration::from_millis(10));
        }

        actions_tx.send(Actions::Exit).expect("Cannot send action");
        handle.join().unwrap();
    }

    #[test]
    fn test_reducer_save_and_load_wrong_dc_version() {
        let max_recv_duration = Duration::from_secs(5);
        let (side_effects_tx, _side_effects_rx) = channel(); // Not checking side effects here
        let (looper_tx, looper_rx) = channel();
        let display1 = DisplayId::new(0);
        let state = MyState::new("initial_state".into());
        let (actions_tx, actions_rx) = channel();
        let reducer: DefaultReducer<
            MyState,
            MyActions,
            MyUiModel,
            MySideEffects,
            MyPerformanceMonitor,  // Using test mocks
            MyLayoutHelperManager, // Using test mocks
        > = DefaultReducer::new(
            state,
            MyUiModel::default(),
            side_effects_tx,
            vec![display1], // Only need one display for this test
            actions_tx,
            actions_rx,
            None, // animation_spec
            None::<MyPerformanceMonitor>,
            None::<MyLayoutHelperManager>,
            2, // render_ahead_budget
        );

        let actions_tx = reducer.action_tx();
        // We don't expect save_document to be called, so StubDocumentLoader is okay.
        // If it were called, it would panic, failing the test as intended.
        let document_loader = StubDocumentLoader::new();
        let handle = reducer.execute::<MyPresenter, StubDocumentLoader>(looper_tx, document_loader);

        // --- Craft invalid document data ---
        let header = DesignComposeDefinitionHeader {
            dc_version: DesignComposeDefinitionHeader::current_version().wrapping_add(1),
            ..Default::default()
        };

        let doc = DesignComposeDefinition::default(); // Content doesn't matter much here

        let serialized_header_and_doc =
            serialize_header_and_document(&header, &doc).expect("Failed to serialize header");

        let doc_update = DocumentUpdate {
            document_id: "invalid_version_doc".to_string(),
            bytes: serialized_header_and_doc,
        };
        // --- End crafting data ---

        // Send the action with the invalid data
        let (responder, response_rx) = ChannelResponder::create_with_receiver();
        actions_tx
            .send(Actions::SaveAndLoadDocument(doc_update, responder))
            .expect("Cannot send SaveAndLoadDocument action");

        // Assert the response indicates failure
        let response = response_rx
            .recv_timeout(max_recv_duration)
            .expect("Did not receive response from SaveAndLoadDocument action");
        assert_eq!(
            response,
            GenericResponse::ErrorProcessingRequest,
            "Expected ErrorProcessingRequest due to wrong DC version"
        );

        // Assert that no new document was sent to the looper because processing failed
        let looper_result = looper_rx.recv_timeout(Duration::from_millis(200));
        assert!(
            looper_result.is_err(),
            "Looper should not receive any message after a failed SaveAndLoadDocument. \
             Received: {:?}",
            looper_result.ok() // Log the unexpected message if received
        );

        // Cleanup
        actions_tx.send(Actions::Exit).expect("Cannot send exit action");
        handle.join().expect("Reducer thread failed to join");
    }

    fn find_node<'a>(
        display: &ViewDescriptor<'a>,
        node_name: &str,
    ) -> Option<DisplayListEntry<'a>> {
        display.display_list.iter().find(|&node| node.name.as_deref() == Some(node_name)).cloned()
    }

    #[test]
    fn test_reducer_external_customization_receivers() {
        let (side_effects_tx, _side_effects_rx) = channel();
        let (actions_tx, actions_rx) = channel();
        let mut reducer: DefaultReducer<
            MyState,
            MyActions,
            MyUiModel,
            MySideEffects,
            MyPerformanceMonitor,
            MyLayoutHelperManager,
        > = DefaultReducer::new(
            MyState::new("state".to_string()),
            MyUiModel::default(),
            side_effects_tx,
            vec![DisplayId::new(0)],
            actions_tx,
            actions_rx,
            None,
            None::<MyPerformanceMonitor>,
            None::<MyLayoutHelperManager>,
            2, // render_ahead_budget
        );

        let (ext_tx, _ext_rx) = channel();

        let document_loader = StubDocumentLoader::new();
        let (looper_tx, _looper_rx) = channel();

        let mut state_changed = false;
        // Register receiver
        reducer
            .process_action_batch(
                vec![Actions::RegisterExternalCustomizationReceiver("test_id".to_string(), ext_tx)],
                &document_loader,
                &looper_tx,
                &mut state_changed,
            )
            .unwrap();

        assert!(reducer.external_customizations_receivers.contains_key("test_id"));

        // Unregister receiver
        reducer
            .process_action_batch(
                vec![Actions::UnregisterExternalCustomizationReceiver("test_id".to_string())],
                &document_loader,
                &looper_tx,
                &mut state_changed,
            )
            .unwrap();

        assert!(!reducer.external_customizations_receivers.contains_key("test_id"));
    }

    type TestReducer = DefaultReducer<
        MyState,
        MyActions,
        MyUiModel,
        MySideEffects,
        MyPerformanceMonitor,
        MyLayoutHelperManager,
    >;

    /// The blocks that a frame of `reducer` allocates: `render_displays` as the loop calls it.
    fn frame_allocations(
        reducer: &mut TestReducer,
        doc: &std::sync::Arc<DesignComposeDefinition>,
        caches: &mut std::collections::HashMap<DisplayId, crate::pre_render_cache::PreRenderCache>,
    ) -> usize {
        use crate::pre_renderer::alloc_count::count_allocations;
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 1024 * 1024];
        let capacity = backing.len();
        let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
        let (views, allocations) = count_allocations(|| {
            reducer.render_displays(
                doc,
                caches,
                &mut None::<std::sync::Arc<std::sync::Mutex<MyLayoutHelper>>>,
                std::time::Instant::now(),
                &mut bump,
                capacity,
                &mut None,
            )
        });
        assert!(views.is_ok(), "the frame was rendered");
        allocations
    }

    #[test]
    fn test_a_frame_copies_the_customizations_only_for_an_external_renderer() {
        use squoosh::drawable::drawable::Drawable;
        use squoosh::drawable::shape::Shape;
        use squoosh::drawable::style::Style;

        let (side_effects_tx, _side_effects_rx) = channel();
        let (actions_tx, actions_rx) = channel();
        let mut reducer: TestReducer = DefaultReducer::new(
            MyState::new("state".to_string()),
            MyUiModel {
                some_text: "a text that a copy of the table copies".to_string(),
                ..Default::default()
            },
            side_effects_tx,
            vec![DisplayId::new(0)],
            actions_tx,
            actions_rx,
            None,
            None::<MyPerformanceMonitor>,
            None::<MyLayoutHelperManager>,
            2, // render_ahead_budget
        );
        // The document as the loop has it after a swap: the root node of display 0.
        let root = squoosh::view::SquooshViewBuilder::new()
            .node_name("root_node_1".into())
            .unique_id(1)
            .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
            .style(Style { opacity: 1.0, ..Style::default() })
            .build();
        let mut repository = squoosh::repository::SquooshVariantRepository::new(None);
        repository.insert(dc_bundle::definition::NodeQuery::name("root_node_1").encode(), root);
        reducer.squoosh_variant_repository = Some(repository);
        let doc = std::sync::Arc::new(DesignComposeDefinition {
            variable_map: protobuf::MessageField::some(dc_bundle::variable::VariableMap::default()),
            ..Default::default()
        });
        let mut caches = std::collections::HashMap::new();

        // The first frame builds the tree. The next ones keep it and do the same work.
        frame_allocations(&mut reducer, &doc, &mut caches);
        let kept = frame_allocations(&mut reducer, &doc, &mut caches);
        let alone = frame_allocations(&mut reducer, &doc, &mut caches);

        let (external_tx, external_rx) = channel();
        reducer.external_customizations_receivers.insert("external".to_string(), external_tx);
        let with_external = frame_allocations(&mut reducer, &doc, &mut caches);
        assert!(external_rx.try_recv().is_ok(), "the external renderer got the customizations");

        // The table of MyUiModel has three nodes and a text. A copy of it is five blocks:
        // the table, a name per node and the text. Only an external renderer reads the copy.
        assert!(
            with_external >= alone + 5,
            "a frame without an external renderer makes the copy for one: {kept} and {alone} \
             blocks without, {with_external} with an external renderer"
        );
    }
}
