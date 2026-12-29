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

use crate::pre_renderer::layout::DynamicLayout;
use crate::pre_renderer::PreRenderer;
use customizations::render_customizations::{RenderCustomizationCollection, RenderCustomizations};
use customizations::{AnimationOverride, AnimationSpec, Customized};
use harry_animation::api::UpdateRequest;
use squoosh::drawable::bounds::Rect;
use squoosh::view::SquooshView;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The subtrees the animation pass leaves out because nothing in them changed, kept from frame
/// to frame in the `PreRenderCache`.
///
/// A frame whose tree and layout are kept from the frame before often changes one value, a
/// position override that slides a screen for example. Walking every node for it costs as
/// much as a frame that changed everything. A node is left out, with its subtree, when the
/// subtree asked for no frame the last time it was animated, nothing in it changed since,
/// and its parent gives it the same opacity: its drawn state is the one it would get again.
/// Android draws a moved RenderNode the same way, without recording it again.
///
/// Nodes in a list are always walked: their customizations are those of their item, inside
/// the customization of the list, and a change of one is not told apart.
#[derive(Clone, Default)]
pub struct StillSubtrees {
    /// The still subtrees, by the unique id of their root, with the opacity their parent gave
    /// them when they were last animated and the frame that animated them.
    still: HashMap<u32, (f32, u64)>,
    /// The number of the frame whose animation pass runs or ran last.
    frame: u64,
    /// For each node name, the unique ids of the nodes with that name and of their ancestors:
    /// what a change of the name's customizations makes walk again. Made for the kept tree.
    paths: HashMap<String, Vec<u32>>,
    /// The customizations of the last frame, to see what changed.
    last: Option<Arc<RenderCustomizations>>,
}

impl StillSubtrees {
    /// Starts the animation pass of a frame on `tree` with `customizations`. `tree_kept`: the
    /// tree is the one of the frame before; `layout_kept`: so is its layout. Subtrees are left
    /// out only when both are kept; otherwise every node is walked and what is still is
    /// learned again.
    pub(crate) fn begin_frame(
        &mut self,
        tree: &SquooshView,
        customizations: &Arc<RenderCustomizations>,
        tree_kept: bool,
        layout_kept: bool,
    ) {
        let last = self.last.replace(customizations.clone());
        self.frame += 1;
        if !tree_kept {
            self.paths.clear();
        }
        let Some(last) = last.filter(|_| tree_kept) else {
            self.still.clear();
            return;
        };
        if !layout_kept {
            self.still.clear();
        }
        if self.paths.is_empty() {
            index_paths(tree, &mut Vec::new(), &mut self.paths);
        }
        // The names whose customizations changed, with what they were and what they are.
        let before: HashMap<&String, &RenderCustomizationCollection> = last.iter().collect();
        let now: HashMap<&String, &RenderCustomizationCollection> = customizations.iter().collect();
        type Collection = RenderCustomizationCollection;
        type Change<'c> = (&'c String, Option<&'c Collection>, Option<&'c Collection>);
        let changed: Vec<Change> = now
            .iter()
            .filter(|(name, is)| before.get(*name) != Some(*is))
            .map(|(name, is)| (*name, before.get(*name).copied(), Some(*is)))
            .chain(
                before
                    .iter()
                    .filter(|(name, _)| !now.contains_key(*name))
                    .map(|(name, was)| (*name, Some(*was), None)),
            )
            .collect();
        let texts = changed.iter().filter(|(_, was, is)| {
            was.and_then(|c| c.get_text()) != is.and_then(|c| c.get_text())
                || was.and_then(|c| c.get_list_customization())
                    != is.and_then(|c| c.get_list_customization())
        });
        super::pass_timing::texts_changed(texts.map(|(name, _, _)| name.as_str()));
        for (name, _, _) in changed {
            for id in self.paths.get(name).into_iter().flatten() {
                self.still.remove(id);
            }
        }
    }

    /// The unique ids of the nodes of `tree` with one of `names`, and of the nodes above them.
    pub(crate) fn nodes_to<'n>(
        &mut self,
        tree: &SquooshView,
        names: impl Iterator<Item = &'n String>,
    ) -> HashSet<u32> {
        if self.paths.is_empty() {
            index_paths(tree, &mut Vec::new(), &mut self.paths);
        }
        names.filter_map(|name| self.paths.get(name)).flatten().copied().collect()
    }

    /// Nodes of the kept tree were replaced: where the names are is found again.
    pub(crate) fn nodes_replaced(&mut self) {
        self.paths.clear();
    }

    /// Whether the node `id`, given `parent_opacity`, can be left out with its subtree.
    fn is_still(&self, id: u32, parent_opacity: f32) -> bool {
        self.still.get(&id).is_some_and(|(opacity, _)| *opacity == parent_opacity)
    }

    /// The frame since which the subtree of the node `id` is still, when the animation pass
    /// of this frame left it out: the frame that animated it last. A subtree that is still
    /// since the same frame as when it was drawn before is drawn the same way again. None
    /// also for a node this frame animated: something in it or above it changed, and what is
    /// still below it is asked for by itself.
    pub(crate) fn still_since(&self, id: u32) -> Option<u64> {
        self.still.get(&id).map(|(_, since)| *since).filter(|since| *since < self.frame)
    }

    /// The node `id` was animated: `still` when nothing in its subtree asks for a frame.
    fn animated(&mut self, id: u32, parent_opacity: f32, still: bool) {
        if still {
            self.still.insert(id, (parent_opacity, self.frame));
        } else {
            self.still.remove(&id);
        }
    }

    /// The node `id` was not drawn: what happened to it meanwhile is not followed.
    fn not_drawn(&mut self, id: u32) {
        self.still.remove(&id);
    }
}

/// Puts the unique ids of `view` and its ancestors (`path`) under its name, and so on down.
fn index_paths(view: &SquooshView, path: &mut Vec<u32>, paths: &mut HashMap<String, Vec<u32>>) {
    path.push(view.unique_id());
    paths.entry(view.node_name().to_string()).or_default().extend_from_slice(path);
    for child in view.children() {
        index_paths(child, path, paths);
    }
    path.pop();
}

impl<'a> PreRenderer<'a> {
    /// Compares the current view tree against the previous frame and updates animation states.
    ///
    /// This method recursively traverses the `view` tree. For each node, it looks up the
    /// corresponding node in `previous_view` (from the last frame) to calculate transitions
    /// and other animations.
    ///
    /// # Arguments
    ///
    /// * `view` - The current frame's resolved view tree.
    /// * `dynamic_layout` - The computed layout for the current frame.
    /// * `parent_opacity` - The opacity of the parent node, used to inherit opacity values.
    /// * `previous_view` - The resolved view tree from the previous frame (if any).
    /// * `animate_all_changes` - If true, forces animation of all property changes, even if
    ///   the node identity hasn't changed.
    /// * `still` - The subtrees left out because nothing in them changed, see `StillSubtrees`.
    /// * `replaced` - The nodes of a kept tree whose children were replaced, by unique id, as
    ///   they were before: what was in them is the previous view of what is in them now.
    #[allow(clippy::too_many_arguments)]
    pub fn animate(
        &mut self,
        view: &mut SquooshView,
        dynamic_layout: &DynamicLayout,
        parent_opacity: f32,
        previous_view: Option<&mut SquooshView>,
        animate_all_changes: bool,
        still: &mut StillSubtrees,
        replaced: &mut HashMap<u32, SquooshView>,
    ) -> UpdateRequest {
        self.animate_recursive(
            view,
            dynamic_layout,
            parent_opacity,
            previous_view,
            animate_all_changes,
            &None,
            &None,
            &self.customizations,
            still,
            replaced,
            false,
        )
    }

    /// Animates `view` and its subtree and returns the earliest update request in it.
    #[allow(clippy::too_many_arguments)]
    fn animate_recursive(
        &self,
        view: &mut SquooshView,
        dynamic_layout: &DynamicLayout,
        parent_opacity: f32,
        previous_view: Option<&mut SquooshView>,
        animate_all_changes: bool,
        parent_animation_override: &Option<AnimationOverride>,
        inherited_spec: &Option<AnimationSpec>,
        customizations: &RenderCustomizations,
        still: &mut StillSubtrees,
        replaced: &mut HashMap<u32, SquooshView>,
        in_list: bool,
    ) -> UpdateRequest {
        // Only a kept tree has replaced nodes, and it has no previous view of its own.
        let mut before = replaced.remove(&view.unique_id());
        let mut previous_view = match before.as_mut() {
            Some(before) => Some(before),
            None => previous_view,
        };
        // `customizations` is the scope of the node: the global one, or inside a list item the
        // item's own (as in generation, get_customized_children).
        let view_customization = customizations.get(view.node_name());
        // What the display list does not draw (generate_dl_recursive: hidden, or at opacity 0)
        // is not animated either, and asks for no frame. Its subtree was walked on every frame
        // for nothing, and what ran in it when it was hidden kept the frames coming. It is
        // animated again from the frame that shows it.
        let visible = view_customization.get_visibility().unwrap_or(true);
        let opaque = view_customization.get_opacity().unwrap_or(1.0) > 0.0;
        if !visible || !opaque {
            still.not_drawn(view.unique_id());
            return UpdateRequest::None;
        }
        // A node animated by a new tree compares itself with the old one: never left out.
        if previous_view.is_none()
            && !animate_all_changes
            && still.is_still(view.unique_id(), parent_opacity)
        {
            return UpdateRequest::None;
        }
        super::pass_timing::node_animated();
        let layout = dynamic_layout.get_layout(view.unique_id()).unwrap();

        // Fetch the bounding box from the computed layout.
        let bounds = Rect::new(layout.left, layout.top, layout.width, layout.height);

        // Calculate the effective animation override for this node, incorporating parent
        // overrides where applicable (e.g., inheriting delays).
        let custom_animation =
            view_customization.and_then(|c| c.get_animation_customization().cloned());
        let effective_runtime_override = custom_animation
            .map(|override_spec| {
                override_spec.inherit_from_parent(parent_animation_override.as_ref())
            })
            .or_else(|| parent_animation_override.clone());

        let (delayed_animation_for_children, spec_for_children) = view.animate_changes(
            self.now,
            &mut previous_view,
            animate_all_changes,
            view_customization,
            &bounds,
            &effective_runtime_override,
            inherited_spec,
        );

        view.apply_customization(view_customization, parent_opacity, &bounds);

        let opacity = view.layout_params().opacity().cloned().unwrap_or(parent_opacity);
        let should_animate_children = view.should_animate_children();

        // The children of a list node are its items, each with its own customizations.
        let item_scopes: Vec<&RenderCustomizations> = view_customization
            .and_then(|c| c.get_list_customization())
            .map(|list| list.items().iter().map(|item| item.render_customization()).collect())
            .unwrap_or_default();

        // The view's own request, of the animation it runs.
        let mut request = *view.update_request();
        let children_in_list = in_list || !item_scopes.is_empty();
        for (child_index, child) in view.children_mut().enumerate() {
            let child_customizations = item_scopes.get(child_index).copied().unwrap_or(customizations);
            // Find the child in the previous view tree that matches this child in
            // the current tree.
            let previous_child = previous_view.as_mut().and_then(|view| {
                // Get the name of this child node to help find the
                // corresponding node in the previous view tree, but be sure
                // to check for variant changes.
                let child_view_name = child.node_name();

                // Look up the node with this child's name in the previous
                // view tree. The subtree rooted at the resulting child will
                // be passed down into the next level of recursion.
                let child_view = view.enter_child(child_view_name);
                if child_view.is_none() {
                    // This is expected in cases when new views appeared since the
                    // last frame.
                    log::trace!(
                        "Cannot enter {:?} Squoosh view (expected if new views appeared)",
                        &child_view_name
                    );
                }
                child_view
            });
            // Allow the animation flag recurse into children where the previous frame contained
            // the same node (with possibly different properties). Therefore more than just one
            // level of child nodes will be animated, but only if there was a matching node.
            let should_animate_children =
                should_animate_children | (animate_all_changes && previous_child.is_some());
            // Recursively animate this child and its children.
            let child_request = self.animate_recursive(
                child,
                dynamic_layout,
                opacity,
                previous_child,
                should_animate_children,
                &delayed_animation_for_children,
                &spec_for_children,
                child_customizations,
                still,
                replaced,
                children_in_list,
            );
            if child_request < request {
                request = child_request;
            }
        }
        super::pass_timing::node_done(
            *view.update_request() == UpdateRequest::UpdateNextFrame,
            request == UpdateRequest::None,
        );
        let subtree_still = request == UpdateRequest::None && !children_in_list;
        still.animated(view.unique_id(), parent_opacity, subtree_still);
        request
    }
}
