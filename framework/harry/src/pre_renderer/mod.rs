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

#[cfg(test)]
pub(crate) mod alloc_count;
mod animation;
pub(crate) use animation::StillSubtrees;
pub(crate) use generation::KeptEntries;
mod generation;
pub(crate) use generation::BumpExt;
pub(crate) mod layout;
mod meters;
mod overrides;
pub(crate) mod pass_timing;
mod patch;
#[cfg(test)]
mod test_utils;

use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::pre_render_cache::{
    customization_hashes, hash_local_variable_collection, BaselineCache, PreRenderCache,
};
use crate::pre_renderer::layout::DynamicLayout;
use crate::pre_renderer::patch::StructureChange;
use crate::text_helper::TextHelper;
use customizations::render_customizations::RenderCustomizations;
use customizations::{AnimationSpec, UpdatePolicy};
use dc_bundle::definition::NodeQuery;
use dc_bundle::design_compose_definition::DesignComposeDefinition;
use display_list::DisplayList;
use har_platform_api::i18n::api::LocalizedContentProvider;
use har_platform_api::looper::LayoutHelper;
use squoosh::repository::SquooshVariantRepository;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The `PreRenderer` encapsulates the state and dependencies required for a single render pass.
/// It orchestrates the transformation from a design document and customizations into a
/// renderable display list.
pub struct PreRenderer<'a> {
    /// The current time, used as the baseline for animations.
    pub now: Instant,
    /// The design document to render.
    pub doc: &'a DesignComposeDefinition,
    /// The default animation specification if none is provided.
    pub default_animation_spec: &'a Option<AnimationSpec>,
    /// The design tokens and variables used for resolution.
    pub design_tokens_and_variables: Option<&'a DesignTokensAndVariables>,

    /// The customizations to apply in this render pass, shared with the text helper.
    pub customizations: Arc<RenderCustomizations>,
    /// Local variables that override document variables.
    pub local_variable_collection: Option<LocalVariableCollection>,
    /// Provider for localized text content.
    pub localized_content_provider: Arc<Mutex<dyn LocalizedContentProvider + Send>>,
    /// Helper for computing layouts based on platform constraints.
    pub layout_helper_instance: Option<Arc<Mutex<dyn LayoutHelper + Send>>>,

    /// The repository of pre-processed Figma views.
    pub squoosh_repository: &'a mut SquooshVariantRepository,

    /// Internal helper for text layout and localization.
    pub text_helper: TextHelper,
}

impl<'a> PreRenderer<'a> {
    /// Creates a new `PreRenderer` instance with all necessary dependencies.
    ///
    /// This struct acts as a method object for a single render pass, holding all immutable
    /// context (document, time) and mutable state (repositories, caches) required to
    /// produce a display list.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        now: Instant,
        doc: &'a DesignComposeDefinition,
        default_animation_spec: &'a Option<AnimationSpec>,
        design_tokens_and_variables: Option<&'a DesignTokensAndVariables>,
        customizations: RenderCustomizations,
        local_variable_collection: Option<LocalVariableCollection>,
        localized_content_provider: Arc<Mutex<dyn LocalizedContentProvider + Send>>,
        layout_helper_instance: Option<Arc<Mutex<dyn LayoutHelper + Send>>>,
        squoosh_repository: &'a mut SquooshVariantRepository,
        baseline_cache: BaselineCache,
    ) -> Self {
        // One table for the pre-renderer and its text helper: a table of its own for the
        // helper was a copy of every customization on every frame of every display.
        let customizations = Arc::new(customizations);
        let text_helper = TextHelper::shared(
            customizations.clone(),
            localized_content_provider.clone(),
            layout_helper_instance.clone(),
            baseline_cache,
        );
        Self {
            now,
            doc,
            default_animation_spec,
            design_tokens_and_variables,
            customizations,
            local_variable_collection,
            localized_content_provider,
            layout_helper_instance,
            squoosh_repository,
            text_helper,
        }
    }

    /// Executes the full rendering pipeline: overrides, layout, animation, and display list
    /// generation.
    ///
    /// # Arguments
    ///
    /// * `root_node_name` - The name of the root node in the design document to render.
    /// * `pre_render_cache` - A cache that persists state between frames (e.g. resolved trees,
    ///   layout) to optimize performance.
    /// * `requested_updates` - A list of update policies requested by the UI model (e.g. specific
    ///   timers).
    ///
    /// # Returns
    ///
    /// A tuple containing:
    /// 1. `DisplayList`: The generated linear display list instructions.
    /// 2. `UpdatePolicy`: The time until the next frame should be rendered (min of requested and
    ///    animation requirements).
    pub fn render<'bump>(
        &mut self,
        root_node_name: &str,
        pre_render_cache: &mut PreRenderCache,
        requested_updates: Vec<UpdatePolicy>,
        allocator: &mut rustutils::bump::Bump<'bump>,
        allocator_capacity: usize,
    ) -> Result<(DisplayList<'bump>, UpdatePolicy), rustutils::bump::AllocError> {
        let mut timer = pass_timing::FrameTimer::start();
        // What a text measured stays with the cache: a tree built again, and a layout
        // computed again, measure only the texts that are new.
        self.text_helper.keep_measured_texts(pre_render_cache.measured_texts.clone());
        let mut squoosh_view;
        let hashes = customization_hashes(&self.customizations);
        let (current_structural_layout_hash, current_display_hash) =
            (hashes.structural, hashes.display);
        let current_local_variable_collection_hash =
            hash_local_variable_collection(&self.local_variable_collection);

        let default_variables = DesignTokensAndVariables::default();
        let design_tokens_and_variables =
            self.design_tokens_and_variables.unwrap_or(&default_variables);

        // We can only reuse the tree if the requested root node is the same as the one in the
        // cache.
        // NodeQuery::name(id).encode() returns the string key used in the repository.
        let current_root_key = NodeQuery::name(root_node_name).encode();

        let same_design = pre_render_cache.tree.is_some()
            && pre_render_cache.last_tokens == *design_tokens_and_variables
            && pre_render_cache.last_local_variable_collection_hash
                == current_local_variable_collection_hash
            && pre_render_cache.last_root_node_id == current_root_key;
        let same_structure =
            pre_render_cache.last_structural_layout_hash == current_structural_layout_hash;

        // Another structure that differs in a few nodes only: they are changed in the tree.
        // The ids of the nodes that come in only grow, until a tree is built again.
        const PATCH_UP_TO_UID: u32 = i32::MAX as u32 / 2;
        let structure_change = pre_render_cache
            .tree_customizations
            .as_ref()
            .filter(|_| same_design && !same_structure)
            .filter(|_| pre_render_cache.next_unique_id < PATCH_UP_TO_UID)
            .and_then(|was| StructureChange::between(was, &self.customizations));
        let reuse_resolved_tree = same_design && (same_structure || structure_change.is_some());
        let mut patched = None;

        // Texts whose content changed since the tree was built: set in place below and laid
        // out again where they are, the tree and the rest of the layout are kept.
        let mut changed_texts = Vec::new();
        // The tree of the previous frame, when this frame builds a new one: the animations
        // running in it move to the new tree (PASS 4). A reused tree carries its own.
        let mut previous_tree = None;
        if reuse_resolved_tree {
            log::trace!("*** Cache Hit: Reusing the tree ***");
            // Safe unwrap: reuse_resolved_tree checked is_some(). The frame works on the tree
            // itself, no copy: a frame writes only its drawn state (layout params, drawn
            // style, animations), the resolved design and texts stay.
            squoosh_view = pre_render_cache.tree.take().unwrap();
            if let Some(change) = &structure_change {
                log::trace!("*** Structure changed in a few nodes: patching the tree ***");
                let still = &mut pre_render_cache.still_subtrees;
                let on_path = still.nodes_to(&squoosh_view, change.names());
                still.nodes_replaced();
                let nodes = self.patch_tree(
                    &mut squoosh_view,
                    change,
                    on_path,
                    &mut pre_render_cache.next_unique_id,
                    design_tokens_and_variables,
                );
                pass_timing::tree_patched(change.names(), nodes.replaced.len());
                patched = Some(nodes);
                pre_render_cache.last_structural_layout_hash = current_structural_layout_hash;
                pre_render_cache.tree_customizations = Some(self.customizations.clone());
            }
            // Items that came in have the texts of the design until theirs are set.
            if patched.is_some() || pre_render_cache.last_content_hash != hashes.content {
                log::trace!("*** Texts changed: set in place ***");
                changed_texts = overrides::set_texts(&mut squoosh_view, &self.customizations);
                pre_render_cache.last_content_hash = hashes.content;
            }
        } else {
            log::trace!("*** Cache Miss: Rebuilding resolved tree ***");
            pass_timing::log_changed_customizations(&self.customizations);
            let root_node = NodeQuery::name(root_node_name);
            let root_key = root_node.encode();

            if self.squoosh_repository.get_squoosh_variant(&root_key).is_none() {
                if let Some(view_proto) = self.doc.views.get(&root_key) {
                    log::info!("Lazily converting root node {:?} from design document.", root_node);
                    self.squoosh_repository.ingest_view(
                        self.doc,
                        view_proto,
                        root_key.clone(),
                        &self.customizations,
                    );
                }
            }

            squoosh_view = match self.squoosh_repository.get_squoosh_variant(&root_key) {
                Some(view) => view.clone(),
                None => {
                    panic!(
                        "Could not find node {:?} (key: {:?}) in SquooshVariantRepository",
                        root_node, root_key
                    );
                }
            };

            // PASS 1: Apply override customizations.
            log::trace!("*** Overrides ***");
            const CLONE_LISTVIEW_START_UID: u32 = 100000u32;
            let mut start_uid = CLONE_LISTVIEW_START_UID;
            self.perform_overrides(&mut squoosh_view, &mut start_uid);

            // PASS 2: Resolve all variables.
            log::trace!("*** Variables ***");
            let variable_map =
                self.doc.variable_map.as_ref().expect("Variable map missing from document");
            crate::design_tokens_and_variables::variable_resolution::resolve_variables(
                variable_map,
                design_tokens_and_variables,
                self.local_variable_collection.clone(),
                &mut squoosh_view,
            )
            .expect("Error resolving variables in document");

            // The texts of list items, which the overrides do not set: left for the next frame
            // whose texts change, it had all of them to lay out again.
            overrides::set_texts(&mut squoosh_view, &self.customizations);

            // Update the cache.
            pre_render_cache.next_unique_id = start_uid;
            pre_render_cache.tree_customizations = Some(self.customizations.clone());
            previous_tree = pre_render_cache.tree.take();
            pre_render_cache.last_structural_layout_hash = current_structural_layout_hash;
            pre_render_cache.last_content_hash = hashes.content;
            pre_render_cache.last_tokens = design_tokens_and_variables.clone();
            pre_render_cache.last_local_variable_collection_hash =
                current_local_variable_collection_hash;
            pre_render_cache.last_root_node_id = current_root_key;
        }

        pre_render_cache.last_display_hash = current_display_hash;
        timer.mark(pass_timing::Pass::Resolve);

        // PASS 3: Compute the layout.
        log::trace!("*** Layout ***");

        // Determine root dimensions for layout cache invalidation
        let root_size = squoosh_view.style().node_size;
        let (root_width, root_height) = if root_size.width > 0.0 && root_size.height > 0.0 {
            (root_size.width, root_size.height)
        } else {
            (500.0, 500.0)
        };

        let reuse_layout = reuse_resolved_tree
            && pre_render_cache.cached_layout.is_some()
            && (pre_render_cache.last_root_width - root_width).abs() < f32::EPSILON
            && (pre_render_cache.last_root_height - root_height).abs() < f32::EPSILON;

        let texts_relaid = reuse_layout && (!changed_texts.is_empty() || patched.is_some());
        let mut layout_is_new = false;
        let dynamic_layout = if texts_relaid {
            log::trace!("*** Cache Hit: Laying the changed texts out again ***");
            // Safe unwrap: is_some checked above.
            let layout = pre_render_cache.cached_layout.as_mut().unwrap();
            match Arc::get_mut(layout) {
                Some(layout) => {
                    if let Some(patched) = &patched {
                        layout.patch(&squoosh_view, patched, &self.text_helper);
                    }
                    layout.relayout_texts(&changed_texts, &self.text_helper);
                    pre_render_cache.cached_layout.as_ref().unwrap()
                }
                None => {
                    log::warn!("the cached layout is shared, computing it again");
                    layout_is_new = true;
                    let layout = DynamicLayout::compute(&squoosh_view, &self.text_helper);
                    pre_render_cache.cached_layout.insert(Arc::new(layout))
                }
            }
        } else if reuse_layout {
            log::trace!("*** Cache Hit: Reusing Layout ***");
            // Safe unwrap: is_some checked above.
            pre_render_cache.cached_layout.as_ref().unwrap()
        } else {
            log::trace!("*** Cache Miss: Recomputing Layout ***");
            layout_is_new = true;
            let layout = DynamicLayout::compute(&squoosh_view, &self.text_helper);
            let layout = Arc::new(layout);

            pre_render_cache.last_root_width = root_width;
            pre_render_cache.last_root_height = root_height;
            pre_render_cache.cached_layout.insert(layout)
        };

        // The bounds go into the tree when the layout was computed. A kept layout, also one
        // whose texts were laid out again, needs no walk over every node: the animation pass
        // reads the layout itself and writes the bounds of each node it draws, and a node that
        // is not drawn gets them in the frame that shows it.
        if layout_is_new {
            dynamic_layout.apply_to_view(&mut squoosh_view);
        } else if let Some(patched) = &patched {
            dynamic_layout.apply_to_patched(&mut squoosh_view, patched);
        }
        timer.mark(pass_timing::Pass::Layout);

        // PASS 4: Animate.
        log::trace!("*** Animate ***");
        // Subtrees in which nothing changed are left out while the tree and its layout are
        // kept. A text laid out again can move what is around it: then every node is walked.
        let mut still = std::mem::take(&mut pre_render_cache.still_subtrees);
        let layout_kept = !layout_is_new && !texts_relaid;
        still.begin_frame(&squoosh_view, &self.customizations, reuse_resolved_tree, layout_kept);
        let root_opacity = squoosh_view.style().opacity;
        let tree_changed = !reuse_resolved_tree || patched.is_some();
        let mut replaced = patched.map(|patched| patched.replaced).unwrap_or_default();
        let animation_request = self.animate(
            &mut squoosh_view,
            dynamic_layout,
            root_opacity,
            previous_tree.as_mut(),
            false,
            &mut still,
            &mut replaced,
        );
        pre_render_cache.still_subtrees = still;
        timer.mark(pass_timing::Pass::Animate);

        // PASS 5: Generate DL.
        log::trace!("*** Generate DL ***");
        // Calculate the display list capacity dynamically based on the allocator's total capacity.
        // We budget a portion of the allocator's space (e.g., 25%) for drawing instructions.
        let entry_size = std::mem::size_of::<display_list::DisplayListEntry>();
        let entries_capacity = (allocator_capacity / 4 / entry_size).max(2048);
        // A frame that does not fit the allocator is given up, the tree is not: it is the only
        // one and carries the running animations, so it goes back before the error returns.
        let entries =
            match allocator.alloc_vec::<display_list::DisplayListEntry<'bump>>(entries_capacity) {
                Ok(entries) => entries,
                Err(_) => {
                    pre_render_cache.tree = Some(squoosh_view);
                    return Err(rustutils::bump::AllocError);
                }
            };
        let mut dl = DisplayList::new(entries);
        let mut kept = std::mem::take(&mut pre_render_cache.kept_entries);
        if tree_changed {
            kept.tree_rebuilt();
        }
        let generated = self.generate_dl(
            &mut dl,
            &squoosh_view,
            squoosh_view.layout_params().bounds().cloned(),
            allocator,
            &pre_render_cache.still_subtrees,
            &mut kept,
        );
        pre_render_cache.kept_entries = kept;
        if let Err(err) = generated {
            pre_render_cache.tree = Some(squoosh_view);
            return Err(err);
        }
        timer.mark(pass_timing::Pass::GenerateDl);

        // The earliest update request of what is drawn comes from the animation pass. A walk
        // of its own went through every node again, and would find what a subtree that is
        // not drawn asked for when it was last animated.
        let mut next_update = requested_updates.into_iter().min().unwrap_or(UpdatePolicy::Finished);
        let current_request = animation_request.into();
        if next_update > current_request {
            next_update = current_request;
        }
        // The tree stays for the next frame, moved, not copied.
        pre_render_cache.tree = Some(squoosh_view);
        drop(previous_tree);

        timer.mark(pass_timing::Pass::Finish);
        timer.finish(!reuse_resolved_tree, !reuse_layout, texts_relaid);

        if dl.has_oom() {
            return Err(rustutils::bump::AllocError);
        }

        Ok((dl, next_update))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pre_renderer::test_utils::tests::*;
    use customizations::render_customizations::{
        ListCustomization, NodeSelector, RenderCustomizations,
    };
    use customizations::UpdatePolicy::UpdateInMillis;
    use dc_bundle::definition::NodeQuery;
    use dc_bundle::design_compose_definition::DesignComposeDefinition;
    use dc_bundle::variable::VariableMap;
    use squoosh::repository::SquooshVariantRepository;
    use std::time::Duration;

    #[test]
    fn test_render_pipeline_animation_policy() {
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition {
            variable_map: protobuf::MessageField::some(VariableMap::default()),
            ..Default::default()
        };
        let root_view = new_squoosh_rect_view("Root", 1, None);
        squoosh_variant_repository.insert(NodeQuery::name("Root").encode(), root_view);

        let customizations = RenderCustomizations::new();
        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);
        let mut cache = PreRenderCache::default();

        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        // SAFETY: We transmute the backing slice's lifetime to 'static.
        // This is safe because `backing` is declared locally in the unit test, and we do
        // not move or drop it while `bump` is in use.
        let backing_static: &'static mut [core::mem::MaybeUninit<u8>] = unsafe {
            std::mem::transmute::<
                &mut [core::mem::MaybeUninit<u8>],
                &'static mut [core::mem::MaybeUninit<u8>],
            >(backing.as_mut_slice())
        };
        let mut bump = rustutils::bump::Bump::new_slice(backing_static);
        let (dl, policy) = prerenderer
            .render(
                "Root",
                &mut cache,
                vec![
                    UpdateInMillis(Duration::from_millis(1000)),
                    UpdateInMillis(Duration::from_millis(500)),
                ],
                &mut bump,
                backing.len(),
            )
            .unwrap();
        assert_eq!(policy, UpdateInMillis(Duration::from_millis(500)));
        assert!(!dl.is_empty());
    }

    #[test]
    fn test_opacity_in_list_item_reaches_the_drawn_style() {
        use display_list::DisplayListAppearance;
        use squoosh::drawable::drawable::Drawable;
        use squoosh::drawable::shape::Shape;
        use squoosh::drawable::style::Style;
        use squoosh::view::SquooshViewBuilder;

        let rect = || Drawable::Shape { shape: Shape::Rect { is_mask: false } };
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition {
            variable_map: protobuf::MessageField::some(VariableMap::default()),
            ..Default::default()
        };
        // a node's drawn opacity is its own times its parent's, and a builder's default style
        // has opacity 0: the parents are opaque, so the dot's own opacity is what is drawn
        let opaque = || Style { opacity: 1.0, ..Style::default() };
        let root = SquooshViewBuilder::new()
            .node_name("Root".into())
            .unique_id(1)
            .drawable(rect())
            .style(opaque())
            .build();
        // the template: a dot that the design hides with opacity 0 and the item shows
        let dot = SquooshViewBuilder::new()
            .node_name("Dot".into())
            .unique_id(3)
            .drawable(rect())
            .style(Style { opacity: 0.0, ..Style::default() })
            .build();
        let item = SquooshViewBuilder::new()
            .node_name("Item".into())
            .unique_id(2)
            .drawable(rect())
            .style(opaque())
            .children(vec![dot])
            .build();
        squoosh_variant_repository.insert(NodeQuery::name("Root").encode(), root);
        squoosh_variant_repository.insert(NodeQuery::name("Item").encode(), item);

        let mut item_customizations = RenderCustomizations::new();
        item_customizations.set_opacity("Dot", 1.0);
        // interactive, so the entry keeps its name in release builds
        item_customizations.set_interactive("Dot", true);
        let mut customizations = RenderCustomizations::new();
        customizations.set_list_override(
            "Root",
            ListCustomization::new(vec![customizations::render_customizations::ListItem::new(
                "a".to_string(),
                "a".to_string(),
                NodeSelector::simple_node("Item"),
                item_customizations,
            )]),
        );

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        // SAFETY: We transmute the backing slice's lifetime to 'static.
        // This is safe because `backing` is declared locally in the unit test, and we do
        // not move or drop it while `bump` is in use.
        let backing_static: &'static mut [core::mem::MaybeUninit<u8>] = unsafe {
            std::mem::transmute::<
                &mut [core::mem::MaybeUninit<u8>],
                &'static mut [core::mem::MaybeUninit<u8>],
            >(backing.as_mut_slice())
        };
        let mut bump = rustutils::bump::Bump::new_slice(backing_static);
        let (dl, _) = prerenderer
            .render("Root", &mut PreRenderCache::default(), vec![], &mut bump, backing.len())
            .unwrap();
        let opacity = dl.iter().find_map(|entry| match (&entry.name, &entry.appearance) {
            (Some(name), DisplayListAppearance::Rect { style, .. }) if name == "Dot" => {
                Some(style.opacity)
            }
            _ => None,
        });
        assert_eq!(opacity, Some(1.0), "the item's opacity, not the 0 of the design");
    }

    /// What the tests below read from a frame of `list_of_rows`.
    #[derive(Debug, PartialEq)]
    struct Drawn {
        /// The opacity each "Dot" is drawn with, row by row.
        dots: Vec<f32>,
        /// The texts in the order they are drawn: what each says and the x of its bounds
        /// in its row.
        texts: Vec<(String, f32)>,
        /// When the frame asks for the next one.
        next: UpdatePolicy,
    }

    /// The templates of a list "Root" whose rows are "Item"s: the texts "first" and "second"
    /// side by side, as wide as what they say, and a "Dot" behind them.
    fn list_of_rows() -> SquooshVariantRepository {
        use squoosh::drawable::bounds::Size;
        use squoosh::drawable::drawable::Drawable;
        use squoosh::drawable::layout::{Dimension, FlexDirection};
        use squoosh::drawable::shape::Shape;
        use squoosh::drawable::style::Style;
        use squoosh::view::SquooshViewBuilder;

        // A builder's default style has opacity 0, and a node's drawn opacity is its own
        // times its parent's.
        let opaque = || Style { opacity: 1.0, ..Style::default() };
        let rect = || Drawable::Shape { shape: Shape::Rect { is_mask: false } };
        let text = |name: &str, id: u32| {
            let mut style = opaque();
            style.layout.size.width = Dimension::Auto;
            style.layout.size.height = Dimension::Auto;
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .drawable(Drawable::Text { content: "a".to_string(), res_name: None })
                .style(style)
                .build()
        };
        let mut dot = opaque();
        dot.layout.size.width = Dimension::Points(10.0);
        dot.layout.size.height = Dimension::Points(10.0);
        dot.node_size = Size::new(10.0, 10.0);
        let dot = SquooshViewBuilder::new()
            .node_name("Dot".into())
            .unique_id(5)
            .drawable(rect())
            .style(dot)
            .build();
        let mut row = opaque();
        row.layout.flex_direction = FlexDirection::Row;
        row.layout.size.width = Dimension::Points(500.0);
        row.layout.size.height = Dimension::Points(40.0);
        row.node_size = Size::new(500.0, 40.0);
        let item = SquooshViewBuilder::new()
            .node_name("Item".into())
            .unique_id(2)
            .drawable(rect())
            .style(row)
            .children(vec![text("first", 3), text("second", 4), dot])
            .build();
        let root = SquooshViewBuilder::new()
            .node_name("Root".into())
            .unique_id(1)
            .drawable(rect())
            .style(opaque())
            .build();

        let mut repository = SquooshVariantRepository::new(None);
        repository.insert(NodeQuery::name("Root").encode(), root);
        repository.insert(NodeQuery::name("Item").encode(), item);
        repository
    }

    /// The customizations of `list_of_rows` with one row per entry of `rows`: the row's id,
    /// the opacity of its dot and what its first text says. A change of the rows starts
    /// transitions of 100 ms on the list and on what is in it.
    fn rows(rows: &[(&str, f32, &str)]) -> RenderCustomizations {
        rows_with(rows, |_, _| {})
    }

    /// As `rows`; `customize` adds to the customizations of each row, given the row's id.
    fn rows_with(
        rows: &[(&str, f32, &str)],
        customize: impl Fn(&str, &mut RenderCustomizations),
    ) -> RenderCustomizations {
        use customizations::render_customizations::ListItem;
        use customizations::AnimationOverride;
        use harry_animation::animations::Animations;
        use harry_animation::api::RepeatType;
        use harry_animation::smooth_animation::{Easing, SmoothAnimation};

        let items = rows
            .iter()
            .map(|(id, dot_opacity, first_text)| {
                let mut item = RenderCustomizations::new();
                item.set_opacity("Dot", *dot_opacity);
                // interactive, so the entry keeps its name in release builds
                item.set_interactive("Dot", true);
                item.set_text_content("first", *first_text);
                customize(id, &mut item);
                ListItem::new(
                    id.to_string(),
                    id.to_string(),
                    NodeSelector::simple_node("Item"),
                    item,
                )
            })
            .collect();
        let mut customizations = RenderCustomizations::new();
        customizations.set_list_override("Root", ListCustomization::new(items));
        customizations.set_animation_override(
            "Root",
            AnimationOverride::new_custom(
                None,
                Animations::Smooth(SmoothAnimation::new(
                    Duration::from_millis(100),
                    RepeatType::NoRepeat,
                    Easing::linear(),
                )),
            ),
        );
        customizations
    }

    /// A frame of `list_of_rows` at `now` through the whole pipeline, as the reducer makes
    /// it: `cache` holds the tree from frame to frame. A text is 10 px wide per character.
    fn frame_at(
        repository: &mut SquooshVariantRepository,
        cache: &mut PreRenderCache,
        now: Instant,
        customizations: RenderCustomizations,
    ) -> Drawn {
        use display_list::DisplayListAppearance;

        render_at(repository, cache, now, customizations, |dl, next| {
            let mut drawn = Drawn { dots: Vec::new(), texts: Vec::new(), next };
            for entry in dl.iter() {
                match (&entry.name, &entry.appearance) {
                    (Some(name), DisplayListAppearance::Rect { style, .. }) if name == "Dot" => {
                        drawn.dots.push(style.opacity)
                    }
                    (_, DisplayListAppearance::Text { text, .. }) => {
                        drawn.texts.push((text.to_string(), entry.bounds.x))
                    }
                    _ => {}
                }
            }
            drawn
        })
    }

    /// A frame at `now` through the whole pipeline, as the reducer makes it: `cache` holds
    /// the tree from frame to frame. `read` gets the display list and the next update.
    fn render_at<R>(
        repository: &mut SquooshVariantRepository,
        cache: &mut PreRenderCache,
        now: Instant,
        customizations: RenderCustomizations,
        read: impl FnOnce(&DisplayList, UpdatePolicy) -> R,
    ) -> R {
        use crate::pre_renderer::layout::tests::CharWidthLayoutHelper;

        let doc = DesignComposeDefinition {
            variable_map: protobuf::MessageField::some(VariableMap::default()),
            ..Default::default()
        };
        let layout_helper: Arc<Mutex<dyn LayoutHelper + Send>> =
            Arc::new(Mutex::new(CharWidthLayoutHelper));
        let mut prerenderer = PreRenderer::new(
            now,
            &doc,
            &None,
            None,
            customizations,
            None,
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            Some(layout_helper),
            repository,
            cache.baseline_cache.clone(),
        );
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        let capacity = backing.len();
        let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
        let (dl, next) = prerenderer.render("Root", cache, vec![], &mut bump, capacity).unwrap();
        read(&dl, next)
    }

    /// The frames of `list_of_rows` up to the end of a transition: one row, then a second
    /// one, which starts the transitions of the list, of the row that was there and of what
    /// is in it, and frames until they have ended. Returns the customizations of the last
    /// frame and what it drew.
    fn frames_until_the_transitions_ended(
        repository: &mut SquooshVariantRepository,
        cache: &mut PreRenderCache,
        start: Instant,
    ) -> (RenderCustomizations, Drawn) {
        let mut frame = |ms: u64, customizations: RenderCustomizations| {
            frame_at(repository, cache, start + Duration::from_millis(ms), customizations)
        };
        frame(0, rows(&[("a", 1.0, "a")]));
        let two_rows = rows(&[("a", 1.0, "a"), ("b", 1.0, "a")]);
        frame(0, two_rows.clone());
        let half_way = frame(50, two_rows.clone());
        assert!(
            half_way.dots.len() == 2 && half_way.dots[1] > 0.0 && half_way.dots[1] < 1.0,
            "the new row fades in: {:?}",
            half_way.dots
        );
        let ended = frame(200, two_rows.clone());
        (two_rows, ended)
    }

    #[test]
    fn test_a_frame_after_a_transition_draws_the_opacity_of_the_customization() {
        let mut repository = list_of_rows();
        let mut cache = PreRenderCache::default();
        let start = Instant::now();
        let (two_rows, ended) =
            frames_until_the_transitions_ended(&mut repository, &mut cache, start);
        assert_eq!(ended.dots, vec![1.0, 1.0]);

        // The app dims the dot of the first row. That changes what is drawn and nothing of
        // the structure: the frame draws from the tree of the frames before.
        let dimmed = rows(&[("a", 0.5, "a"), ("b", 1.0, "a")]);
        assert_eq!(
            customization_hashes(&dimmed).structural,
            customization_hashes(&two_rows).structural
        );
        let drawn =
            frame_at(&mut repository, &mut cache, start + Duration::from_millis(300), dimmed);
        assert_eq!(
            drawn.dots,
            vec![0.5, 1.0],
            "the dot is drawn as its customization says, not as its transition ended"
        );
    }

    #[test]
    fn test_a_frame_after_a_transition_draws_the_layout_of_a_changed_text() {
        let mut repository = list_of_rows();
        let mut cache = PreRenderCache::default();
        let start = Instant::now();
        let (two_rows, ended) =
            frames_until_the_transitions_ended(&mut repository, &mut cache, start);
        let text = |says: &str, x: f32| (says.to_string(), x);
        assert_eq!(ended.texts[..2], [text("a", 0.0), text("a", 10.0)]);

        // The first text of the first row gets longer: it is laid out again where it is, in
        // the tree of the frames before, and the second text moves behind it.
        let longer = rows(&[("a", 1.0, "hello"), ("b", 1.0, "a")]);
        assert_eq!(
            customization_hashes(&longer).structural,
            customization_hashes(&two_rows).structural
        );
        let drawn =
            frame_at(&mut repository, &mut cache, start + Duration::from_millis(300), longer);
        assert_eq!(
            drawn.texts[..2],
            [text("hello", 0.0), text("a", 50.0)],
            "the second text is drawn where the layout puts it, not where its transition ended"
        );
    }

    const TWO_ROWS: [(&str, f32, &str); 2] = [("a", 1.0, "a"), ("b", 1.0, "a")];

    /// The two ways a customization keeps a node and what is in it from being drawn.
    const HIDES: [fn(&mut RenderCustomizations, &str); 2] = [
        |customizations, node| customizations.set_visibility(node, false),
        |customizations, node| customizations.set_opacity(node, 0.0),
    ];

    /// `rows` with the row "a" kept from being drawn by `hide`. A row's node has the name of
    /// its list and its own id.
    fn first_row_hidden(
        rows: &[(&str, f32, &str)],
        hide: fn(&mut RenderCustomizations, &str),
    ) -> RenderCustomizations {
        rows_with(rows, |id, item| {
            if id == "a" {
                hide(item, "Root@$List-a")
            }
        })
    }

    /// The frame works on the tree of the frame before.
    fn assert_keeps_the_tree(frame: &RenderCustomizations, before: &RenderCustomizations) {
        assert_eq!(customization_hashes(frame).structural, customization_hashes(before).structural);
    }

    /// Changes a node that is not there in a way that is not patched: the tree is built again.
    fn change_what_builds_a_tree(customizations: &mut RenderCustomizations) {
        let size = customizations::render_customizations::NodeSizeOverride::new(Some(1.0), None);
        customizations.set_node_size_override("Elsewhere", size);
    }

    /// What a frame of `list_of_rows` draws on a tree built for it, with nothing kept.
    fn first_frame_at(now: Instant, customizations: RenderCustomizations) -> Drawn {
        frame_at(&mut list_of_rows(), &mut PreRenderCache::default(), now, customizations)
    }

    #[test]
    fn test_a_kept_frame_does_not_animate_a_subtree_that_is_not_drawn() {
        for hide in HIDES {
            let mut repository = list_of_rows();
            let mut cache = PreRenderCache::default();
            let start = Instant::now();
            let (two_rows, _) =
                frames_until_the_transitions_ended(&mut repository, &mut cache, start);
            assert_eq!(
                pass_timing::nodes_animated(),
                9,
                "the list, its two rows and the three nodes in each"
            );

            let hidden = first_row_hidden(&TWO_ROWS, hide);
            assert_keeps_the_tree(&hidden, &two_rows);
            let drawn =
                frame_at(&mut repository, &mut cache, start + Duration::from_millis(300), hidden);
            assert_eq!(drawn.dots.len(), 1, "the second row is drawn alone");
            assert_eq!(
                pass_timing::nodes_animated(),
                5,
                "the first row and the three nodes in it are not walked"
            );
        }
    }

    #[test]
    fn test_pass_timing_counts_the_moving_nodes_and_the_still_subtrees() {
        let mut repository = list_of_rows();
        let mut cache = PreRenderCache::default();
        let start = Instant::now();
        let mut frame = |ms: u64, customizations: RenderCustomizations| {
            frame_at(&mut repository, &mut cache, start + Duration::from_millis(ms), customizations)
        };
        frame(0, rows(&[("a", 1.0, "a")]));
        let two_rows = rows(&TWO_ROWS);
        frame(0, two_rows.clone());
        frame(50, two_rows.clone());
        assert_eq!(pass_timing::nodes_animated(), 9, "the list, its two rows and their nodes");
        let (moving, still) = (pass_timing::nodes_moving(), pass_timing::nodes_still());
        assert!(moving > 0, "the new row fades in: {moving} moving, {still} still");
        assert!(still < 9, "the list and the fading row are not still: {moving} moving, {still} still");

        frame(200, two_rows);
        assert_eq!(pass_timing::nodes_moving(), 0, "the fade ended");
        assert_eq!(pass_timing::nodes_still(), 9, "nothing asks for a frame");
    }

    /// The templates of a "Root" with two pages side by side, "A" and "B", each with two
    /// boxes: "A1", "A2" and "B1", "B2". No lists: every node has the global customizations.
    fn two_pages() -> SquooshVariantRepository {
        use squoosh::drawable::bounds::Size;
        use squoosh::drawable::drawable::Drawable;
        use squoosh::drawable::layout::{Dimension, FlexDirection};
        use squoosh::drawable::shape::Shape;
        use squoosh::drawable::style::Style;
        use squoosh::view::{SquooshView, SquooshViewBuilder};

        let node = |name: &str, id: u32, size: f32, children: Vec<SquooshView>| {
            let mut style = Style { opacity: 1.0, ..Style::default() };
            style.layout.flex_direction = FlexDirection::Row;
            style.layout.size.width = Dimension::Points(size);
            style.layout.size.height = Dimension::Points(size);
            style.node_size = Size::new(size, size);
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
                .style(style)
                .children(children)
                .build()
        };
        let page = |name: &str, id: u32| {
            let boxes = vec![
                node(&format!("{name}1"), id + 1, 40.0, vec![]),
                node(&format!("{name}2"), id + 2, 40.0, vec![]),
            ];
            node(name, id, 200.0, boxes)
        };
        let root = node("Root", 1, 400.0, vec![page("A", 10), page("B", 20)]);
        let mut repository = SquooshVariantRepository::new(None);
        repository.insert(NodeQuery::name("Root").encode(), root);
        repository
    }

    /// Every entry of a frame of `two_pages`, with all it says and where it is.
    fn entries_at(
        repository: &mut SquooshVariantRepository,
        cache: &mut PreRenderCache,
        now: Instant,
        customizations: RenderCustomizations,
    ) -> Vec<String> {
        render_at(repository, cache, now, customizations, |dl, _| {
            dl.iter()
                .map(|entry| format!("{:?} at {:?}", entry.appearance, entry.absolute_bounds))
                .collect()
        })
    }

    /// The customizations of `two_pages` with page "A" moved to `x`, as a slide does it.
    fn page_a_at(x: f32) -> RenderCustomizations {
        use customizations::render_customizations::NodePositionOverride;
        let mut customizations = RenderCustomizations::new();
        customizations.set_node_position_override("A", NodePositionOverride::new(Some(x), None));
        customizations
    }

    /// What `frames_and_a_first_frame` returns.
    struct Frames {
        /// The entries of the frame before the last one.
        previous: Vec<String>,
        /// The entries of the last frame.
        last: Vec<String>,
        /// The nodes the animation pass walked in the last frame.
        walked: u32,
        /// The nodes the display list pass walked in the last frame.
        drawn: u32,
        /// The entries the display list pass copied in the last frame.
        copied: u32,
        /// The entries of the last frame drawn on a new tree, with nothing kept.
        first: Vec<String>,
    }

    /// Frames of `two_pages`, one per customization, 16 ms apart, on one cache.
    fn frames_and_a_first_frame(frames: Vec<RenderCustomizations>) -> Frames {
        let mut repository = two_pages();
        let mut cache = PreRenderCache::default();
        let start = Instant::now();
        let last = frames.last().unwrap().clone();
        let (mut previous, mut entries) = (Vec::new(), Vec::new());
        for (i, customizations) in frames.into_iter().enumerate() {
            let now = start + Duration::from_millis(16 * i as u64);
            previous = std::mem::replace(
                &mut entries,
                entries_at(&mut repository, &mut cache, now, customizations),
            );
        }
        let walked = pass_timing::nodes_animated();
        let drawn = pass_timing::nodes_drawn();
        let copied = pass_timing::entries_copied_in_frame();
        let first = entries_at(&mut two_pages(), &mut PreRenderCache::default(), start, last);
        Frames { previous, last: entries, walked, drawn, copied, first }
    }

    /// What `entries` draw: the entries without the marks of the pictures. Which subtrees
    /// are pictures depends on what was still in the frames before, and the hashes count the
    /// writes of the drawn state: a new tree has other ones than a kept one for the same
    /// drawing.
    fn drawing(entries: &[String]) -> Vec<String> {
        entries.iter().filter(|entry| !entry.contains("Picture {")).cloned().collect()
    }

    /// The entries that end the pictures of the pages "A" and "B", with their hashes.
    fn page_hashes(entries: &[String]) -> Vec<&str> {
        let pages = picture_ends(entries)
            .into_iter()
            .filter(|end| end.contains("id: 10,") || end.contains("id: 20,"))
            .collect::<Vec<_>>();
        assert_eq!(pages.len(), 2, "{pages:?}");
        pages
    }

    /// The unique ids of the nodes that are pictures in `entries`, in their order.
    fn pictures(entries: &[String]) -> Vec<u32> {
        entries
            .iter()
            .filter_map(|entry| entry.strip_prefix("BeginPicture { id: "))
            .map(|rest| rest.split(' ').next().unwrap().parse().unwrap())
            .collect()
    }

    #[test]
    fn test_a_frame_that_moves_one_page_walks_only_the_path_to_it() {
        let Frames { last: moved, walked, first, .. } =
            frames_and_a_first_frame(vec![page_a_at(0.0), page_a_at(0.0), page_a_at(-100.0)]);
        assert_eq!(
            walked,
            2,
            "the root and page A: the boxes of A and page B with its boxes did not change"
        );
        assert_eq!(
            drawing(&moved),
            drawing(&first),
            "the frame draws what a frame with nothing kept draws"
        );
        assert!(moved.iter().any(|entry| entry.contains("-100.0")), "page A moved: {moved:#?}");
    }

    /// The entries that end a picture, with their hashes, without where they are.
    fn picture_ends(entries: &[String]) -> Vec<&str> {
        entries
            .iter()
            .filter(|entry| entry.contains("EndPicture"))
            .map(|entry| entry.split(" at ").next().unwrap())
            .collect()
    }

    #[test]
    fn test_a_frame_that_changes_nothing_copies_every_entry() {
        // The first frame animates every node, the second makes the entries of the tree the
        // animation pass left out, the third copies them.
        let Frames { previous, last: copied_whole, drawn, copied, first, .. } =
            frames_and_a_first_frame(vec![page_a_at(0.0), page_a_at(0.0), page_a_at(0.0)]);
        assert_eq!(drawn, 0, "no node is walked for its entries");
        assert_eq!(copied as usize, copied_whole.len());
        assert_eq!(copied_whole, previous);
        assert_eq!(drawing(&copied_whole), drawing(&first));
    }

    #[test]
    fn test_a_frame_that_moves_one_page_copies_the_entries_of_what_is_still() {
        let Frames { previous, last: moved, drawn, copied, first, .. } =
            frames_and_a_first_frame(vec![
                page_a_at(0.0),
                page_a_at(0.0),
                page_a_at(-50.0),
                page_a_at(-100.0),
            ]);
        assert_eq!(drawn, 2, "the root and page A: the boxes of A and page B are copied");
        assert!(copied > 0 && (copied as usize) < moved.len(), "{copied} of {}", moved.len());
        assert_eq!(
            drawing(&moved),
            drawing(&first),
            "the copied entries are where a frame with nothing kept puts them"
        );
        assert!(moved.iter().any(|entry| entry.contains("-100.0")), "page A moved: {moved:#?}");
        assert_eq!(
            picture_ends(&moved),
            picture_ends(&previous),
            "the pictures keep their hashes: the renderer draws them again, moved"
        );
        assert_eq!(
            pictures(&moved),
            [10, 11, 12, 20],
            "the boxes of A are pictures beside what changed: a renderer keeps each"
        );
        assert_eq!(pictures(&first), [10, 20], "a first frame has the pages only");
    }

    #[test]
    fn test_a_picture_has_the_same_hash_copied_as_a_whole_and_walked() {
        // The third frame copies the entries of the whole tree. The fourth walks the root
        // and page A, and makes the entries of what is still in them.
        let Frames { previous: copied_whole, last: walked, drawn, first, .. } =
            frames_and_a_first_frame(vec![
                page_a_at(0.0),
                page_a_at(0.0),
                page_a_at(0.0),
                page_a_at(-50.0),
            ]);
        assert_eq!(drawn, 7, "every node: the entries of the subtrees were kept as one");
        assert_eq!(
            pictures(&copied_whole),
            [1, 10, 20],
            "nothing changed: the tree is one picture, with the pages in it"
        );
        assert_eq!(pictures(&walked), [10, 11, 12, 20]);
        assert_eq!(page_hashes(&walked), page_hashes(&copied_whole));
        assert_eq!(drawing(&walked), drawing(&first));
    }

    #[test]
    fn test_a_frame_that_changes_nothing_walks_no_node() {
        let Frames { previous, last: kept, walked, first, .. } =
            frames_and_a_first_frame(vec![page_a_at(0.0), page_a_at(0.0)]);
        assert_eq!(walked, 0);
        assert_eq!(drawing(&kept), drawing(&first));
        assert_eq!(drawing(&kept), drawing(&previous));
        assert_eq!(
            page_hashes(&kept),
            page_hashes(&previous),
            "the pictures keep their hashes: the renderer draws them again"
        );
    }

    #[test]
    fn test_the_opacity_of_a_page_reaches_its_still_boxes() {
        let mut dimmed = page_a_at(0.0);
        dimmed.set_opacity("A", 0.5);
        let Frames { last: drawn, walked, first, .. } =
            frames_and_a_first_frame(vec![page_a_at(0.0), page_a_at(0.0), dimmed]);
        assert_eq!(walked, 4, "the root, page A and its two boxes");
        assert_eq!(drawing(&drawn), drawing(&first), "the boxes of A are drawn at half their opacity");
    }

    #[test]
    fn test_a_page_shown_again_draws_what_changed_in_it_while_it_was_hidden() {
        let mut hidden = page_a_at(0.0);
        hidden.set_visibility("B", false);
        let mut changed_while_hidden = hidden.clone();
        changed_while_hidden.set_opacity("B1", 0.25);
        let mut shown = page_a_at(0.0);
        shown.set_opacity("B1", 0.25);
        let Frames { last: drawn, first, .. } = frames_and_a_first_frame(vec![
            page_a_at(0.0),
            page_a_at(0.0),
            hidden,
            changed_while_hidden.clone(),
            changed_while_hidden,
            shown,
        ]);
        assert_eq!(
            drawing(&drawn),
            drawing(&first),
            "box B1 is drawn at the opacity it got while B was hidden"
        );
    }

    #[test]
    fn test_an_animation_in_a_subtree_that_is_not_drawn_asks_for_no_frame() {
        for hide in HIDES {
            let mut repository = list_of_rows();
            let mut cache = PreRenderCache::default();
            let start = Instant::now();
            let mut frame = |ms: u64, customizations: RenderCustomizations| {
                let now = start + Duration::from_millis(ms);
                frame_at(&mut repository, &mut cache, now, customizations)
            };
            frame(0, rows(&[("a", 1.0, "a")]));
            let two_rows = rows(&TWO_ROWS);
            frame(0, two_rows.clone());
            let running = frame(50, two_rows.clone());
            assert_ne!(running.next, UpdatePolicy::Finished, "the transitions ask for frames");

            // The whole list is hidden while its transitions run.
            let mut hidden = two_rows.clone();
            hide(&mut hidden, "Root");
            assert_keeps_the_tree(&hidden, &two_rows);
            for ms in [66, 82] {
                let drawn = frame(ms, hidden.clone());
                assert!(drawn.dots.is_empty(), "nothing of the list is drawn");
                assert_eq!(
                    drawn.next,
                    UpdatePolicy::Finished,
                    "{ms} ms: what runs in the hidden list asks for no frame"
                );
            }
        }
    }

    #[test]
    fn test_a_subtree_shown_again_is_drawn_as_its_customizations_say() {
        for hide in HIDES {
            let mut repository = list_of_rows();
            let mut cache = PreRenderCache::default();
            let start = Instant::now();
            let (two_rows, _) =
                frames_until_the_transitions_ended(&mut repository, &mut cache, start);
            let mut frame = |ms: u64, customizations: RenderCustomizations| {
                assert_keeps_the_tree(&customizations, &two_rows);
                let now = start + Duration::from_millis(ms);
                frame_at(&mut repository, &mut cache, now, customizations)
            };

            frame(300, first_row_hidden(&TWO_ROWS, hide));
            // While the row is hidden its dot is dimmed and its first text gets longer: the
            // text is laid out again in place, in a row that no pass walks.
            let changed = [("a", 0.5, "hello"), ("b", 1.0, "a")];
            frame(316, first_row_hidden(&changed, hide));
            let shown = frame(332, rows(&changed));

            let text = |says: &str, x: f32| (says.to_string(), x);
            assert_eq!(shown.dots, vec![0.5, 1.0]);
            assert_eq!(shown.texts[..2], [text("hello", 0.0), text("a", 50.0)]);
            let at = start + Duration::from_millis(332);
            assert_eq!(shown, first_frame_at(at, rows(&changed)), "as on a tree built for it");
        }
    }

    #[test]
    fn test_a_kept_frame_writes_no_bounds_into_a_subtree_that_is_not_drawn() {
        let mut repository = list_of_rows();
        let mut cache = PreRenderCache::default();
        let start = Instant::now();
        frames_until_the_transitions_ended(&mut repository, &mut cache, start);
        // The x that the tree holds for the second text of the first row.
        let second_text_x = |cache: &PreRenderCache| {
            let row = &cache.tree.as_ref().unwrap().children()[0];
            row.children()[1].layout_params().bounds().unwrap().x
        };
        let at = |ms: u64| start + Duration::from_millis(ms);
        let hide = HIDES[0];
        frame_at(&mut repository, &mut cache, at(300), first_row_hidden(&TWO_ROWS, hide));
        assert_eq!(second_text_x(&cache), 10.0);

        // The first text of the hidden row gets longer: the layout is kept, the text is laid
        // out again in place, and the second text moves in the layout. A frame does not walk
        // the tree to write that into nodes it does not draw.
        let longer = [("a", 1.0, "hello"), ("b", 1.0, "a")];
        frame_at(&mut repository, &mut cache, at(316), first_row_hidden(&longer, hide));
        assert_eq!(second_text_x(&cache), 10.0, "the hidden row was walked for its bounds");

        // The frame that shows the row writes them, and draws the text where it belongs.
        let shown = frame_at(&mut repository, &mut cache, at(332), rows(&longer));
        assert_eq!(second_text_x(&cache), 50.0);
        assert_eq!(shown.texts[1], ("a".to_string(), 50.0));
    }

    /// The frames of `list_of_rows` in which the first row is hidden 50 ms into the
    /// transitions that a second row started, and its dot is dimmed while it is hidden.
    /// Returns the customizations that show the row again, dot dimmed.
    fn frames_that_hide_a_row_in_its_transition(
        repository: &mut SquooshVariantRepository,
        cache: &mut PreRenderCache,
        start: Instant,
        hide: fn(&mut RenderCustomizations, &str),
    ) -> RenderCustomizations {
        let mut frame = |ms: u64, customizations: RenderCustomizations| {
            frame_at(repository, cache, start + Duration::from_millis(ms), customizations)
        };
        frame(0, rows(&[("a", 1.0, "a")]));
        frame(0, rows(&TWO_ROWS));
        let running = frame(50, rows(&TWO_ROWS));
        assert_ne!(running.next, UpdatePolicy::Finished, "the transitions run");
        frame(66, first_row_hidden(&TWO_ROWS, hide));
        let dimmed = [("a", 0.5, "a"), ("b", 1.0, "a")];
        frame(82, first_row_hidden(&dimmed, hide));
        rows(&dimmed)
    }

    #[test]
    fn test_a_subtree_hidden_in_its_transition_shows_what_changed_meanwhile() {
        for hide in HIDES {
            let mut repository = list_of_rows();
            let mut cache = PreRenderCache::default();
            let start = Instant::now();
            let dimmed =
                frames_that_hide_a_row_in_its_transition(&mut repository, &mut cache, start, hide);

            // Shown again long after the transitions' time, on the tree of the frames before.
            assert_keeps_the_tree(&dimmed, &rows(&TWO_ROWS));
            let at = start + Duration::from_millis(300);
            let shown = frame_at(&mut repository, &mut cache, at, dimmed.clone());
            assert_eq!(
                shown.dots,
                vec![0.5, 1.0],
                "the dot is drawn as its customization says, not as its transition ended"
            );
            assert_eq!(shown, first_frame_at(at, dimmed), "as on a tree built for it");
        }
    }

    #[test]
    fn test_a_subtree_hidden_in_its_transition_shows_what_changed_on_a_tree_built_again() {
        for hide in HIDES {
            let mut repository = list_of_rows();
            let mut cache = PreRenderCache::default();
            let start = Instant::now();
            let mut dimmed =
                frames_that_hide_a_row_in_its_transition(&mut repository, &mut cache, start, hide);

            // The frame that shows the row again also changes the structure somewhere else:
            // the tree is built again, and what ran in the old one moves over.
            change_what_builds_a_tree(&mut dimmed);
            assert_ne!(
                customization_hashes(&dimmed).structural,
                customization_hashes(&rows(&TWO_ROWS)).structural
            );
            let at = start + Duration::from_millis(300);
            let shown = frame_at(&mut repository, &mut cache, at, dimmed.clone());
            assert_eq!(
                shown.dots,
                vec![0.5, 1.0],
                "the dot is drawn as its customization says, not as its transition ended"
            );
            assert_eq!(shown, first_frame_at(at, dimmed), "as on a tree built for it");
        }
    }

    #[test]
    fn test_a_tree_built_again_measures_only_the_texts_that_are_new() {
        use crate::pre_renderer::layout::tests::CharWidthLayoutHelper;

        let mut repository = list_of_rows();
        let mut cache = PreRenderCache::default();
        let now = Instant::now();
        let mut customizations = rows(&TWO_ROWS);
        let first = frame_at(&mut repository, &mut cache, now, customizations.clone());
        let measured = CharWidthLayoutHelper::measured();
        assert!(measured > 0, "the first layout measures its texts");

        // The structure changes somewhere else: the tree and its layout are made again.
        change_what_builds_a_tree(&mut customizations);
        assert_ne!(
            customization_hashes(&customizations).structural,
            customization_hashes(&rows(&TWO_ROWS)).structural
        );
        let again = frame_at(&mut repository, &mut cache, now, customizations.clone());
        assert_eq!(
            CharWidthLayoutHelper::measured(),
            measured,
            "every text says what it said: none is measured again"
        );
        assert_eq!(again.texts, first.texts, "and each is drawn where it was");

        // A row that says something else, and the structure changes back: the new text is
        // measured, and what is drawn is what a tree built for it draws.
        let longer = [("a", 1.0, "a longer text"), ("b", 1.0, "a")];
        let changed = frame_at(&mut repository, &mut cache, now, rows(&longer));
        let measured_for_the_new_text = CharWidthLayoutHelper::measured();
        assert!(measured_for_the_new_text > measured, "a new text is measured");
        let built_for_it = first_frame_at(now, rows(&longer));
        let measured_by_a_tree_built_for_it =
            CharWidthLayoutHelper::measured() - measured_for_the_new_text;
        assert!(
            measured_for_the_new_text - measured < measured_by_a_tree_built_for_it,
            "only the new text: fewer calls than a tree that never measured the others makes"
        );
        assert_eq!(changed.texts, built_for_it.texts, "as on a tree built for it");
    }

    /// A column "Root" with the texts "Title" and "Below" and, between them, the list "Slot"
    /// and the box "Extra" with a text in it. The templates for the slot are the variants
    /// "Switch", a text, and "Slider", which is higher and has a list "Inner" of its own for
    /// "Knob"s. A node "Extra" is in the slider too, as names may repeat.
    ///
    /// Below them are two instances of the component "Card", "Card one" and "Card two". Its
    /// variant "state=edit" has another layout, a list "Keys" and an instance "Badge" of a
    /// component of its own. "Card one" makes the "field" of whatever variant it has fainter.
    fn panel() -> SquooshVariantRepository {
        use squoosh::drawable::bounds::Size;
        use squoosh::drawable::drawable::Drawable;
        use squoosh::drawable::layout::{Dimension, FlexDirection};
        use squoosh::drawable::shape::Shape;
        use squoosh::drawable::style::Style;
        use squoosh::view::{SquooshView, SquooshViewBuilder};

        let auto = || {
            let mut style = Style { opacity: 1.0, ..Style::default() };
            style.layout.flex_direction = FlexDirection::Column;
            style.layout.size.width = Dimension::Auto;
            style.layout.size.height = Dimension::Auto;
            style
        };
        let node = |name: &str, id: u32, variant: Option<&str>, children: Vec<SquooshView>| {
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .variant(variant.map(str::to_string))
                .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
                .style(auto())
                .children(children)
                .build()
        };
        let text = |name: &str, id: u32| {
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .drawable(Drawable::Text { content: "a".to_string(), res_name: None })
                .style(auto())
                .build()
        };
        // An instance has the first variant in the design.
        let instance = |name: &str, id: u32, set: &str, overrides| {
            let mut style = auto();
            style.layout.margin.top = Dimension::Points(5.0);
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .variant(Some("state=default".to_string()))
                .component_info(Some(new_component_info(name, name, set, overrides)))
                .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
                .style(style)
                .children(vec![text("of the design", id + 1)])
                .build()
        };
        let faint = squoosh::drawable::style_override::StyleOverride {
            opacity: Some(0.5),
            ..Default::default()
        };
        let faint_field = std::collections::HashMap::from([(
            "field".to_string(),
            squoosh::overrides::SquooshComponentOverrides {
                style: Some(faint),
                ..Default::default()
            },
        )]);
        let mut root = node(
            "Root",
            1,
            None,
            vec![
                text("Title", 2),
                node("Slot", 3, None, vec![text("placeholder", 4)]),
                node("Extra", 5, None, vec![text("extra text", 6)]),
                text("Below", 7),
                instance("Card one", 8, "Card", Some(faint_field)),
                instance("Card two", 10, "Card", None),
            ],
        );
        root.style_mut().node_size = Size::new(800.0, 600.0);

        let mut repository = SquooshVariantRepository::new(None);
        let mut add = |name: &str, view| {
            repository.insert(NodeQuery::name(name).encode(), view);
        };
        add("Root", root);
        add("Switch", node("Switch", 20, Some("on"), vec![text("label", 21)]));
        add(
            "Slider",
            node(
                "Slider",
                30,
                Some("off"),
                vec![
                    text("label", 31),
                    node("Inner", 32, None, vec![]),
                    node("Extra", 33, None, vec![text("extra text", 34)]),
                ],
            ),
        );
        add("Knob", node("Knob", 40, None, vec![text("label", 41), text("value", 42)]));
        let plain = node("state=default", 50, Some("state=default"), vec![text("field", 51)]);
        let mut edit = node(
            "state=edit",
            60,
            Some("state=edit"),
            vec![
                text("field", 61),
                node("Keys", 62, None, vec![]),
                instance("Badge", 63, "Badge", None),
            ],
        );
        edit.style_mut().layout.flex_direction = FlexDirection::Row;
        repository.add_variant("Card", "state=default", plain);
        repository.add_variant("Card", "state=edit", edit);
        for (state, id) in [("state=low", 70), ("state=high", 72)] {
            let badge = node(state, id, Some(state), vec![text(state, id + 1)]);
            repository.add_variant("Badge", state, badge);
        }
        repository
    }

    /// A list of `items`, each an id, its template and what its "label" says.
    fn items(items: &[(&str, &str, &str)]) -> ListCustomization {
        let item = |(id, template, label): &(&str, &str, &str)| {
            let mut texts = RenderCustomizations::new();
            texts.set_text_content("label", *label);
            customizations::render_customizations::ListItem::new(
                id.to_string(),
                id.to_string(),
                NodeSelector::simple_node(*template),
                texts,
            )
        };
        ListCustomization::new(items.iter().map(item).collect())
    }

    /// Everything a frame draws, entry by entry, but for the ids of its pictures.
    fn all_drawn(dl: &DisplayList, next: UpdatePolicy) -> Vec<String> {
        use display_list::DisplayListAppearance as A;
        let mut drawn: Vec<String> = dl
            .iter()
            .filter(|entry| !matches!(entry.appearance, A::BeginPicture { .. } | A::EndPicture { .. }))
            .map(|entry| format!("{entry:?}"))
            .collect();
        drawn.push(format!("next frame: {next:?}"));
        drawn
    }

    /// The structures of `panel` one after the other, each a change that is patched.
    fn panel_changes() -> Vec<RenderCustomizations> {
        use customizations::render_customizations::DisplayState::{Gone, Visible};
        let mut frames = Vec::new();
        let mut c = RenderCustomizations::new();
        c.set_text_content("Title", "Kitchen");
        c.set_list_override("Slot", items(&[("c", "Switch", "on")]));
        c.set_list_override("Inner", items(&[("k", "Knob", "low")]));
        c.set_list_override("Keys", items(&[("q", "Knob", "q")]));
        c.set_override("Card one", "state=default");
        c.set_override("Card two", "state=default");
        c.set_override("Badge", "state=low");
        frames.push(c.clone());
        // another component in the slot, with a list and a node "Extra" of its own
        c.set_list_override("Slot", items(&[("c", "Slider", "sixty five")]));
        frames.push(c.clone());
        // the list in it gets an item, and a text elsewhere says something else
        c.set_list_override("Inner", items(&[("k", "Knob", "low"), ("l", "Knob", "high")]));
        c.set_text_content("Title", "Living room");
        frames.push(c.clone());
        // both nodes "Extra" go, in the slot and outside
        c.set_display("Extra", Gone);
        frames.push(c.clone());
        // a list and what is around it change at once, while "Extra" is gone
        c.set_list_override("Slot", items(&[("b", "Slider", "b"), ("c", "Switch", "off")]));
        c.set_list_override("Inner", items(&[("l", "Knob", "high")]));
        frames.push(c.clone());
        // "Extra" comes back, and a node has a text that had none
        c.set_display("Extra", Visible);
        c.set_text_content("Below", "below it all");
        frames.push(c.clone());
        // the root goes and comes back, the slot is empty
        c.set_display("Root", Gone);
        frames.push(c.clone());
        c.set_display("Root", Visible);
        c.set_list_override("Slot", items(&[]));
        frames.push(c.clone());
        c.set_list_override("Slot", items(&[("c", "Switch", "on")]));
        frames.push(c.clone());
        // one card gets the other variant, with a list and an instance in it
        c.set_override("Card two", "state=edit");
        frames.push(c.clone());
        // both cards have it, and something else changes too
        c.set_override("Card one", "state=edit");
        c.set_list_override("Keys", items(&[("q", "Knob", "q"), ("w", "Knob", "w")]));
        frames.push(c.clone());
        // the instance inside, the same variant twice, while a card goes back
        c.set_override("Badge", "state=high");
        c.set_override("Card two", "state=default");
        frames.push(c.clone());
        // a card that is gone changes its variant and comes back
        c.set_display("Card one", Gone);
        c.set_override("Card one", "state=default");
        frames.push(c.clone());
        c.set_display("Card one", Visible);
        frames.push(c.clone());
        c.set_override("Card one", "state=edit");
        frames.push(c);
        frames
    }

    #[test]
    fn test_a_patched_tree_draws_what_a_tree_built_for_the_frame_draws() {
        let mut repository = panel();
        let mut cache = PreRenderCache::default();
        let now = Instant::now();
        let patched_before = pass_timing::trees_patched();
        let frames = panel_changes();
        for (index, customizations) in frames.iter().enumerate() {
            let customizations = customizations.clone();
            let patched =
                render_at(&mut repository, &mut cache, now, customizations.clone(), all_drawn);
            let built = render_at(
                &mut panel(),
                &mut PreRenderCache::default(),
                now,
                customizations,
                all_drawn,
            );
            assert_eq!(patched, built, "frame {index}");
        }
        assert_eq!(
            pass_timing::trees_patched() - patched_before,
            frames.len() as u32 - 1,
            "one tree was built, for the first frame"
        );
    }

    #[test]
    fn test_a_patched_tree_animates_as_a_tree_built_again() {
        use customizations::AnimationOverride;
        use harry_animation::animations::Animations;
        use harry_animation::api::RepeatType;
        use harry_animation::smooth_animation::{Easing, SmoothAnimation};

        let (mut patched_repository, mut built_repository) = (panel(), panel());
        let (mut patched, mut built) = (PreRenderCache::default(), PreRenderCache::default());
        let start = Instant::now();
        let mut in_transition = 0;
        for (index, mut customizations) in panel_changes().into_iter().enumerate() {
            for list in ["Slot", "Inner", "Card one", "Card two", "Badge"] {
                let smooth = SmoothAnimation::new(
                    Duration::from_millis(100),
                    RepeatType::NoRepeat,
                    Easing::linear(),
                );
                let animation = AnimationOverride::new_custom(None, Animations::Smooth(smooth));
                customizations.set_animation_override(list, animation);
            }
            // The change, frames on its way, and the next change before the transition ended.
            for ms in [0, 16, 60] {
                let now = start + Duration::from_millis(index as u64 * 80 + ms);
                let by_patch = render_at(
                    &mut patched_repository,
                    &mut patched,
                    now,
                    customizations.clone(),
                    all_drawn,
                );
                // Without the customizations its tree was built for, nothing is patched.
                built.tree_customizations = None;
                let by_build = render_at(
                    &mut built_repository,
                    &mut built,
                    now,
                    customizations.clone(),
                    all_drawn,
                );
                assert_eq!(by_patch, by_build, "change {index} after {ms} ms");
                in_transition += by_patch.last().is_some_and(|n| !n.contains("Finished")) as u32;
            }
        }
        assert!(in_transition > 5, "transitions ran: {in_transition}");
    }

    #[test]
    fn test_a_patch_leaves_the_other_nodes_alone() {
        fn versions(view: &squoosh::view::SquooshView, to: &mut Vec<(String, u32, u64)>) {
            to.push((view.node_name().to_string(), view.unique_id(), view.drawn_version()));
            view.children().iter().for_each(|child| versions(child, to));
        }
        let of = |cache: &PreRenderCache, name: &str| {
            let mut all = Vec::new();
            versions(cache.tree.as_ref().unwrap(), &mut all);
            all.into_iter().filter(|node| node.0 == name).collect::<Vec<_>>()
        };
        let mut repository = panel();
        let mut cache = PreRenderCache::default();
        let now = Instant::now();
        let changes = panel_changes();
        render_at(&mut repository, &mut cache, now, changes[0].clone(), |_, _| ());
        let title = of(&cache, "Title");
        let extra_text = of(&cache, "extra text");
        render_at(&mut repository, &mut cache, now, changes[1].clone(), |_, _| ());
        assert_eq!(of(&cache, "Title"), title, "the same node, drawn as before");
        assert_eq!(of(&cache, "extra text").last(), extra_text.last(), "also below the slot");
        for change in changes {
            render_at(&mut repository, &mut cache, now, change, |_, _| ());
            let mut all = Vec::new();
            versions(cache.tree.as_ref().unwrap(), &mut all);
            let unique: std::collections::HashSet<_> = all.iter().map(|node| node.1).collect();
            assert_eq!(unique.len(), all.len(), "every node has an id of its own");
        }
    }

    #[test]
    fn test_the_text_helper_reads_the_table_of_the_pre_renderer() {
        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("label", "hello");
        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
        // One table, not two that say the same: a table of its own for the helper was a copy
        // of every customization on every frame of every display.
        let table: &RenderCustomizations = &prerenderer.customizations;
        assert!(std::ptr::eq(prerenderer.text_helper.base_customizations(), table));
    }

    #[test]
    #[should_panic(expected = "Could not find node")]
    fn test_render_pipeline_error_handling_missing_node() {
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition::default();

        // Root exists
        let root_view = new_squoosh_rect_view("Root", 1, None);
        squoosh_variant_repository.insert(NodeQuery::name("Root").encode(), root_view);

        // Customization refers to missing node "MissingNode"
        let mut customizations = RenderCustomizations::new();
        let list_item = customizations::render_customizations::ListItem::new(
            "item1".to_string(),
            "item1_id".to_string(),
            NodeSelector::simple_node("MissingNode"),
            RenderCustomizations::new(),
        );
        customizations.set_list_override("Root", ListCustomization::new(vec![list_item]));

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);
        let mut cache = PreRenderCache::default();
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        // SAFETY: We transmute the backing slice's lifetime to 'static.
        // This is safe because `backing` is declared locally in the unit test, and we do
        // not move or drop it while `bump` is in use.
        let backing_static: &'static mut [core::mem::MaybeUninit<u8>] = unsafe {
            std::mem::transmute::<
                &mut [core::mem::MaybeUninit<u8>],
                &'static mut [core::mem::MaybeUninit<u8>],
            >(backing.as_mut_slice())
        };
        let mut bump = rustutils::bump::Bump::new_slice(backing_static);

        // Should panic
        prerenderer.render("Root", &mut cache, vec![], &mut bump, backing.len()).unwrap();
    }
}
