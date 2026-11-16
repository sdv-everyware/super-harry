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

use crate::design_tokens_and_variables::variable_resolution;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::pre_render_cache::{same_list_item, StructuralChange};
use crate::pre_renderer::layout::UpdatedSubtree;
use crate::pre_renderer::PreRenderer;
use customizations::render_customizations::{
    DisplayState, ListItem, NodeSelector, RenderCustomizations,
};
use customizations::Customized;
use dc_bundle::definition::NodeQuery;
use squoosh::repository::SquooshVariantRepository;
use squoosh::view::SquooshView;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

impl<'a> PreRenderer<'a> {
    /// Performs all override customizations (variant swaps, list expansion, text/style overrides)
    /// on the given view tree.
    ///
    /// This method modifies the `squoosh_view` in place. It handles:
    /// - Swapping component instances with their specified variants.
    /// - Expanding list items based on list customizations.
    /// - Applying text and style overrides.
    ///
    /// # Arguments
    ///
    /// * `squoosh_view` - The view tree to apply overrides to.
    /// * `new_uid_start` - A counter for generating unique IDs for new nodes created during
    ///   expansion (e.g. list items).
    pub fn perform_overrides(&mut self, squoosh_view: &mut SquooshView, new_uid_start: &mut u32) {
        self.perform_overrides_recursive(squoosh_view, new_uid_start);
    }

    fn perform_overrides_recursive(
        &mut self,
        squoosh_view: &mut SquooshView,
        new_uid_start: &mut u32,
    ) {
        self.swap_with_variant_override(squoosh_view);
        self.perform_overrides_after_swap(squoosh_view, new_uid_start);
    }

    /// Swaps a view with the variant its customization names, if it names one.
    fn swap_with_variant_override(&self, squoosh_view: &mut SquooshView) {
        let view_customization = self.customizations.get(squoosh_view.node_name());

        if let Some(variant_name) = view_customization.get_override() {
            let Some(component) = squoosh_view.component_info() else {
                panic!(
                    "Component has to be defined for overridden views. Component missing for {}",
                    squoosh_view.node_name()
                );
            };

            let query_string = self.squoosh_repository.make_variant_query_string(
                variant_name.clone(),
                component.component_set_name.clone(),
            );
            if let Some(variant_view) = self.squoosh_repository.get_squoosh_variant(&query_string) {
                // Use the new encapsulated method to perform the swap
                squoosh_view.swap_with_variant(variant_view);
            } else {
                panic!(
                    "ERROR: Could not find node {:?} in SquooshVariantRepository (variant: {:?}).",
                    squoosh_view.node_name(),
                    &variant_name
                );
            }
        }
    }

    /// The overrides of a view that follow its variant swap: its list items, the component
    /// overrides of its subtree and the overrides of its children.
    fn perform_overrides_after_swap(
        &mut self,
        squoosh_view: &mut SquooshView,
        new_uid_start: &mut u32,
    ) {
        // When a list customization was specified, clear the existing children and add the
        // listed nodes in the same order.
        let customizations = self.customizations.clone();
        let view_customization = customizations.get(squoosh_view.node_name());
        if let Some(list_customization) = view_customization.get_list_customization() {
            let mut current_children = squoosh_view.take_children();
            current_children.clear();

            for item in list_customization.items() {
                if let Some(cloned_view) =
                    self.clone_list_item(squoosh_view.node_name(), item, new_uid_start)
                {
                    current_children.push(cloned_view);
                }
            }
            squoosh_view.set_children(current_children);
        }

        // Apply component overrides (text, style) to the current SquooshView and its descendants.
        self.apply_component_overrides(squoosh_view);

        // Recursively perform overrides on this view's children.
        for child in squoosh_view.children_mut() {
            self.perform_overrides_recursive(child, new_uid_start);
        }
    }

    /// Clones the view a list item names for the list `list_name`, with unique IDs of its own
    /// and the name the animation system knows the item by. None for an item that names no
    /// view.
    fn clone_list_item(
        &mut self,
        list_name: &str,
        item: &ListItem,
        new_uid_start: &mut u32,
    ) -> Option<SquooshView> {
        let node_selector = item.node_selector();
        let query_string = match node_selector {
            NodeSelector::None => return None,
            NodeSelector::Node { node_id } => NodeQuery::name(node_id).encode(),
            NodeSelector::ComponentWithVariant { component_id, variant_qualifier } => self
                .squoosh_repository
                .make_variant_query_string(variant_qualifier.clone(), component_id.clone()),
        };

        // Check if the node is in the repository.
        // If not, try to lazy-load it from the document.
        if self.squoosh_repository.get_squoosh_variant(&query_string).is_none() {
            // If we are looking for a specific node, try to find it directly.
            if let Some(view_proto) = self.doc.views.get(&query_string) {
                self.squoosh_repository.ingest_view(
                    self.doc,
                    view_proto,
                    query_string.clone(),
                    &self.customizations,
                );
            } else {
                // If we are looking for a component variant, the variant itself might not
                // be a top-level entry in doc.views (it's a child of the component set).
                // We need to find the component set and ingest it; that will ingest all its
                // variants.
                if let NodeSelector::ComponentWithVariant { component_id, .. } = node_selector {
                    // Use the standard key for the repository.
                    let component_set_key = NodeQuery::component_set(component_id.clone()).encode();
                    // Use the helper to find the view in the doc (handling key variations).
                    if let Some(component_set_view) =
                        SquooshVariantRepository::find_component_set(self.doc, component_id)
                    {
                        self.squoosh_repository.ingest_view(
                            self.doc,
                            component_set_view,
                            component_set_key,
                            &self.customizations,
                        );
                    }
                }
            }
        }

        let Some(view_to_clone) = self.squoosh_repository.get_squoosh_variant(&query_string) else {
            panic!(
                "Could not find node with selector {:?} for list customization \
                 in view {:?}",
                node_selector, list_name
            );
        };
        let mut cloned_view = view_to_clone.clone();
        // Reassign new UIDs for the cloned node and its children.
        *new_uid_start = Self::bump_list_item_uid(&mut cloned_view, *new_uid_start);

        // Renaming is required for the animation system to correctly match list items
        // across frames. Using the parent list's node_name and the item's unique ID
        // ensures uniqueness across different lists and within the same list.
        cloned_view.set_node_name(list_item_name(list_name, item));
        Some(cloned_view)
    }

    /// Updates the resolved tree of the last frame in place: the subtree of every view that
    /// `changes` names is built again, as `perform_overrides` and the variable resolution
    /// build it in a new tree. The other views stay as they are, with their drawn state.
    ///
    /// # Arguments
    ///
    /// * `squoosh_view` - The resolved tree of the last frame.
    /// * `changes` - The views to update, by name (`structural_changes`).
    /// * `before` - The customizations the tree was built with.
    /// * `design_tokens_and_variables` - The design tokens and variables of the tree.
    /// * `new_uid_start` - The counter of `perform_overrides`, going on from the tree's last
    ///   build.
    pub(crate) fn update_overrides(
        &mut self,
        squoosh_view: &mut SquooshView,
        changes: &HashMap<&str, StructuralChange>,
        before: &RenderCustomizations,
        design_tokens_and_variables: &DesignTokensAndVariables,
        new_uid_start: &mut u32,
    ) -> TreeUpdate {
        let mut update = TreeUpdate::default();
        let context = UpdateContext { changes, before, design_tokens_and_variables };
        let customizations = self.customizations.clone();
        self.update_overrides_recursive(
            squoosh_view,
            &context,
            &customizations,
            &HashMap::new(),
            &mut Vec::new(),
            new_uid_start,
            &mut update,
        );
        update
    }

    /// Looks for the views to update in `view` and its subtree. `scope` is the customizations
    /// `view` is looked up in as the animation pass looks it up (`animate_recursive`): the
    /// frame's, or inside a list item the item's. `inherited_modes` are the explicit variable
    /// modes of the views above it, `path` the child indices from the root to it.
    #[allow(clippy::too_many_arguments)]
    fn update_overrides_recursive(
        &mut self,
        view: &mut SquooshView,
        context: &UpdateContext,
        scope: &RenderCustomizations,
        inherited_modes: &HashMap<String, String>,
        path: &mut Vec<usize>,
        new_uid_start: &mut u32,
        update: &mut TreeUpdate,
    ) {
        // The children the walk goes on into: all of them, or those a list kept. What was
        // built again is complete.
        let mut kept = None;
        match context.changes.get(view.node_name()) {
            Some(StructuralChange::Variant) => {
                update.paths.push(path.clone());
                self.rebuild_with_variant(view, context, inherited_modes, new_uid_start, update);
                return;
            }
            Some(StructuralChange::List) => {
                update.paths.push(path.clone());
                kept = Some(self.rebuild_list_items(
                    view,
                    context,
                    scope,
                    inherited_modes,
                    new_uid_start,
                    update,
                ));
            }
            None => {}
        }
        if view.children().is_empty() {
            return;
        }
        let own_modes;
        let modes = if view.explicit_variable_modes().is_empty() {
            inherited_modes
        } else {
            own_modes = with_modes(inherited_modes, view.explicit_variable_modes());
            &own_modes
        };
        // The children of a list are its items, each with its own customizations, found as
        // the animation pass finds them.
        let view_customization = scope.get(view.node_name());
        let items = view_customization
            .get_list_customization()
            .map(|list_customization| list_customization.items());
        for (index, child) in view.children_mut().enumerate() {
            if kept.as_ref().is_some_and(|kept: &HashSet<u32>| !kept.contains(&child.unique_id())) {
                continue;
            }
            let child_scope = items
                .and_then(|items| items.get(index))
                .map(|list_item| list_item.render_customization())
                .unwrap_or(scope);
            path.push(index);
            self.update_overrides_recursive(
                child,
                context,
                child_scope,
                modes,
                path,
                new_uid_start,
                update,
            );
            path.pop();
        }
    }

    /// Builds the subtree of a view again that is swapped with another variant.
    fn rebuild_with_variant(
        &mut self,
        view: &mut SquooshView,
        context: &UpdateContext,
        inherited_modes: &HashMap<String, String>,
        new_uid_start: &mut u32,
        update: &mut TreeUpdate,
    ) {
        // The view alone takes the place of the view: the swap keeps of it what a view of a
        // new tree keeps (its place in its parent, its identity), the rest is the variant. It
        // starts with the drawn state of a new view; the view it was is its previous view.
        let children = view.take_children();
        let mut alone = view.clone();
        alone.reset_drawn_state();
        view.set_children(children);
        let previous = std::mem::replace(view, alone);

        self.swap_with_variant_override(view);
        self.perform_overrides_after_swap(view, new_uid_start);
        self.resolve_variables_in_subtree(view, context, inherited_modes);

        let mut lost = Vec::new();
        for child in previous.children() {
            collect_unique_ids(child, &mut lost);
        }
        update.layout.insert(view.unique_id(), UpdatedSubtree { lost, kept: HashSet::new() });
        update.previous.insert(view.unique_id(), previous);
    }

    /// Gives a view the children of its list customization. A child whose list item did not
    /// change is kept, with its drawn state; the others are cloned, overridden and resolved
    /// as in a new tree. Returns the `unique_id`s of the children kept.
    fn rebuild_list_items(
        &mut self,
        view: &mut SquooshView,
        context: &UpdateContext,
        scope: &RenderCustomizations,
        inherited_modes: &HashMap<String, String>,
        new_uid_start: &mut u32,
        update: &mut TreeUpdate,
    ) -> HashSet<u32> {
        let customizations = self.customizations.clone();
        let view_customization = customizations.get(view.node_name());
        let items = view_customization
            .get_list_customization()
            .map(|list_customization| list_customization.items().as_slice())
            .unwrap_or_default();

        let mut old_children: Vec<Option<SquooshView>> =
            view.take_children().into_iter().map(Some).collect();
        // The view as the last frame drew it, for the animation pass: with the children the
        // view loses, see below. The list itself starts with the drawn state of a new view, as
        // in a tree built again.
        let mut previous = view.clone();
        view.reset_drawn_state();

        // A list whose change starts an animation animates every child from the view it
        // replaces: no child is kept then, each has a previous view of its own.
        let reusable = if view.animates_changes(scope.get(view.node_name())) {
            HashMap::new()
        } else {
            reusable_children(view.node_name(), context.before, items, &old_children)
        };

        let mut children = Vec::with_capacity(items.len());
        let mut kept = HashSet::new();
        let mut is_new = Vec::with_capacity(items.len());
        for item in items {
            let reused =
                reusable.get(item.unique_id()).and_then(|index| old_children[*index].take());
            if let Some(child) = reused {
                kept.insert(child.unique_id());
                children.push(child);
                is_new.push(false);
            } else if let Some(child) = self.clone_list_item(view.node_name(), item, new_uid_start)
            {
                children.push(child);
                is_new.push(true);
            }
        }
        view.set_children(children);

        // What the overrides pass does to the children of a list in a new tree: the component
        // overrides of the list's subtree, then the overrides of each child; then the
        // variables, with the modes of the list itself.
        let modes = with_modes(inherited_modes, view.explicit_variable_modes());
        for (child, is_new) in view.children_mut().zip(is_new) {
            if !is_new {
                continue;
            }
            self.apply_component_overrides(child);
            self.perform_overrides_recursive(child, new_uid_start);
            self.resolve_variables_in_subtree(child, context, &modes);
        }

        let lost_children: Vec<SquooshView> = old_children.into_iter().flatten().collect();
        let mut lost = Vec::new();
        for child in &lost_children {
            collect_unique_ids(child, &mut lost);
        }
        previous.set_children(lost_children);
        update.layout.insert(view.unique_id(), UpdatedSubtree { lost, kept: kept.clone() });
        update.previous.insert(view.unique_id(), previous);
        kept
    }

    /// Resolves the variables of a subtree built again, as the tree's were resolved.
    fn resolve_variables_in_subtree(
        &self,
        view: &mut SquooshView,
        context: &UpdateContext,
        inherited_modes: &HashMap<String, String>,
    ) {
        let variable_map =
            self.doc.variable_map.as_ref().expect("Variable map missing from document");
        variable_resolution::resolve_variables_in_subtree(
            variable_map,
            context.design_tokens_and_variables,
            self.local_variable_collection.clone(),
            inherited_modes,
            view,
        )
        .expect("Error resolving variables in document");
    }

    fn apply_component_overrides(&self, squoosh_view: &mut SquooshView) {
        let view_customization = self.customizations.get(squoosh_view.node_name());

        // If the view is explicitly set to "gone", treat it as display: none.
        // This ensures it takes up no space during the layout pass (Pass 3).
        if let Some(DisplayState::Gone) = view_customization.get_display() {
            squoosh_view.style_mut().layout.display = squoosh::drawable::layout::Display::None;
        }

        if let Some(text_override) = view_customization.get_text() {
            squoosh_view.set_text(text_override.clone());
        }

        // Apply style overrides if available from SquooshComponentOverrides.
        if let Some(component_info) = squoosh_view.component_info() {
            if let Some(overrides_table) =
                component_info.overrides_table.get(squoosh_view.node_name())
            {
                // Apply style overrides from the overrides_table
                if let Some(style_override) = &overrides_table.style {
                    squoosh_view.apply_style_override(style_override.clone());
                }
            }
        }

        // Recursively apply overrides to children.
        for child in squoosh_view.children_mut() {
            self.apply_component_overrides(child);
        }
    }

    /// Assigns new unique IDs to a SquooshView and its children, starting from a given UID.
    ///
    /// This function is used to assign new UIDs to views that are cloned when a list
    /// customization is applied. It recursively traverses the SquooshView tree, assigning
    /// a new UID to each view and returning the next available UID.
    fn bump_list_item_uid(view: &mut SquooshView, uid_start: u32) -> u32 {
        let mut uid_start = uid_start;
        view.set_unique_id(uid_start);
        uid_start += 1u32;

        for child in view.children_mut() {
            uid_start = Self::bump_list_item_uid(child, uid_start);
        }

        uid_start
    }
}

/// What `PreRenderer::update_overrides` did to the resolved tree, for the passes that follow.
#[derive(Default)]
pub(crate) struct TreeUpdate {
    /// The views whose subtree was built again, by `unique_id`: what the layout has to add
    /// and to drop (`DynamicLayout::update_subtrees`).
    pub layout: HashMap<u32, UpdatedSubtree>,
    /// The same views as the last frame drew them, each with the children it lost: the
    /// previous views of this frame's animation pass.
    pub previous: HashMap<u32, SquooshView>,
    /// Where those views are: the child indices from the root to each (`view_at`). Their
    /// subtrees get the bounds of the layout as a new tree gets them.
    pub paths: Vec<Vec<usize>>,
}

/// The view at `path`, the child indices from `root` down.
pub(crate) fn view_at<'v>(
    root: &'v mut SquooshView,
    path: &[usize],
) -> Option<&'v mut SquooshView> {
    let mut view = root;
    for &index in path {
        view = view.children_mut().nth(index)?;
    }
    Some(view)
}

/// What `PreRenderer::update_overrides` carries through the tree.
struct UpdateContext<'a> {
    changes: &'a HashMap<&'a str, StructuralChange>,
    before: &'a RenderCustomizations,
    design_tokens_and_variables: &'a DesignTokensAndVariables,
}

/// The explicit variable modes below a view: `inherited` from the views above it, with its
/// `own` on top.
fn with_modes(
    inherited: &HashMap<String, String>,
    own: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut modes = inherited.clone();
    modes.extend(own.clone());
    modes
}

/// The `unique_id`s of `view` and of the views below it.
fn collect_unique_ids(view: &SquooshView, unique_ids: &mut Vec<u32>) {
    unique_ids.push(view.unique_id());
    for child in view.children() {
        collect_unique_ids(child, unique_ids);
    }
}

/// The children of the list `list_name` that stay when the list gets `items`: by the
/// `unique_id` of the list item, the index of the child cloned for it in `children`. A child
/// stays when its item is in the list as it was `before` (`same_list_item`).
fn reusable_children<'a>(
    list_name: &str,
    before: &RenderCustomizations,
    items: &'a [ListItem],
    children: &[Option<SquooshView>],
) -> HashMap<&'a str, usize> {
    let mut reusable = HashMap::new();
    let before = before.get(list_name);
    let Some(before) = before.get_list_customization() else {
        // The children are the design's, not items.
        return reusable;
    };
    // An item that names no view has no child, yet the customizations of a child are those
    // of the item at its index among all items (get_customized_children): with such an item
    // in the list a kept child could have other customizations than in a tree built again.
    if before.items().iter().chain(items).any(|item| *item.node_selector() == NodeSelector::None) {
        return reusable;
    }
    // The children were cloned for the items that name a view, in their order.
    let cloned: Vec<&ListItem> =
        before.items().iter().filter(|item| *item.node_selector() != NodeSelector::None).collect();
    if cloned.len() != children.len() {
        return reusable;
    }
    let was: HashMap<&str, usize> =
        cloned.iter().enumerate().map(|(index, item)| (item.unique_id(), index)).collect();
    if was.len() != cloned.len() {
        // Two items with one id: which child is whose is not known.
        return reusable;
    }
    for item in items {
        let Some(&index) = was.get(item.unique_id()) else { continue };
        let is_the_child = children[index]
            .as_ref()
            .is_some_and(|child| child.node_name() == list_item_name(list_name, item));
        if is_the_child && same_list_item(cloned[index], item) {
            reusable.insert(item.unique_id(), index);
        }
    }
    reusable
}

/// The name of the view cloned for `item` of the list `list_name`.
fn list_item_name(list_name: &str, item: &ListItem) -> String {
    format!("{}@$List-{}", list_name, item.unique_id())
}

/// Sets the texts of `customizations` in a resolved tree in place, as the overrides pass sets
/// them when it builds the tree: a text in a list item from the item's customizations first,
/// then the global ones (as the text helper resolves it for measuring and drawing). Returns
/// the nodes whose text changed, each with the customizations of the item it is in (None
/// outside items), for `DynamicLayout::relayout_texts`.
pub(crate) fn set_texts(
    view: &mut SquooshView,
    customizations: &RenderCustomizations,
) -> Vec<(u32, Option<Arc<RenderCustomizations>>)> {
    // `item`: the customizations of the list item the node is in. `shared` is the same table
    // behind an Arc for the layout's measure function, made when the first text of the item
    // changes: a copy of every item's table on every text change (the clock's seconds, each
    // second) was most of this pass.
    fn visit<'a>(
        view: &mut SquooshView,
        global: &'a RenderCustomizations,
        item: Option<&'a RenderCustomizations>,
        shared: &mut Option<Arc<RenderCustomizations>>,
        changed: &mut Vec<(u32, Option<Arc<RenderCustomizations>>)>,
    ) {
        // The text the customizations give this node, when it is not the one it has. Only a
        // text node is looked up: most nodes are shapes and frames.
        let new_text = view.text().and_then(|current| {
            let name = view.node_name();
            item.and_then(|item| item.get(name))
                .or_else(|| global.get(name))
                .and_then(|customization| customization.get_text())
                .filter(|text| *text != current)
                .cloned()
        });
        if let Some(text) = new_text {
            view.set_text(text);
            let scope =
                item.map(|item| shared.get_or_insert_with(|| Arc::new(item.clone())).clone());
            changed.push((view.unique_id(), scope));
        }
        if view.children().is_empty() {
            return;
        }
        // The children of a list node are its items, each with its own customizations. Only
        // such a node needs its name kept while its children are visited.
        let scope = item.unwrap_or(global);
        let is_list = scope
            .get(view.node_name())
            .is_some_and(|customization| customization.get_list_customization().is_some());
        if !is_list {
            for child in view.children_mut() {
                visit(child, global, item, shared, changed);
            }
            return;
        }
        let name = view.node_name().to_string();
        let items = scope
            .get(&name)
            .and_then(|customization| customization.get_list_customization())
            .map(|list| list.items());
        for (index, child) in view.children_mut().enumerate() {
            match items.and_then(|items| items.get(index)) {
                Some(list_item) => {
                    let mut item_shared = None;
                    visit(
                        child,
                        global,
                        Some(list_item.render_customization()),
                        &mut item_shared,
                        changed,
                    );
                }
                None => visit(child, global, item, shared, changed),
            }
        }
    }
    let mut changed = Vec::new();
    visit(view, customizations, None, &mut None, &mut changed);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pre_renderer::test_utils::tests::{
        create_test_prerenderer, new_component_info, new_squoosh_rect_view, TestRepositoryHelper,
    };
    use customizations::render_customizations::{
        DisplayState, ListCustomization, RenderCustomizations,
    };
    use dc_bundle::definition::NodeQuery;
    use dc_bundle::design_compose_definition::DesignComposeDefinition;
    use squoosh::drawable::style::Style;
    use squoosh::drawable::style_override::StyleOverride;
    use squoosh::overrides::SquooshComponentOverrides;
    use squoosh::repository::SquooshVariantRepository;
    use squoosh::view::SquooshViewBuilder;
    use std::collections::HashMap;

    #[test]
    fn test_apply_component_overrides_gone_state() {
        use squoosh::drawable::layout::Display;

        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition::default();

        let mut view = new_squoosh_rect_view("GoneView", 1, None);

        let mut customizations = RenderCustomizations::new();
        customizations.set_display("GoneView", DisplayState::Gone);

        let prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);

        prerenderer.apply_component_overrides(&mut view);

        assert_eq!(view.style().layout.display, Display::None);

        // Test that it's NOT gone if visibility is false (Invisible)
        let mut view2 = new_squoosh_rect_view("HiddenView", 2, None);
        let mut customizations2 = RenderCustomizations::new();
        customizations2.set_visibility("HiddenView", false); // Map to Invisible

        let prerenderer2 =
            create_test_prerenderer(&doc, customizations2, &mut squoosh_variant_repository);

        prerenderer2.apply_component_overrides(&mut view2);
        assert_eq!(view2.style().layout.display, Display::Flex);
    }

    #[test]
    fn test_perform_overrides_variant_swap() {
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition::default();

        // Original component (parent) instance
        let parent_component_info =
            new_component_info("parent_id", "parent_name", "ComponentSet", None);
        let mut parent_view =
            new_squoosh_rect_view("ComponentInstance", 100, Some(parent_component_info.clone()));

        // Variant A (not used in swap, but part of a component set)
        let variant_a_view = new_squoosh_rect_view(
            "VariantA",
            200,
            Some(new_component_info("variant_a_id", "VariantA", "ComponentSet", None)),
        );
        squoosh_variant_repository.add_variant("ComponentSet", "VariantA", variant_a_view);

        // Variant B with distinct style and variant name to verify swap and preservation
        let variant_b_view = SquooshViewBuilder::new()
            .node_name("VariantB".to_string())
            .unique_id(300)
            .component_info(Some(new_component_info(
                "variant_b_id",
                "VariantB",
                "ComponentSet",
                None,
            )))
            .variant(Some("VariantB".to_string()))
            .style(Style { opacity: 0.5, ..Default::default() })
            .build();

        squoosh_variant_repository.add_variant("ComponentSet", "VariantB", variant_b_view.clone());

        let mut customizations = RenderCustomizations::new();
        // Request to swap ComponentInstance with VariantB
        customizations.set_override("ComponentInstance", "VariantB".to_string());

        let mut new_uid_start = 1000u32;

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);
        prerenderer.perform_overrides(&mut parent_view, &mut new_uid_start);

        // Verify that properties from VariantB were swapped, and identity (name/ID) was preserved
        assert_eq!(parent_view.style().opacity, 0.5, "Opacity should be swapped from VariantB");
        assert_eq!(
            parent_view.variant(),
            &Some("VariantB".to_string()),
            "Variant name should be updated from VariantB"
        );
        assert_eq!(
            parent_view.node_name(),
            "ComponentInstance",
            "Original node name must be preserved"
        );
        assert_eq!(parent_view.unique_id(), 100, "Original unique_id must be preserved");

        // new_uid_start should NOT be incremented for component swap
        assert_eq!(new_uid_start, 1000);
    }

    #[test]
    fn test_perform_overrides_text_override() {
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition::default();

        // Initialize with Drawable::Text so set_text works
        let mut text_view = SquooshViewBuilder::new()
            .node_name("TextView".to_string())
            .unique_id(100)
            .drawable(squoosh::drawable::drawable::Drawable::Text {
                content: "Original Text".to_string(),
                res_name: None,
            })
            .build();

        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("TextView", "New Text Value".to_string());

        let mut new_uid_start = 1000u32;

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);
        prerenderer.perform_overrides(&mut text_view, &mut new_uid_start);

        assert_eq!(text_view.text().unwrap(), "New Text Value");
        assert_eq!(new_uid_start, 1000);
    }

    #[test]
    fn test_perform_overrides_style_override() {
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition::default();

        let mut overrides_table = HashMap::new();
        let style_override = StyleOverride { opacity: Some(0.5), ..Default::default() };
        overrides_table.insert(
            "StyledView".to_string(),
            SquooshComponentOverrides { style: Some(style_override.clone()), ..Default::default() },
        );

        let component_info = new_component_info(
            "component_id",
            "component_name",
            "ComponentSet",
            Some(overrides_table),
        );
        let mut styled_view = new_squoosh_rect_view("StyledView", 100, Some(component_info));

        let customizations = RenderCustomizations::new();
        // No direct customization here, relies on component_info

        let mut new_uid_start = 1000u32;

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);
        prerenderer.perform_overrides(&mut styled_view, &mut new_uid_start);

        assert_eq!(styled_view.style().opacity, 0.5);
        assert_eq!(new_uid_start, 1000);
    }

    #[test]
    fn test_perform_overrides_list_customization() {
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition::default();

        // Define a template view for list items
        let template_view = new_squoosh_rect_view("ListItemTemplate", 1, None);
        // Insert with the key expected by NodeSelector::Node
        let key = NodeQuery::name("ListItemTemplate").encode();
        squoosh_variant_repository.insert(key, template_view.clone());

        let mut parent_view = new_squoosh_rect_view("ParentList", 100, None);
        parent_view.set_children(vec![new_squoosh_rect_view("OriginalChild", 101, None)]);

        let mut customizations = RenderCustomizations::new();
        let list_items = vec![
            customizations::render_customizations::ListItem::new(
                "item1".to_string(),
                "item1_id".to_string(),
                NodeSelector::simple_node("ListItemTemplate"),
                RenderCustomizations::new(),
            ),
            customizations::render_customizations::ListItem::new(
                "item2".to_string(),
                "item2_id".to_string(),
                NodeSelector::simple_node("ListItemTemplate"),
                RenderCustomizations::new(),
            ),
        ];
        let list_customization = ListCustomization::new(list_items.clone());
        customizations.set_list_override("ParentList", list_customization);

        let mut new_uid_start = 100000u32;

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);
        prerenderer.perform_overrides(&mut parent_view, &mut new_uid_start);

        // Assert that children are replaced and UIDs are remapped
        assert_eq!(parent_view.children().len(), 2);
        assert_eq!(
            parent_view.children()[0].node_name(),
            format!("ParentList@$List-{}", list_items[0].unique_id())
        );
        assert_eq!(parent_view.children()[0].unique_id(), 100000);
        assert_eq!(
            parent_view.children()[1].node_name(),
            format!("ParentList@$List-{}", list_items[1].unique_id())
        );
        assert_eq!(parent_view.children()[1].unique_id(), 100001);
        assert_eq!(new_uid_start, 100002);
    }

    #[test]
    fn test_squoosh_list_customization_detached_template() {
        use dc_bundle::view::View;
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let mut doc = DesignComposeDefinition::default();

        // "Root" is in the repo
        let mut parent_view = new_squoosh_rect_view("Root", 100, None);

        // "Template" is NOT in the repo initially. We add it to the doc.
        let template_view_proto =
            View { name: "Template".to_string(), unique_id: 200, ..Default::default() };
        doc.views.insert(NodeQuery::name("Template").encode(), template_view_proto);

        let mut customizations = RenderCustomizations::new();
        let list_items = vec![customizations::render_customizations::ListItem::new(
            "item1".to_string(),
            "item1_id".to_string(),
            NodeSelector::simple_node("Template"),
            RenderCustomizations::new(),
        )];
        let list_customization = ListCustomization::new(list_items.clone());
        customizations.set_list_override("Root", list_customization);

        let mut new_uid_start = 100000u32;

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);

        // This should NO LONGER panic because we perform lazy loading from `doc`.
        prerenderer.perform_overrides(&mut parent_view, &mut new_uid_start);

        // Assert that the child was added
        assert_eq!(parent_view.children().len(), 1);
        assert_eq!(
            parent_view.children()[0].node_name(),
            format!("Root@$List-{}", list_items[0].unique_id())
        );
        // Verify it's now in the repository
        assert!(prerenderer
            .squoosh_repository
            .get_squoosh_variant(&NodeQuery::name("Template").encode())
            .is_some());
    }

    #[test]
    fn test_squoosh_list_customization_detached_variant() {
        use dc_bundle::view::view_data::Container;
        use dc_bundle::view::view_data::View_data_type;
        use dc_bundle::view::ComponentInfo;
        use dc_bundle::view::View;
        use dc_bundle::view::ViewData;
        use dc_bundle::view_shape::view_shape::Box;
        use dc_bundle::view_shape::view_shape::Shape as ShapeEnum;
        use dc_bundle::view_shape::ViewShape;

        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let mut doc = DesignComposeDefinition::default();

        // "Root" is in the repo
        let mut parent_view = new_squoosh_rect_view("Root", 100, None);

        fn make_rect_shape() -> ViewShape {
            ViewShape {
                shape: Some(ShapeEnum::Rect(Box { ..Default::default() })),
                ..Default::default()
            }
        }

        // "ComponentSet" is detached (not reachable from Root).
        // It contains "VariantA".
        let variant_a = View {
            name: "VariantA".to_string(),
            unique_id: 201,
            component_info: protobuf::MessageField::some(ComponentInfo {
                id: "variant_a_id".to_string(),
                name: "VariantA".to_string(),
                component_set_name: "ComponentSet".to_string(),
                ..Default::default()
            }),
            data: protobuf::MessageField::some(ViewData {
                view_data_type: Some(View_data_type::Container(Container {
                    shape: protobuf::MessageField::some(make_rect_shape()),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            ..Default::default()
        };
        let component_set = View {
            name: "ComponentSet".to_string(),
            unique_id: 200,
            data: protobuf::MessageField::some(ViewData {
                view_data_type: Some(View_data_type::Container(Container {
                    children: vec![variant_a],
                    shape: protobuf::MessageField::some(make_rect_shape()),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            ..Default::default()
        };
        doc.views.insert(NodeQuery::name("ComponentSet").encode(), component_set);

        let mut customizations = RenderCustomizations::new();
        let list_items = vec![customizations::render_customizations::ListItem::new(
            "item1".to_string(),
            "item1_id".to_string(),
            NodeSelector::component_variant("ComponentSet", "VariantA"),
            RenderCustomizations::new(),
        )];
        let list_customization = ListCustomization::new(list_items.clone());
        customizations.set_list_override("Root", list_customization);

        let mut new_uid_start = 100000u32;

        let mut prerenderer =
            create_test_prerenderer(&doc, customizations, &mut squoosh_variant_repository);

        // This should succeed now
        prerenderer.perform_overrides(&mut parent_view, &mut new_uid_start);

        // Assert that the child was added
        assert_eq!(parent_view.children().len(), 1);
        assert_eq!(
            parent_view.children()[0].node_name(),
            format!("Root@$List-{}", list_items[0].unique_id())
        );
        // Verify it's now in the repository
        let variant_key = prerenderer
            .squoosh_repository
            .make_variant_query_string("VariantA".to_string(), "ComponentSet".to_string());
        assert!(prerenderer.squoosh_repository.get_squoosh_variant(&variant_key).is_some());
    }

    #[test]
    fn test_set_texts_in_place_global_and_list_item() {
        use squoosh::drawable::drawable::Drawable;
        use squoosh::view::SquooshViewBuilder;
        let text = |name: &str, id: u32, s: &str| {
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .drawable(Drawable::Text { content: s.to_string(), res_name: None })
                .build()
        };
        let mut clone = new_squoosh_rect_view("list@$List-a", 3, None);
        clone.set_children(vec![text("label", 4, "old"), text("other", 5, "same")]);
        let mut list = new_squoosh_rect_view("list", 2, None);
        list.set_children(vec![clone]);
        let mut root = new_squoosh_rect_view("root", 1, None);
        root.set_children(vec![text("title", 6, "07:30"), list]);

        let mut item = RenderCustomizations::new();
        item.set_text_content("label", "new");
        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("title", "07:31");
        customizations.set_text_content("other", "same");
        customizations.set_list_override(
            "list",
            ListCustomization::new(vec![customizations::render_customizations::ListItem::new(
                "a".to_string(),
                "a".to_string(),
                NodeSelector::simple_node("row"),
                item,
            )]),
        );

        let changed = set_texts(&mut root, &customizations);
        let ids: Vec<u32> = changed.iter().map(|(id, _)| *id).collect();
        assert_eq!(
            ids,
            vec![6, 4],
            "the title (global) and the label (item); 'other' is unchanged"
        );
        assert!(changed[0].1.is_none(), "the title is outside items");
        assert!(
            changed[1].1.as_ref().is_some_and(|c| c.get("label").get_text().is_some()),
            "the label with its item"
        );
        assert_eq!(root.children()[0].text().unwrap(), "07:31");
        assert_eq!(root.children()[1].children()[0].children()[0].text().unwrap(), "new");
        assert!(
            set_texts(&mut root, &customizations).is_empty(),
            "nothing changes the second time"
        );
    }
}
