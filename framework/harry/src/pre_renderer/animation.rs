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
use harry_animation::api::UpdateRequest;
use squoosh::drawable::bounds::Rect;
use squoosh::view::SquooshView;
use std::collections::HashMap;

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
    ) -> UpdateRequest {
        self.animate_updated(
            view,
            dynamic_layout,
            parent_opacity,
            previous_view,
            animate_all_changes,
            &mut HashMap::new(),
            false,
        )
    }

    /// As `animate`, for a tree that was updated in place (`update_overrides`): `replaced`
    /// has, by `unique_id`, the view each updated view was in the last frame. It is the
    /// previous view of that view and its subtree, as the tree of the last frame is the
    /// previous view of a tree built again. What the pass does not take (a view that is not
    /// drawn) is left in `replaced`. With `updated_in_place`, a subtree that is not drawn gets
    /// the drawn state of a new tree's views (`SquooshView::reset_drawn_state`, the layout's
    /// bounds), as a tree built again would give it: it shows later as it would after one.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn animate_updated(
        &mut self,
        view: &mut SquooshView,
        dynamic_layout: &DynamicLayout,
        parent_opacity: f32,
        previous_view: Option<&mut SquooshView>,
        animate_all_changes: bool,
        replaced: &mut HashMap<u32, SquooshView>,
        updated_in_place: bool,
    ) -> UpdateRequest {
        let default_anim = self.default_animation_spec.clone().map(AnimationOverride::Custom);
        self.animate_recursive(
            view,
            dynamic_layout,
            parent_opacity,
            previous_view,
            animate_all_changes,
            &default_anim,
            &self.customizations,
            replaced,
            updated_in_place,
        )
    }

    /// Animates `view` and its subtree and returns the earliest update request in it (the
    /// view keeps it, `SquooshView::update_request`). A subtree that is not drawn asks for
    /// nothing: what was running in it when it was hidden must not keep the frames coming.
    #[allow(clippy::too_many_arguments)]
    fn animate_recursive(
        &self,
        view: &mut SquooshView,
        dynamic_layout: &DynamicLayout,
        parent_opacity: f32,
        previous_view: Option<&mut SquooshView>,
        animate_all_changes: bool,
        parent_animation_override: &Option<AnimationOverride>,
        customizations: &RenderCustomizations,
        replaced: &mut HashMap<u32, SquooshView>,
        updated_in_place: bool,
    ) -> UpdateRequest {
        // `customizations` is the scope of the node: the global one, or inside a list item the
        // item's own (as in generation, get_customized_children).
        let view_customization = customizations.get(view.node_name());
        // What the display list does not draw (generate_dl_recursive: hidden, or at opacity 0:
        // a closed sheet, a hidden tab, a page out of view) is not animated either. Its subtree
        // was walked on every frame for nothing; it is animated again from the frame it shows.
        // A transition that starts in that frame starts from the state the node was last drawn
        // in; a node never drawn starts from the state of a new view (`SquooshViewParams::
        // initial`: opacity 0). Without a transition a node shows its target at once.
        let visible = view_customization.get_visibility().unwrap_or(true);
        let drawn = view_customization.get_opacity().unwrap_or(1.0) > 0.0;
        if !visible || !drawn {
            super::pass_timing::node_animated(true);
            if updated_in_place {
                // A tree built again would build this subtree anew: initial state, the
                // layout's bounds, nothing running. The kept one gets the same, or it would
                // show later from its last drawn state and place.
                view.reset_drawn_state_recursive();
                dynamic_layout.apply_to_view(view);
            }
            return UpdateRequest::None;
        }
        super::pass_timing::node_animated(false);
        // A view updated in place this frame: the view it replaced is its previous view.
        let mut replaced_view =
            if replaced.is_empty() { None } else { replaced.remove(&view.unique_id()) };
        let mut previous_view = replaced_view.as_mut().or(previous_view);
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

        let mut descendants = UpdateRequest::None;
        for (child_index, child) in view.children_mut().enumerate() {
            let child_customizations =
                item_scopes.get(child_index).copied().unwrap_or(customizations);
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
            let request = self.animate_recursive(
                child,
                dynamic_layout,
                opacity,
                previous_child,
                should_animate_children,
                &delayed_animation_for_children,
                child_customizations,
                replaced,
                updated_in_place,
            );
            if request < descendants {
                descendants = request;
            }
        }
        view.merge_update_request(descendants)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pre_renderer::test_utils::tests::{
        create_test_prerenderer, MockLocalizedContentProvider,
    };
    use crate::text_helper::TextHelper;
    use dc_bundle::design_compose_definition::DesignComposeDefinition;
    use harry_animation::animations::Animations;
    use harry_animation::api::RepeatType;
    use harry_animation::smooth_animation::{Easing, SmoothAnimation};
    use squoosh::drawable::bounds::Size;
    use squoosh::drawable::layout::Dimension;
    use squoosh::drawable::style::Style;
    use squoosh::repository::SquooshVariantRepository;
    use squoosh::view::SquooshViewBuilder;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// "root" with a "sheet" that holds a "sheet/card".
    fn sheet_with_card() -> SquooshView {
        let node = |name: &str, id: u32, side: f32, children: Vec<SquooshView>| {
            let mut style = Style::default();
            style.layout.size.width = Dimension::Points(side);
            style.layout.size.height = Dimension::Points(side);
            style.node_size = Size::new(side, side);
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .style(style)
                .children(children)
                .build()
        };
        node(
            "root",
            1,
            400.0,
            vec![node("sheet", 2, 300.0, vec![node("sheet/card", 3, 200.0, vec![])])],
        )
    }

    /// The card fades to half over a second.
    fn fade() -> RenderCustomizations {
        let mut customizations = RenderCustomizations::new();
        customizations.set_opacity("sheet/card", 0.5);
        customizations.set_animation_override(
            "sheet/card",
            AnimationOverride::new_custom(
                None,
                Animations::Smooth(SmoothAnimation::new(
                    Duration::from_secs(1),
                    RepeatType::NoRepeat,
                    Easing::linear(),
                )),
            ),
        );
        customizations
    }

    /// Animates `root` after `previous` with `customizations`, as a frame does, and returns
    /// the update request of the tree.
    fn frame(
        root: &mut SquooshView,
        previous: Option<&mut SquooshView>,
        customizations: RenderCustomizations,
    ) -> UpdateRequest {
        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let text_helper = TextHelper::new(
            customizations.clone(),
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            None,
        );
        let layout = DynamicLayout::compute(root, &text_helper);
        let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
        prerenderer.animate(root, &layout, 1.0, previous, true)
    }

    /// A tree as a frame leaves it while the card's fade runs.
    fn fading() -> SquooshView {
        let mut first = sheet_with_card();
        assert_eq!(frame(&mut first, None, RenderCustomizations::new()), UpdateRequest::None);
        let mut second = sheet_with_card();
        assert_ne!(
            frame(&mut second, Some(&mut first), fade()),
            UpdateRequest::None,
            "the fade runs"
        );
        second
    }

    #[test]
    fn test_a_subtree_that_is_not_drawn_asks_for_no_frames() {
        let mut previous = fading();
        assert_ne!(
            frame(&mut sheet_with_card(), Some(&mut previous), fade()),
            UpdateRequest::None,
            "the sheet shows: its card's fade asks for the next frame"
        );

        let mut hidden = fade();
        hidden.set_visibility("sheet", false);
        let mut previous = fading();
        assert_eq!(
            frame(&mut sheet_with_card(), Some(&mut previous), hidden),
            UpdateRequest::None,
            "the sheet hidden: what runs in it asks for nothing"
        );

        let mut transparent = fade();
        transparent.set_opacity("sheet", 0.0);
        let mut previous = fading();
        assert_eq!(
            frame(&mut sheet_with_card(), Some(&mut previous), transparent),
            UpdateRequest::None,
            "the sheet at opacity 0: the same"
        );
    }
}
