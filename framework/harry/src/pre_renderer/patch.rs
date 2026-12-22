/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! Changes the structure of the kept tree in place, where it changed.
//!
//! A slot that gets another component, an instance that gets another variant, or a node that
//! goes or comes back, changes the structure of a few nodes. Building the tree again for it
//! costs the whole screen: every node cloned from the design, laid out, animated and drawn
//! anew, also the thousands that are as they were. Here the nodes that changed are replaced in
//! the tree of the frame before, by the same passes that build a tree, and all others stay,
//! with their layout and with what was drawn for them.

use crate::design_tokens_and_variables::variable_resolution::resolve_variables_below;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::pre_render_cache::list_structure;
use crate::pre_renderer::PreRenderer;
use customizations::render_customizations::{
    DisplayState, RenderCustomizationCollection, RenderCustomizations,
};
use customizations::Customized;
use squoosh::overrides::SquooshComponentInfo;
use squoosh::view::SquooshView;
use std::collections::{HashMap, HashSet};

/// The names of the nodes whose structure differs between two sets of customizations.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct StructureChange {
    /// Lists that have other items.
    lists: HashSet<String>,
    /// Component instances that have another variant.
    variants: HashSet<String>,
    /// Nodes that went (`DisplayState::Gone`) or came back.
    shown_or_gone: HashSet<String>,
}

impl StructureChange {
    /// What to change in a tree built for `was` to have the one for `is`. None when it takes a
    /// tree built again: a text, a list or a variant that is customized no more needs what the
    /// design has there, and the first variant of an instance needs its node of the design.
    pub(crate) fn between(was: &RenderCustomizations, is: &RenderCustomizations) -> Option<Self> {
        let mut change = Self::default();
        type Collections<'c> = HashMap<&'c String, &'c RenderCustomizationCollection>;
        let (was, is): (Collections, Collections) = (was.iter().collect(), is.iter().collect());
        let removed = was.keys().filter(|name| !is.contains_key(*name));
        for &name in is.keys().chain(removed) {
            let (was, is) = (was.get(name).copied(), is.get(name).copied());
            if was == is {
                continue;
            }
            if was.get_image_content() != is.get_image_content()
                || was.get_node_size_override() != is.get_node_size_override()
                || (was.get_text().is_some() && is.get_text().is_none())
            {
                return None;
            }
            match (was.get_override(), is.get_override()) {
                (None, None) => {}
                (Some(was), Some(is)) if was == is => {}
                (Some(_), Some(_)) => {
                    change.variants.insert(name.clone());
                }
                _ => return None,
            }
            match (was.get_list_customization(), is.get_list_customization()) {
                (Some(_), None) => return None,
                (None, Some(_)) => {
                    change.lists.insert(name.clone());
                }
                (Some(was), Some(is)) if was != is && list_structure(was) != list_structure(is) => {
                    change.lists.insert(name.clone());
                }
                _ => {}
            }
            let gone = |display: Option<DisplayState>| display == Some(DisplayState::Gone);
            if gone(was.get_display()) != gone(is.get_display()) {
                change.shown_or_gone.insert(name.clone());
            }
        }
        Some(change)
    }

    /// The names of all nodes that change.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        self.lists.iter().chain(&self.variants).chain(&self.shown_or_gone)
    }
}

/// The nodes `patch_tree` changed, by unique id.
#[derive(Default)]
pub(crate) struct PatchedNodes {
    /// The lists that got other items and the instances that got another variant, as they
    /// were before.
    pub(crate) replaced: HashMap<u32, SquooshView>,
    /// The kept nodes whose own style changed: they went, came back or got another variant.
    pub(crate) restyled: HashSet<u32>,
    /// The nodes with a changed name and all nodes above them.
    pub(crate) on_path: HashSet<u32>,
}

/// What a node hands down to the nodes in it while a tree is built.
#[derive(Clone, Default)]
struct Above {
    /// The component instances around the node, the outermost first.
    components: Vec<SquooshComponentInfo>,
    /// The explicit variable modes set around the node.
    modes: HashMap<String, String>,
}

impl PreRenderer<'_> {
    /// Changes `tree` where `change` says. `on_path` are the nodes with a name of the change
    /// and all nodes above them, `next_unique_id` is the id of the next node that comes in.
    pub(crate) fn patch_tree(
        &mut self,
        tree: &mut SquooshView,
        change: &StructureChange,
        on_path: HashSet<u32>,
        next_unique_id: &mut u32,
        tokens: &DesignTokensAndVariables,
    ) -> PatchedNodes {
        let mut patched = PatchedNodes { on_path, ..Default::default() };
        self.patch_node(tree, change, Above::default(), next_unique_id, tokens, &mut patched);
        patched
    }

    fn patch_node(
        &mut self,
        view: &mut SquooshView,
        change: &StructureChange,
        mut above: Above,
        next_unique_id: &mut u32,
        tokens: &DesignTokensAndVariables,
        patched: &mut PatchedNodes,
    ) {
        let id = view.unique_id();
        if !patched.on_path.contains(&id) {
            return;
        }
        if change.variants.contains(view.node_name()) {
            if let Some(instance) = view.swapped_from().cloned() {
                let before = std::mem::replace(view, instance);
                patched.replaced.insert(id, before);
                patched.restyled.insert(id);
                self.build_below(view, &above, next_unique_id, tokens);
                return;
            }
            // Every tree built with a variant has it; a node without keeps what it shows.
            log::error!("no instance to swap the variant of {} in", view.node_name());
        }
        above.components.extend(view.component_info().cloned());
        above.modes.extend(view.explicit_variable_modes().clone());

        let name = view.node_name();
        if change.shown_or_gone.contains(name) {
            let gone = self.customizations.get(name).get_display() == Some(DisplayState::Gone);
            // A component that sets the display of the node has the last word, as it has in
            // apply_component_overrides.
            let set_by_component = above.components.iter().any(|component| {
                component
                    .overrides_table
                    .get(name)
                    .and_then(|overrides| overrides.style.as_ref())
                    .and_then(|style| style.layout.as_ref())
                    .is_some_and(|layout| layout.display.is_some())
            });
            if !set_by_component {
                view.set_gone(gone);
                patched.restyled.insert(id);
            }
        }

        if change.lists.contains(view.node_name()) {
            let children = view.take_children();
            let mut before = view.clone();
            before.set_children(children);
            patched.replaced.insert(id, before);

            self.expand_list(view, next_unique_id);
            for item in view.children_mut() {
                self.build_below(item, &above, next_unique_id, tokens);
            }
            return;
        }
        for child in view.children_mut() {
            if patched.on_path.contains(&child.unique_id()) {
                self.patch_node(child, change, above.clone(), next_unique_id, tokens, patched);
            }
        }
    }

    /// The passes that build a tree, for the new node `view` below the nodes of `above`.
    fn build_below(
        &mut self,
        view: &mut SquooshView,
        above: &Above,
        next_unique_id: &mut u32,
        tokens: &DesignTokensAndVariables,
    ) {
        let in_component = !above.components.is_empty();
        self.perform_overrides_recursive(view, next_unique_id, in_component);
        self.apply_component_overrides_recursive(view, &above.components);
        let variable_map =
            self.doc.variable_map.as_ref().expect("Variable map missing from document");
        resolve_variables_below(
            variable_map,
            tokens,
            self.local_variable_collection.clone(),
            &above.modes,
            view,
        )
        .expect("Error resolving variables in document");
    }
}
