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
pub(crate) mod layout;
mod meters;
mod overrides;
pub(crate) mod pass_timing;
#[cfg(test)]
mod test_utils;
#[cfg(test)]
mod update_tests;

use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::pre_render_cache::{
    customization_hashes, followed_hashes, following_is_cheaper, hash_local_variable_collection,
    structural_changes, PreRenderCache, StructuralChange,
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
use std::collections::HashMap;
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
    ) -> Self {
        let customizations = Arc::new(customizations);
        let text_helper = TextHelper::shared(
            customizations.clone(),
            localized_content_provider.clone(),
            layout_helper_instance.clone(),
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
    pub fn render(
        &mut self,
        root_node_name: &str,
        pre_render_cache: &mut PreRenderCache,
        requested_updates: Vec<UpdatePolicy>,
    ) -> (DisplayList, UpdatePolicy) {
        let mut timer = pass_timing::FrameTimer::start();
        let mut squoosh_view;
        let customizations = self.customizations.clone();
        // The hashes of the frame's customizations. When the customizations of the last frame
        // and their hashes are at hand, only the nodes that this frame customizes differently
        // are hashed: a frame in which one opacity changed hashes one node, not every node
        // and every item of every list.
        let last_frame =
            pre_render_cache.last_customizations.as_deref().zip(pre_render_cache.last_hashes);
        let followed = last_frame.and_then(|(before, last)| {
            let changed = customizations.changed_since(before);
            following_is_cheaper(before, &customizations, &changed)
                .then(|| followed_hashes(last, before, &customizations, &changed))
        });
        #[cfg(test)]
        {
            pre_render_cache.hashes_followed += followed.is_some() as u32;
        }
        let hashes = followed.unwrap_or_else(|| customization_hashes(&customizations));
        #[cfg(test)]
        assert_eq!(
            hashes,
            customization_hashes(&customizations),
            "the hashes updated from the last frame's are the hashes of the frame"
        );
        let (current_structural_layout_hash, current_display_hash) =
            (hashes.structural, hashes.display);
        let current_local_variable_collection_hash =
            hash_local_variable_collection(&self.local_variable_collection);

        // Fetch the current set of design tokens and variables from the model.
        static DEFAULT_VARIABLES: DesignTokensAndVariables = DesignTokensAndVariables::default();
        let design_tokens_and_variables =
            self.design_tokens_and_variables.unwrap_or(&DEFAULT_VARIABLES);

        // We can only reuse the tree if the requested root node is the same as the one in the
        // cache.
        // NodeQuery::name(id).encode() returns the string key used in the repository.
        let current_root_key = NodeQuery::name(root_node_name).encode();

        // The tree of the last frame is this frame's but for the structural customizations.
        let same_tree_inputs = pre_render_cache.tree.is_some()
            && pre_render_cache.last_tokens == *design_tokens_and_variables
            && pre_render_cache.last_local_variable_collection_hash
                == current_local_variable_collection_hash
            && pre_render_cache.last_root_node_id == current_root_key;
        let reuse_resolved_tree = same_tree_inputs
            && pre_render_cache.last_structural_layout_hash == current_structural_layout_hash;

        // The nodes whose subtrees are built again in the tree of the last frame, when its
        // structural customizations differ from this frame's only in the variant or the list
        // items of some nodes. None: the tree is reused as it is, or built again.
        let changes = if same_tree_inputs && !reuse_resolved_tree {
            Self::changes_in_place(pre_render_cache, &customizations)
        } else {
            None
        };
        let keep_tree = reuse_resolved_tree || changes.is_some();

        // Texts whose content changed since the tree was built: set in place below and laid
        // out again where they are, the tree and the rest of the layout are kept.
        let mut changed_texts = Vec::new();
        // The tree of the previous frame, when this frame builds a new one: the animations
        // running in it move to the new tree (PASS 4). A reused tree carries its own.
        let mut previous_tree = None;
        // What a tree updated in place lost and got, for the layout and the animations.
        let mut tree_update = overrides::TreeUpdate::default();
        if keep_tree {
            log::trace!("*** Cache Hit: Reusing the tree ***");
            // Safe unwrap: same_tree_inputs checked is_some(). The frame works on the tree
            // itself, no copy: a frame writes only its drawn state (layout params, drawn
            // style, animations), the resolved design and texts stay.
            squoosh_view = pre_render_cache.tree.take().unwrap();
            if let (Some(changes), Some(before)) =
                (&changes, pre_render_cache.last_customizations.clone())
            {
                log::trace!("*** Updating {} subtree(s) in place ***", changes.len());
                tree_update = self.update_overrides(
                    &mut squoosh_view,
                    changes,
                    &before,
                    design_tokens_and_variables,
                    &mut pre_render_cache.next_list_item_uid,
                );
                pre_render_cache.last_structural_layout_hash = current_structural_layout_hash;
                timer.tree_updated(
                    tree_update.layout.len(),
                    tree_update.layout.values().map(|subtree| subtree.lost.len()).sum(),
                );
            }
            if pre_render_cache.last_content_hash != hashes.content {
                log::trace!("*** Texts changed: set in place ***");
                changed_texts = overrides::set_texts(&mut squoosh_view, &self.customizations);
                pre_render_cache.last_content_hash = hashes.content;
            }
        } else {
            log::trace!("*** Cache Miss: Rebuilding resolved tree ***");
            #[cfg(test)]
            {
                pre_render_cache.trees_built += 1;
            }
            let other_cause = if pre_render_cache.tree.is_none() {
                Some("the first frame of this tree")
            } else if pre_render_cache.last_root_node_id != current_root_key {
                Some("another root node")
            } else if pre_render_cache.last_tokens != *design_tokens_and_variables {
                Some("the design tokens or variables changed")
            } else if pre_render_cache.last_local_variable_collection_hash
                != current_local_variable_collection_hash
            {
                Some("the local variables changed")
            } else {
                None
            };
            pass_timing::log_rebuild_cause(
                other_cause,
                pre_render_cache.last_customizations.as_deref(),
                &self.customizations,
            );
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

            squoosh_view = self
                .squoosh_repository
                .get_squoosh_variant(&root_key)
                .unwrap_or_else(|| {
                    panic!(
                        "ERROR: Could not find node {:?} in SquooshVariantRepository.",
                        root_node
                    )
                })
                .clone();

            // PASS 1: Apply override customizations.
            log::trace!("*** Overrides ***");
            const CLONE_LISTVIEW_START_UID: u32 = 100000u32;
            let mut start_uid = CLONE_LISTVIEW_START_UID;
            self.perform_overrides(&mut squoosh_view, &mut start_uid);
            pre_render_cache.next_list_item_uid = start_uid;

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
            previous_tree = pre_render_cache.tree.take();
            pre_render_cache.last_structural_layout_hash = current_structural_layout_hash;
            pre_render_cache.last_content_hash = hashes.content;
            pre_render_cache.last_tokens = design_tokens_and_variables.clone();
            pre_render_cache.last_local_variable_collection_hash =
                current_local_variable_collection_hash;
            pre_render_cache.last_root_node_id = current_root_key;
        }

        pre_render_cache.last_display_hash = current_display_hash;
        pre_render_cache.last_customizations = Some(self.customizations.clone());
        pre_render_cache.last_hashes = Some(hashes);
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

        // A spent layout (DynamicLayout::is_spent) is computed anew, also for a kept tree.
        let reuse_layout = keep_tree
            && pre_render_cache.cached_layout.as_ref().is_some_and(|layout| !layout.is_spent())
            && (pre_render_cache.last_root_width - root_width).abs() < f32::EPSILON
            && (pre_render_cache.last_root_height - root_height).abs() < f32::EPSILON;

        let texts_relaid = reuse_layout && !changed_texts.is_empty();
        let subtrees_updated = reuse_layout && !tree_update.layout.is_empty();
        let mut layout_is_new = false;
        let dynamic_layout = if texts_relaid || subtrees_updated {
            log::trace!("*** Cache Hit: Laying out again what changed ***");
            // Safe unwrap: is_some checked above.
            let layout = pre_render_cache.cached_layout.as_mut().unwrap();
            // The layout follows the tree: the subtrees built again first, then the texts
            // (a changed text may be in one of them).
            let followed = match Arc::get_mut(layout) {
                Some(layout) => {
                    let followed = !subtrees_updated
                        || layout.update_subtrees(
                            &squoosh_view,
                            &tree_update.layout,
                            &self.text_helper,
                        );
                    if followed && texts_relaid {
                        layout.relayout_texts(&changed_texts, &self.text_helper);
                    }
                    followed
                }
                None => {
                    log::warn!("the cached layout is shared, computing it again");
                    false
                }
            };
            if followed {
                pre_render_cache.cached_layout.as_ref().unwrap()
            } else {
                layout_is_new = true;
                let layout = DynamicLayout::compute(&squoosh_view, &self.text_helper);
                pre_render_cache.cached_layout.insert(Arc::new(layout))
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

        // The bounds go into the tree when the layout is new. A kept layout, also one whose
        // texts were laid out again, needs no walk: the animation pass reads the layout itself
        // and writes each drawn node's bounds (apply_customization), and a node that is not
        // drawn gets them there on the frame it shows.
        if layout_is_new {
            dynamic_layout.apply_to_view(&mut squoosh_view);
        } else {
            // A subtree built again in the kept tree gets them as a new tree gets them, its
            // views that are not drawn too: a transition that starts from one of them later
            // starts where it was laid out.
            for path in &tree_update.paths {
                if let Some(view) = overrides::view_at(&mut squoosh_view, path) {
                    dynamic_layout.apply_to_view(view);
                }
            }
        }
        timer.mark(pass_timing::Pass::Layout);

        // PASS 4: Animate.
        log::trace!("*** Animate ***");
        let root_opacity = squoosh_view.style().opacity;
        // Every frame that keeps the tree although its structure changed, also when the
        // change finds no view of the tree (a variant of a node only a closed sheet's other
        // variant has): a tree built again would give every hidden view a new view's state.
        let updated_in_place = changes.is_some();
        let animation_request = self.animate_updated(
            &mut squoosh_view,
            dynamic_layout,
            root_opacity,
            previous_tree.as_mut(),
            false,
            &mut tree_update.previous,
            updated_in_place,
        );
        timer.mark(pass_timing::Pass::Animate);

        // PASS 5: Generate DL.
        log::trace!("*** Generate DL ***");
        let mut dl = DisplayList::new();
        self.generate_dl(&mut dl, &squoosh_view, squoosh_view.layout_params().bounds().cloned());
        timer.mark(pass_timing::Pass::GenerateDl);

        // The earliest update request of the drawn tree, from the animation pass (no walk of
        // its own: that walk went through every node, drawn or not, on every frame).
        let mut next_update = requested_updates.into_iter().min().unwrap_or(UpdatePolicy::Finished);
        let current_request = animation_request.into();
        if next_update > current_request {
            next_update = current_request;
        }
        // The tree stays for the next frame, moved, not copied.
        pre_render_cache.tree = Some(squoosh_view);
        drop(previous_tree);

        timer.mark(pass_timing::Pass::Finish);
        timer.finish(!keep_tree, layout_is_new, texts_relaid);
        (dl, next_update)
    }

    /// The nodes whose subtrees a frame with `customizations` builds again in the tree of the
    /// last frame (`update_overrides`), by name. None when that tree cannot take the frame's
    /// structural customizations in place: it is built again.
    fn changes_in_place<'b>(
        pre_render_cache: &PreRenderCache,
        customizations: &'b RenderCustomizations,
    ) -> Option<HashMap<&'b str, StructuralChange>> {
        // New list items take their unique IDs from a counter; a tree built again starts it
        // over.
        const LAST_LIST_ITEM_UID: u32 = u32::MAX / 2;
        // The layout follows an update by the unique IDs of the views.
        let layout = pre_render_cache.cached_layout.as_ref()?;
        if layout.has_shared_ids() || pre_render_cache.next_list_item_uid > LAST_LIST_ITEM_UID {
            return None;
        }
        let before = pre_render_cache.last_customizations.as_deref()?;
        // No difference found where the hashes differ: the tree is built again.
        structural_changes(before, customizations).filter(|changes| !changes.is_empty())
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

        let (dl, policy) = prerenderer.render(
            "Root",
            &mut cache,
            vec![
                UpdateInMillis(Duration::from_millis(1000)),
                UpdateInMillis(Duration::from_millis(500)),
            ],
        );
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
        let (dl, _) = prerenderer.render("Root", &mut PreRenderCache::default(), vec![]);
        let opacity = dl.iter().find_map(|entry| match (&entry.name, &entry.appearance) {
            (Some(name), DisplayListAppearance::Rect { style, .. }) if name == "Dot" => {
                Some(style.opacity)
            }
            _ => None,
        });
        assert_eq!(opacity, Some(1.0), "the item's opacity, not the 0 of the design");
        // The walk that made the list gave the text helper the item's customizations as the
        // item shares them: the helper copied none.
        assert_eq!(prerenderer.text_helper.subtrees_copied, 0);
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

        // Should panic
        prerenderer.render("Root", &mut cache, vec![]);
    }
}
