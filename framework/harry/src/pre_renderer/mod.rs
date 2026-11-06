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

mod animation;
mod generation;
pub(crate) use generation::BumpExt;
pub(crate) mod layout;
mod meters;
mod overrides;
mod pass_timing;
mod tree_worker;
#[cfg(test)]
mod test_utils;

use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::pre_render_cache::{
    customization_hashes, hash_local_variable_collection, BaselineCache, PreRenderCache,
};
use crate::pre_renderer::layout::DynamicLayout;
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

    /// The customizations to apply in this render pass.
    pub customizations: RenderCustomizations,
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
        let text_helper = TextHelper::new(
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

        let reuse_resolved_tree = pre_render_cache.cached_resolved_tree.is_some()
            && pre_render_cache.last_structural_layout_hash == current_structural_layout_hash
            && pre_render_cache.last_tokens == *design_tokens_and_variables
            && pre_render_cache.last_local_variable_collection_hash
                == current_local_variable_collection_hash
            && pre_render_cache.last_root_node_id == current_root_key;

        // Texts whose content changed since the cached tree was built: set in place below and
        // laid out again where they are, the tree and the rest of the layout are kept.
        let mut changed_texts = Vec::new();
        if reuse_resolved_tree {
            log::trace!("*** Cache Hit: Reusing resolved tree ***");
            let generation = pre_render_cache.cached_tree_generation;
            squoosh_view =
                tree_worker::take_spare(&pre_render_cache.spare_resolved_tree, generation)
                    .unwrap_or_else(|| {
                        // Safe unwrap: reuse_resolved_tree checked is_some().
                        (**pre_render_cache.cached_resolved_tree.as_ref().unwrap()).clone()
                    });
            if pre_render_cache.last_content_hash != hashes.content {
                log::trace!("*** Texts changed: set in place ***");
                changed_texts = overrides::set_texts(&mut squoosh_view, &self.customizations);
                // The cached tree gets the texts too, so the next frames start from them; when
                // the worker still holds it, the hash stays old and the next frame sets them.
                if let Some(tree) =
                    pre_render_cache.cached_resolved_tree.as_mut().and_then(Arc::get_mut)
                {
                    overrides::set_texts(tree, &self.customizations);
                    pre_render_cache.last_content_hash = hashes.content;
                }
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

            // Update the cache.
            if let Some(old) =
                pre_render_cache.cached_resolved_tree.replace(Arc::new(squoosh_view.clone()))
            {
                tree_worker::drop_shared_later(old);
            }
            pre_render_cache.cached_tree_generation += 1;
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

        let texts_relaid = reuse_layout && !changed_texts.is_empty();
        let dynamic_layout = if texts_relaid {
            log::trace!("*** Cache Hit: Laying the changed texts out again ***");
            // Safe unwrap: is_some checked above.
            let layout = pre_render_cache.cached_layout.as_mut().unwrap();
            match Arc::get_mut(layout) {
                Some(layout) => {
                    layout.relayout_texts(&changed_texts, &self.text_helper);
                    pre_render_cache.cached_layout.as_ref().unwrap()
                }
                None => {
                    log::warn!("the cached layout is shared, computing it again");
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
            let layout = DynamicLayout::compute(&squoosh_view, &self.text_helper);
            let layout = Arc::new(layout);

            pre_render_cache.last_root_width = root_width;
            pre_render_cache.last_root_height = root_height;
            pre_render_cache.cached_layout.insert(layout)
        };

        dynamic_layout.apply_to_view(&mut squoosh_view);
        timer.mark(pass_timing::Pass::Layout);

        // PASS 4: Animate.
        log::trace!("*** Animate ***");
        let root_opacity = squoosh_view.style().opacity;
        self.animate(
            &mut squoosh_view,
            dynamic_layout,
            root_opacity,
            pre_render_cache.previous_squoosh_view.as_mut(),
            false,
        );
        timer.mark(pass_timing::Pass::Animate);

        // PASS 5: Generate DL.
        log::trace!("*** Generate DL ***");
        // Calculate the display list capacity dynamically based on the allocator's total capacity.
        // We budget a portion of the allocator's space (e.g., 25%) for drawing instructions.
        let entry_size = std::mem::size_of::<display_list::DisplayListEntry>();
        let entries_capacity = (allocator_capacity / 4 / entry_size).max(2048);
        let entries =
            allocator.alloc_vec::<display_list::DisplayListEntry<'bump>>(entries_capacity)?;
        let mut dl = DisplayList::new(entries);
        self.generate_dl(
            &mut dl,
            &squoosh_view,
            squoosh_view.layout_params().bounds().cloned(),
            allocator,
        )?;
        timer.mark(pass_timing::Pass::GenerateDl);

        squoosh_view.refresh_update_request();
        // Moved, not cloned: the tree is not used past this point, and a deep copy of every
        // view and style per frame was the next largest cost after the layout pass.
        if let Some(old) = pre_render_cache.previous_squoosh_view.replace(squoosh_view) {
            tree_worker::drop_later(old);
        }
        // Copy the resolved tree for the next frame while this one is drawn.
        if let Some(tree) = &pre_render_cache.cached_resolved_tree {
            tree_worker::prepare_spare(
                tree,
                pre_render_cache.cached_tree_generation,
                &pre_render_cache.spare_resolved_tree,
            );
        }

        let mut next_update = requested_updates.into_iter().min().unwrap_or(UpdatePolicy::Finished);
        if let Some(squoosh_view) = &pre_render_cache.previous_squoosh_view {
            let current_request = (*squoosh_view.update_request()).into();
            if next_update > current_request {
                next_update = current_request;
            }
        }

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
