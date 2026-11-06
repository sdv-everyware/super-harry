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
use customizations::render_customizations::RenderCustomizations;
use customizations::{AnimationOverride, Customized};
use squoosh::drawable::bounds::Rect;
use squoosh::view::SquooshView;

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
    pub fn animate(
        &mut self,
        view: &mut SquooshView,
        dynamic_layout: &DynamicLayout,
        parent_opacity: f32,
        previous_view: Option<&mut SquooshView>,
        animate_all_changes: bool,
    ) {
        let default_anim = self.default_animation_spec.clone().map(AnimationOverride::Custom);
        self.animate_recursive(
            view,
            dynamic_layout,
            parent_opacity,
            previous_view,
            animate_all_changes,
            &default_anim,
            &self.customizations,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn animate_recursive(
        &self,
        view: &mut SquooshView,
        dynamic_layout: &DynamicLayout,
        parent_opacity: f32,
        mut previous_view: Option<&mut SquooshView>,
        animate_all_changes: bool,
        parent_animation_override: &Option<AnimationOverride>,
        customizations: &RenderCustomizations,
    ) {
        // `customizations` is the scope of the node: the global one, or inside a list item the
        // item's own (as in generation, get_customized_children).
        let view_customization = customizations.get(view.node_name());
        let layout = dynamic_layout.get_layout(view.unique_id()).unwrap();

        // Fetch the bounding box from the computed layout.
        let bounds = Rect::new(layout.left, layout.top, layout.width, layout.height);

        // Calculate the effective animation override for this node, incorporating parent
        // overrides where applicable (e.g., inheriting delays).
        let custom_animation =
            view_customization.and_then(|c| c.get_animation_customization().cloned());
        let effective_runtime_override = custom_animation
            .map(|override_spec| {
                override_spec.with_parent_delay(parent_animation_override.as_ref())
            })
            .or_else(|| parent_animation_override.clone());

        view.animate_changes(
            self.now,
            &mut previous_view,
            animate_all_changes,
            view_customization,
            &bounds,
            &effective_runtime_override,
        );

        view.apply_customization(view_customization, parent_opacity, &bounds);

        let delayed_animation_for_children = effective_runtime_override;

        let opacity = view.layout_params().opacity().cloned().unwrap_or(parent_opacity);
        let should_animate_children = view.should_animate_children();

        // The children of a list node are its items, each with its own customizations.
        let item_scopes: Vec<&RenderCustomizations> = view_customization
            .and_then(|c| c.get_list_customization())
            .map(|list| list.items().iter().map(|item| item.render_customization()).collect())
            .unwrap_or_default();

        for (child_index, child) in view.children_mut().enumerate() {
            let child_customizations = item_scopes.get(child_index).copied().unwrap_or(customizations);
            // Find the child in the previous view tree that matches this child in
            // the current tree.
            let previous_child = previous_view.as_mut().and_then(|view| {
                // Get the name of this child node to help find the
                // corresponding node in the previous view tree, but be sure
                // to check for variant changes.
                let child_view_name = child.node_name().to_string();
                let parent_view_name = view.node_name().to_string();

                // Look up the node with this child's name in the previous
                // view tree. The subtree rooted at the resulting child will
                // be passed down into the next level of recursion.
                let child_view = view.enter_child(&child_view_name);
                if child_view.is_none() {
                    // This is expected in cases when new views appeared since the
                    // last frame.
                    log::trace!(
                        "Cannot enter {:?} Squoosh view on parent: {:?}",
                        &child_view_name,
                        parent_view_name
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
            self.animate_recursive(
                child,
                dynamic_layout,
                opacity,
                previous_child,
                should_animate_children,
                &delayed_animation_for_children,
                child_customizations,
            );
        }
    }
}
